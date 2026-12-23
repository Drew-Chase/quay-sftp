use std::path::PathBuf;

use clap::Parser;
use testserver::{FtpServer, Security, SshServer, write_sample};

/// Starts SFTP, FTP and FTPS servers on this computer with sample files.
#[derive(Parser)]
struct Options {
    /// The folder to serve. A new one with sample files when left out.
    #[arg(long)]
    root: Option<PathBuf>,
    #[arg(long, default_value_t = 2222)]
    sftp_port: u16,
    #[arg(long, default_value_t = 2121)]
    ftp_port: u16,
    #[arg(long, default_value_t = 2122)]
    ftps_port: u16,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let options = Options::parse();
    let sample = tempfile::tempdir()?;
    let root = match options.root {
        Some(root) => root,
        None => {
            write_sample(sample.path())?;
            sample.path().to_owned()
        }
    };
    let ssh = SshServer::start(root.clone(), options.sftp_port).await?;
    let ftp = FtpServer::start(root.clone(), options.ftp_port, Security::None).await?;
    let ftps = FtpServer::start(root.clone(), options.ftps_port, Security::Tls).await?;
    println!(
        "Serving {} to {} with password {}",
        root.display(),
        testserver::USER,
        testserver::PASSWORD
    );
    println!("  SFTP  127.0.0.1:{}  {}", ssh.port(), ssh.fingerprint());
    println!("  FTP   127.0.0.1:{}", ftp.port());
    println!("  FTPS  127.0.0.1:{}", ftps.port());
    println!("Press Ctrl+C to stop");
    tokio::signal::ctrl_c().await?;
    Ok(())
}
