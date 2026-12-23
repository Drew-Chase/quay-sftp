use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use quay_core::{Entry, EntryKind, Permissions};
use suppaftp::list::{File, ListParser, PosixPexQuery};

/// Reads one line of `MLSD` or `MLST`, the listing made for programs. Its times are in UTC.
pub(crate) fn machine_line(line: &str) -> Option<Entry> {
    let (facts, name) = line.trim_start().split_once("; ").or_else(|| line.split_once(' '))?;
    let mut entry = Entry::new(name, EntryKind::Other);
    for fact in facts.split(';') {
        let Some((key, value)) = fact.split_once('=') else {
            continue;
        };
        match key.trim().to_ascii_lowercase().as_str() {
            "type" => {
                entry.kind = match value.to_ascii_lowercase().as_str() {
                    "dir" => EntryKind::Folder,
                    "file" => EntryKind::File,
                    // The folder itself and the one above it.
                    "cdir" | "pdir" => return None,
                    kind if kind.starts_with("os.unix=s") => EntryKind::Link { to_folder: false },
                    _ => EntryKind::Other,
                }
            }
            "size" => entry.size = value.parse().ok(),
            "modify" => entry.modified = machine_time(value),
            "unix.mode" => entry.permissions = u32::from_str_radix(value, 8).ok().map(Permissions::from_mode),
            "unix.ownername" => entry.owner = Some(value.to_owned()),
            "unix.owner" | "unix.uid" => entry.owner = entry.owner.or_else(|| Some(value.to_owned())),
            _ => {}
        }
    }
    if entry.kind == EntryKind::Folder {
        entry.size = None;
    }
    Some(entry)
}

/// Reads one line of `LIST`, made for people. Servers copy either `ls` or `dir`.
pub(crate) fn human_line(line: &str) -> Option<Entry> {
    let is_posix = line.starts_with(['-', 'd', 'l']);
    let file = if is_posix {
        ListParser::parse_posix(line)
    } else {
        ListParser::parse_dos(line)
    }
    .ok()?;
    let kind = if file.is_symlink() {
        // Links to folders can't be told apart here. Opening one shows which it is.
        EntryKind::Link { to_folder: false }
    } else if file.is_directory() {
        EntryKind::Folder
    } else {
        EntryKind::File
    };
    let mut entry = Entry::new(file.name(), kind);
    entry.size = (kind == EntryKind::File).then(|| file.size() as u64);
    entry.modified = Timestamp::try_from(file.modified()).ok();
    if is_posix {
        entry.permissions = Some(permissions(&file));
        entry.owner = line.split_whitespace().nth(2).map(str::to_owned);
    }
    Some(entry)
}

fn permissions(file: &File) -> Permissions {
    let classes = [PosixPexQuery::Owner, PosixPexQuery::Group, PosixPexQuery::Others];
    let mode = classes.into_iter().fold(0, |mode, class| {
        let read = u32::from(file.can_read(class)) << 2;
        let write = u32::from(file.can_write(class)) << 1;
        mode << 3 | read | write | u32::from(file.can_execute(class))
    });
    Permissions::from_mode(mode)
}

fn machine_time(text: &str) -> Option<Timestamp> {
    let time = DateTime::strptime("%Y%m%d%H%M%S", text.get(..14)?).ok()?;
    TimeZone::UTC.to_timestamp(time).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machine_listings_are_read() {
        let line = "Type=file;Size=1024;Modify=20260102030405.123;UNIX.mode=0644;UNIX.ownername=deploy; a; b.txt";
        let entry = machine_line(line).unwrap();
        assert_eq!(entry.name, "a; b.txt");
        assert_eq!(entry.kind, EntryKind::File);
        assert_eq!(entry.size, Some(1024));
        assert_eq!(entry.modified.unwrap().to_string(), "2026-01-02T03:04:05Z");
        assert_eq!(entry.permissions.unwrap().octal(), "644");
        assert_eq!(entry.owner.as_deref(), Some("deploy"));
        assert_eq!(machine_line("type=cdir;modify=20260102030405; /srv"), None);
        assert_eq!(machine_line("type=dir;size=4096; srv").unwrap().size, None);
    }

    #[test]
    fn unix_and_windows_listings_are_read() {
        let file = human_line("-rw-r----- 1 deploy www 1234 Nov 5 2020 my file.txt").unwrap();
        assert_eq!((file.name.as_str(), file.size), ("my file.txt", Some(1234)));
        assert_eq!(file.permissions.unwrap().octal(), "640");
        assert_eq!(file.owner.as_deref(), Some("deploy"));
        let link = human_line("lrwxrwxrwx 1 root root 7 Nov 5 2020 bin -> usr/bin").unwrap();
        assert_eq!((link.name.as_str(), link.is_folder()), ("bin", false));
        let folder = human_line("10-19-20  03:19PM       <DIR>          pub docs").unwrap();
        assert_eq!((folder.name.as_str(), folder.is_folder()), ("pub docs", true));
        assert_eq!(human_line("total 12"), None);
    }
}
