use std::collections::HashMap;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::UNIX_EPOCH;

use quay_core::RemotePath;
use russh_sftp::protocol::{
    Attrs, Data, File as Listed, FileAttributes, FileMode, Handle, Name, OpenFlags, SftpHandle, Status, StatusCode,
};

const OWNER: u32 = 1000;

/// Permissions that were set. Windows has nowhere to keep them, so they are remembered here.
pub(crate) type Modes = Arc<Mutex<HashMap<PathBuf, u32>>>;

enum Open {
    File(File),
    Folder(Vec<Listed>),
}

pub(crate) struct Files {
    root: PathBuf,
    modes: Modes,
    open: HashMap<Vec<u8>, Open>,
    next_handle: u64,
}

impl Files {
    pub(crate) fn new(root: &Path, modes: &Modes) -> Self {
        Self {
            root: root.to_owned(),
            modes: modes.clone(),
            open: HashMap::new(),
            next_handle: 0,
        }
    }

    /// `RemotePath` resolves `..`, so nothing outside the root can be named.
    fn local(&self, path: &str) -> PathBuf {
        self.root.join(&RemotePath::new(path).as_str()[1..])
    }

    fn keep(&mut self, id: u32, item: Open) -> Handle {
        self.next_handle += 1;
        let handle = SftpHandle::from(self.next_handle.to_string());
        self.open.insert(handle.as_bytes().to_vec(), item);
        Handle { id, handle }
    }

    fn file(&mut self, handle: &SftpHandle) -> Result<&mut File, StatusCode> {
        match self.open.get_mut(handle.as_bytes()) {
            Some(Open::File(file)) => Ok(file),
            _ => Err(StatusCode::Failure),
        }
    }

    fn attributes(&self, path: &Path, metadata: &Metadata) -> FileAttributes {
        let mut attributes = FileAttributes::empty();
        let is_private = path.file_name().is_some_and(|name| name == ".env");
        let usual = match (metadata.is_dir(), is_private) {
            (true, _) => 0o755,
            (_, true) => 0o600,
            _ => 0o644,
        };
        let modes = self.modes.lock().unwrap_or_else(PoisonError::into_inner);
        attributes.size = Some(metadata.len());
        attributes.uid = Some(OWNER);
        attributes.gid = Some(OWNER);
        attributes.permissions = Some(modes.get(path).copied().unwrap_or(usual));
        attributes.set_type(if metadata.is_dir() {
            FileMode::DIR
        } else {
            FileMode::REG
        });
        let modified = metadata.modified().ok();
        let since_epoch = modified.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
        attributes.mtime = since_epoch.and_then(|time| u32::try_from(time.as_secs()).ok());
        attributes.atime = attributes.mtime;
        attributes
    }
}

fn code(error: io::Error) -> StatusCode {
    match error.kind() {
        io::ErrorKind::NotFound => StatusCode::NoSuchFile,
        io::ErrorKind::PermissionDenied => StatusCode::PermissionDenied,
        _ => StatusCode::Failure,
    }
}

fn done(id: u32, outcome: io::Result<()>) -> Result<Status, StatusCode> {
    outcome.map_err(code)?;
    Ok(Status {
        id,
        status_code: StatusCode::Ok,
        error_message: String::new(),
        language_tag: "en".to_owned(),
    })
}

