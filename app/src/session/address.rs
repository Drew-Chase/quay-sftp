use quay_core::{Protocol, RemotePath};

/// What a person may paste into the host field, such as `sftp://me@example.com:2222/srv`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Address {
    pub protocol: Option<Protocol>,
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
    pub folder: Option<RemotePath>,
}

impl Address {
    /// A password in the address is dropped, because it would be shown in plain text.
    pub fn parse(text: &str) -> Self {
        let text = text.trim();
        let (scheme, rest) = match text.split_once("://") {
            Some((scheme, rest)) => (scheme, rest),
            None => ("", text),
        };
        let protocol = match scheme.to_ascii_lowercase().as_str() {
            "sftp" | "ssh" => Some(Protocol::Sftp),
            "ftp" => Some(Protocol::Ftp),
            "ftpes" => Some(Protocol::Ftps),
            "ftps" => Some(Protocol::FtpsImplicit),
            _ => None,
        };
        let (server, folder) = match rest.split_once('/') {
            Some((server, folder)) => (server, Some(folder).filter(|folder| !folder.is_empty())),
            None => (rest, None),
        };
        let (user, server) = match server.rsplit_once('@') {
            Some((user, server)) => (Some(user.split_once(':').map_or(user, |(user, _)| user)), server),
            None => (None, server),
        };
        let (host, port) = split_port(server);
        Self {
            protocol,
            user: user.filter(|user| !user.is_empty()).map(str::to_owned),
            host: host.trim().to_owned(),
            port,
            folder: folder.map(RemotePath::new),
        }
    }
}

fn split_port(server: &str) -> (&str, Option<u16>) {
    if let Some((host, rest)) = server.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
        return (host, rest.strip_prefix(':').and_then(|port| port.parse().ok()));
    }
    match server.split_once(':') {
        // More than one colon is an IPv6 address without a port.
        Some((host, port)) if !port.contains(':') => (host, port.parse().ok()),
        _ => (server, None),
    }
}

#[cfg(test)]
#[path = "../../tests/session/address.rs"]
mod tests;
