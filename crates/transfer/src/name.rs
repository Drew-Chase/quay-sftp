const LONGEST_DEVICE: usize = 4;

/// Turns a server's file name into one this system accepts, inside the folder it is joined to.
pub fn local_name(name: &str) -> String {
    if cfg!(windows) {
        windows_name(name)
    } else {
        unix_name(name)
    }
}

fn unix_name(name: &str) -> String {
    match name {
        "" | "." | ".." => "_".to_owned(),
        name => name.replace(['/', '\0'], "_"),
    }
}

fn windows_name(name: &str) -> String {
    let is_bad = |character: char| character.is_control() || r#"<>:"/\|?*"#.contains(character);
    let mut safe = name.replace(is_bad, "_");
    // Windows drops these at the end, so two names could mean one file.
    if safe.ends_with(['.', ' ']) {
        safe.pop();
        safe.push('_');
    }
    let stem = safe.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|device| {
        stem.strip_prefix(device)
            .is_some_and(|number| stem.chars().count() == LONGEST_DEVICE && "123456789¹²³".contains(number))
    });
    if safe.is_empty() || numbered || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        safe.insert(0, '_');
    }
    safe
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_name_leads_out_of_the_folder() {
        for (name, unix, windows) in [
            ("..", "_", "._"),
            ("../a", ".._a", ".._a"),
            (r"..\a", r"..\a", ".._a"),
            ("C:evil", "C:evil", "C_evil"),
            ("a.txt:stream", "a.txt:stream", "a.txt_stream"),
            ("con.txt", "con.txt", "_con.txt"),
            ("COM1", "COM1", "_COM1"),
            ("comet", "comet", "comet"),
            ("notes. ", "notes. ", "notes._"),
            ("", "_", "_"),
        ] {
            assert_eq!(unix_name(name), unix, "{name:?}");
            assert_eq!(windows_name(name), windows, "{name:?}");
        }
    }
}