impl russh_sftp::server::Handler for Files {
    type Error = StatusCode;

    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }

    async fn open(&mut self, id: u32, name: String, flags: OpenFlags, _: FileAttributes) -> Result<Handle, StatusCode> {
        let file = OpenOptions::new()
            .read(flags.contains(OpenFlags::READ))
            .write(flags.contains(OpenFlags::WRITE))
            .create(flags.contains(OpenFlags::CREATE))
            .create_new(flags.contains(OpenFlags::CREATE | OpenFlags::EXCLUDE))
            .truncate(flags.contains(OpenFlags::TRUNCATE))
            .open(self.local(&name))
            .map_err(code)?;
        Ok(self.keep(id, Open::File(file)))
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, StatusCode> {
        self.open.remove(handle.as_bytes());
        done(id, Ok(()))
    }

    async fn read(&mut self, id: u32, handle: SftpHandle, offset: u64, length: u32) -> Result<Data, StatusCode> {
        let file = self.file(&handle)?;
        file.seek(SeekFrom::Start(offset)).map_err(code)?;
        let mut data = Vec::new();
        file.take(u64::from(length.min(256 * 1024)))
            .read_to_end(&mut data)
            .map_err(code)?;
        if data.is_empty() {
            return Err(StatusCode::Eof);
        }
        Ok(Data { id, data })
    }

    async fn write(&mut self, id: u32, handle: SftpHandle, offset: u64, data: Vec<u8>) -> Result<Status, StatusCode> {
        let file = self.file(&handle)?;
        let written = file.seek(SeekFrom::Start(offset)).and_then(|_| file.write_all(&data));
        done(id, written)
    }

    async fn lstat(&mut self, id: u32, path: String) -> Result<Attrs, StatusCode> {
        self.stat(id, path).await
    }

    async fn stat(&mut self, id: u32, path: String) -> Result<Attrs, StatusCode> {
        let path = self.local(&path);
        let metadata = fs::metadata(&path).map_err(code)?;
        Ok(Attrs {
            id,
            attrs: self.attributes(&path, &metadata),
        })
    }

    async fn setstat(&mut self, id: u32, path: String, attrs: FileAttributes) -> Result<Status, StatusCode> {
        let path = self.local(&path);
        fs::metadata(&path).map_err(code)?;
        if let Some(mode) = attrs.permissions {
            let mut modes = self.modes.lock().unwrap_or_else(PoisonError::into_inner);
            modes.insert(path, mode & 0o7777);
        }
        done(id, Ok(()))
    }

    async fn opendir(&mut self, id: u32, path: String) -> Result<Handle, StatusCode> {
        let mut listed = Vec::new();
        for item in fs::read_dir(self.local(&path)).map_err(code)?.flatten() {
            let Ok(metadata) = item.metadata() else { continue };
            let attributes = self.attributes(&item.path(), &metadata);
            listed.push(Listed::new(item.file_name().to_string_lossy().into_owned(), attributes));
        }
        Ok(self.keep(id, Open::Folder(listed)))
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, StatusCode> {
        match self.open.get_mut(handle.as_bytes()) {
            Some(Open::Folder(listed)) if !listed.is_empty() => {
                let files = listed.drain(..listed.len().min(100)).collect();
                Ok(Name { id, files })
            }
            Some(Open::Folder(_)) => Err(StatusCode::Eof),
            _ => Err(StatusCode::Failure),
        }
    }

    async fn remove(&mut self, id: u32, path: String) -> Result<Status, StatusCode> {
        done(id, fs::remove_file(self.local(&path)))
    }

    async fn mkdir(&mut self, id: u32, path: String, _: FileAttributes) -> Result<Status, StatusCode> {
        done(id, fs::create_dir(self.local(&path)))
    }

    async fn rmdir(&mut self, id: u32, path: String) -> Result<Status, StatusCode> {
        done(id, fs::remove_dir(self.local(&path)))
    }

    async fn realpath(&mut self, id: u32, path: String) -> Result<Name, StatusCode> {
        let path = if path == "." {
            "/srv/api".to_owned()
        } else {
            RemotePath::new(&path).to_string()
        };
        Ok(Name {
            id,
            files: vec![Listed::dummy(path)],
        })
    }

    async fn rename(&mut self, id: u32, from: String, to: String) -> Result<Status, StatusCode> {
        let to = self.local(&to);
        if to.exists() {
            return Err(StatusCode::Failure);
        }
        done(id, fs::rename(self.local(&from), to))
    }
}
