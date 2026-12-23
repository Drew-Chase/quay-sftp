use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use quay_core::RemotePath;

/// Pretends to be a shell. It runs no programs.
pub(crate) struct Shell {
    root: PathBuf,
    folder: RemotePath,
    line: String,
    size: (u32, u32),
}

impl Shell {
    pub(crate) fn new(root: PathBuf, columns: u32, rows: u32) -> Self {
        Self {
            root,
            folder: RemotePath::new("/srv/api"),
            line: String::new(),
            size: (columns, rows),
        }
    }

    pub(crate) fn resize(&mut self, columns: u32, rows: u32) {
        self.size = (columns, rows);
    }

    pub(crate) fn greeting(&self) -> Vec<u8> {
        let mut text = "Welcome to the Quay test server. Try ls, cd, cat, colors, size or exit.\r\n\r\n".to_owned();
        text.push_str(&self.prompt());
        text.into_bytes()
    }

    fn prompt(&self) -> String {
        format!("\x1b[1;32mdeploy\x1b[0m@api:\x1b[34m{}\x1b[0m$ ", self.folder)
    }

    /// The answer to typed text, and whether the shell ended.
    pub(crate) fn type_bytes(&mut self, bytes: &[u8]) -> (Vec<u8>, bool) {
        let mut output = String::new();
        for character in String::from_utf8_lossy(bytes).chars() {
            match character {
                '\r' => {
                    output.push_str("\r\n");
                    let line = std::mem::take(&mut self.line);
                    if line.trim() == "exit" {
                        return (output.into_bytes(), true);
                    }
                    output.push_str(&self.run(line.trim()).replace('\n', "\r\n"));
                    output.push_str(&self.prompt());
                }
                '\x7f' | '\x08' => {
                    if self.line.pop().is_some() {
                        output.push_str("\x08 \x08");
                    }
                }
                '\x03' => {
                    self.line.clear();
                    output.push_str("^C\r\n");
                    output.push_str(&self.prompt());
                }
                character if !character.is_control() => {
                    self.line.push(character);
                    output.push(character);
                }
                _ => {}
            }
        }
        (output.into_bytes(), false)
    }

    fn run(&mut self, line: &str) -> String {
        let (command, argument) = line.split_once(' ').unwrap_or((line, ""));
        let path = if argument.starts_with('/') {
            RemotePath::new(argument)
        } else {
            RemotePath::new(&format!("{}/{argument}", self.folder))
        };
        let local = self.root.join(&path.as_str()[1..]);
        match command {
            "" => String::new(),
            "pwd" => format!("{}\n", self.folder),
            "echo" => format!("{argument}\n"),
            "size" => format!("{} columns, {} rows\n", self.size.0, self.size.1),
            "clear" => "\x1b[2J\x1b[H".to_owned(),
            "cd" if local.is_dir() => {
                self.folder = path;
                String::new()
            }
            "cd" => format!("cd: {argument}: No such folder\n"),
            "cat" => fs::read(&local).map_or_else(
                |_| format!("\x1b[31mcat: {argument}: No such file\x1b[0m\n"),
                |bytes| String::from_utf8_lossy(&bytes).into_owned(),
            ),
            "ls" => {
                let entries = fs::read_dir(&local).into_iter().flatten().flatten();
                let mut names: Vec<_> = entries
                    .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path().is_dir()))
                    .collect();
                names.sort();
                let shown = names.iter().map(|(name, is_folder)| {
                    if *is_folder {
                        format!("\x1b[1;34m{name}\x1b[0m")
                    } else {
                        name.clone()
                    }
                });
                format!("{}\n", shown.collect::<Vec<_>>().join("  "))
            }
            "colors" => {
                let mut text = String::new();
                for color in 0..16 {
                    let _ = write!(text, "\x1b[48;5;{color}m    \x1b[0m");
                }
                text + "\n"
            }
            _ => format!("{command}: command not found\n"),
        }
    }
}
