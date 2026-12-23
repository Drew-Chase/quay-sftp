use std::sync::Arc;

use async_channel::Sender;
use async_trait::async_trait;
use quay_core::{ConnectHandler, ConnectStep, Prompt, Secret, ServerIdentity};
use quay_storage::{Storage, Trust};

/// What happens while connecting, for the screen that shows it.
pub enum ConnectNews {
    Step(ConnectStep),
    /// The server is new. Nothing secret is sent until the answer is `true`.
    NewServer {
        identity: ServerIdentity,
        answer: Sender<bool>,
    },
    /// The server shows another key than before. It was refused.
    ChangedServer {
        identity: ServerIdentity,
        before: String,
    },
    Prompts {
        title: String,
        prompts: Vec<Prompt>,
        answer: Sender<Vec<Secret>>,
    },
}

/// Passes the questions of a connection on to the screen. Closing the screen answers all of them with no.
pub struct AskOnScreen {
    pub news: Sender<ConnectNews>,
    pub storage: Arc<Storage>,
}

#[async_trait]
impl ConnectHandler for AskOnScreen {
    fn step(&self, step: ConnectStep) {
        let _ = self.news.try_send(ConnectNews::Step(step));
    }

    async fn trust(&self, identity: ServerIdentity) -> bool {
        match self.storage.trust(&identity) {
            Trust::Known => true,
            Trust::Changed { before } => {
                let _ = self.news.send(ConnectNews::ChangedServer { identity, before }).await;
                false
            }
            Trust::New => {
                let (answer, answered) = async_channel::bounded(1);
                let question = ConnectNews::NewServer {
                    identity: identity.clone(),
                    answer,
                };
                let is_asked = self.news.send(question).await.is_ok();
                let is_trusted = is_asked && answered.recv().await.unwrap_or(false);
                if is_trusted && let Err(error) = self.storage.accept(&identity) {
                    tracing::error!("the server's key was not saved: {error}");
                }
                is_trusted
            }
        }
    }

    async fn answer(&self, title: String, prompts: Vec<Prompt>) -> Option<Vec<Secret>> {
        let (answer, answered) = async_channel::bounded(1);
        let question = ConnectNews::Prompts { title, prompts, answer };
        self.news.send(question).await.ok()?;
        answered.recv().await.ok()
    }
}
