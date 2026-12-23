use quay_core::{Error, Result};
use russh::client::{Handle, Msg};
use russh::{Channel, ChannelMsg};
use tokio::sync::mpsc;

use crate::client::Client;
use crate::errors;

const TERMINAL: &str = "xterm-256color";
/// Output waits here. When it is full the server is told to slow down.
const WAITING_OUTPUT: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellInput {
    Bytes(Vec<u8>),
    Resize { columns: u32, rows: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellEvent {
    Output(Vec<u8>),
    /// The shell ended, with its exit code when the server sent one.
    Ended(Option<u32>),
}

/// A running shell. Dropping `input` ends it.
#[derive(Debug)]
pub struct Shell {
    pub input: mpsc::UnboundedSender<ShellInput>,
    pub events: mpsc::Receiver<ShellEvent>,
}

pub(crate) async fn open(ssh: &Handle<Client>, columns: u32, rows: u32) -> Result<Shell> {
    let mut channel = ssh.channel_open_session().await.map_err(errors::ssh)?;
    channel
        .request_pty(true, TERMINAL, columns, rows, 0, 0, &[])
        .await
        .map_err(errors::ssh)?;
    channel.request_shell(true).await.map_err(errors::ssh)?;
    let early = confirmed(&mut channel).await?;
    let (input, mut typed) = mpsc::unbounded_channel();
    let (sender, events) = mpsc::channel(WAITING_OUTPUT);
    let (mut output, keyboard) = channel.split();
    tokio::spawn(async move {
        while let Some(input) = typed.recv().await {
            let sent = match input {
                ShellInput::Bytes(bytes) => keyboard.data_bytes(bytes).await,
                ShellInput::Resize { columns, rows } => keyboard.window_change(columns, rows, 0, 0).await,
            };
            if sent.is_err() {
                return;
            }
        }
        let _ = keyboard.close().await;
    });
    tokio::spawn(async move {
        for bytes in early {
            if sender.send(ShellEvent::Output(bytes)).await.is_err() {
                return;
            }
        }
        let mut code = None;
        while let Some(message) = output.wait().await {
            match message {
                ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => {
                    if sender.send(ShellEvent::Output(data.to_vec())).await.is_err() {
                        return;
                    }
                }
                ChannelMsg::ExitStatus { exit_status } => code = Some(exit_status),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        let _ = sender.send(ShellEvent::Ended(code)).await;
    });
    Ok(Shell { input, events })
}

/// Waits until the server confirmed the terminal and the shell, and returns what the shell printed before that.
///
/// Other messages can come first. OpenSSH opens its receive window before it confirms the shell.
async fn confirmed(channel: &mut Channel<Msg>) -> Result<Vec<Vec<u8>>> {
    let mut missing = 2;
    let mut early = Vec::new();
    while missing > 0 {
        match channel.wait().await.ok_or(Error::Disconnected)? {
            ChannelMsg::Success => missing -= 1,
            ChannelMsg::Failure | ChannelMsg::Close => return Err(Error::Unsupported("a shell for this user")),
            ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => early.push(data.to_vec()),
            _ => {}
        }
    }
    Ok(early)
}
