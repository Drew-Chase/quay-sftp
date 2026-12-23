use std::path::PathBuf;
use std::pin::Pin;

use rfd::AsyncFileDialog;

pub type Choice<T> = Pin<Box<dyn Future<Output = Option<T>>>>;

pub trait FilePicker {
    fn choose_uploads(&self) -> Choice<Vec<PathBuf>>;
    fn choose_folder(&self, title: &str) -> Choice<PathBuf>;
    fn choose_key(&self) -> Choice<PathBuf>;
    fn choose_ssh_config(&self) -> Choice<PathBuf>;
}

pub struct SystemFilePicker;

impl FilePicker for SystemFilePicker {
    fn choose_uploads(&self) -> Choice<Vec<PathBuf>> {
        let choosing = AsyncFileDialog::new().set_title("Choose files to upload").pick_files();
        Box::pin(async move {
            let files = choosing.await?;
            Some(files.iter().map(|file| file.path().to_owned()).collect())
        })
    }

    fn choose_folder(&self, title: &str) -> Choice<PathBuf> {
        let choosing = AsyncFileDialog::new().set_title(title).pick_folder();
        Box::pin(async move { choosing.await.map(|folder| folder.path().to_owned()) })
    }

    fn choose_key(&self) -> Choice<PathBuf> {
        choose_ssh_file("Choose a private key")
    }

    fn choose_ssh_config(&self) -> Choice<PathBuf> {
        choose_ssh_file("Choose an SSH config file")
    }
}

/// Starts in the folder where SSH keeps its files.
fn choose_ssh_file(title: &str) -> Choice<PathBuf> {
    let mut dialog = AsyncFileDialog::new().set_title(title);
    let folder = directories::UserDirs::new().map(|folders| folders.home_dir().join(".ssh"));
    if let Some(folder) = folder.filter(|folder| folder.is_dir()) {
        dialog = dialog.set_directory(folder);
    }
    let choosing = dialog.pick_file();
    Box::pin(async move { choosing.await.map(|file| file.path().to_owned()) })
}
