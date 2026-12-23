use std::io;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::{RemoteReader, RemoteWriter};

const CHUNK: usize = 256 * 1024;

/// Which side of a copy failed. One side is the server and the other is this computer.
#[derive(Debug)]
pub enum CopyError {
    Read(io::Error),
    Write(io::Error),
}

/// Copies until `from` ends. The caller finishes `into`.
pub async fn copy(from: RemoteReader<'_>, into: RemoteWriter<'_>) -> Result<(), CopyError> {
    let mut chunk = vec![0; CHUNK];
    loop {
        match from.read(&mut chunk).await.map_err(CopyError::Read)? {
            0 => return Ok(()),
            length => into.write_all(&chunk[..length]).await.map_err(CopyError::Write)?,
        }
    }
}
