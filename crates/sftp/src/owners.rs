use std::collections::HashMap;

use russh_sftp::client::SftpSession;
use tokio::io::AsyncReadExt;

const PASSWD: &str = "/etc/passwd";
const MOST_BYTES: u64 = 1024 * 1024;

/// The server's user names. SFTP listings carry only numbers.
#[derive(Debug, Default)]
pub(crate) struct Owners(HashMap<u32, String>);

impl Owners {
    /// Never fails: without the file, numbers are shown.
    pub(crate) async fn load(sftp: &SftpSession) -> Self {
        let Ok(file) = sftp.open(PASSWD).await else {
            return Self::default();
        };
        let mut bytes = Vec::new();
        let _ = file.take(MOST_BYTES).read_to_end(&mut bytes).await;
        Self::parse(&String::from_utf8_lossy(&bytes))
    }

    fn parse(text: &str) -> Self {
        let users = text.lines().filter_map(|line| {
            let mut fields = line.split(':');
            let name = fields.next()?;
            let id = fields.nth(1)?.parse().ok()?;
            Some((id, name.to_owned()))
        });
        Self(users.collect())
    }

    pub(crate) fn name(&self, id: u32) -> String {
        self.0.get(&id).cloned().unwrap_or_else(|| id.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_owners_keep_their_number() {
        let owners = Owners::parse("root:x:0:0::/root:/bin/sh\nbroken\ndeploy:x:1000:1000::/home/deploy:/bin/sh\n");
        assert_eq!(owners.name(0), "root");
        assert_eq!(owners.name(1000), "deploy");
        assert_eq!(owners.name(7), "7");
    }
}
