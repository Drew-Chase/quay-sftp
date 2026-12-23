//! Reads the servers a user has set up for the `ssh` command.

use std::collections::HashSet;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use quay_core::{Auth, Profile, Protocol};

const LARGEST_FILE: u64 = 1024 * 1024;
const MOST_FILES: usize = 256;
const DEEPEST_INCLUDE: usize = 16;
/// The keys `ssh` tries when the file names none.
const USUAL_KEYS: [&str; 3] = ["id_ed25519", "id_ecdsa", "id_rsa"];

/// A server from an SSH config file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfiguredServer {
    pub profile: Profile,
    /// It is only reached through another server or program.
    pub needs_jump: bool,
}

/// Whose config file it is.
#[derive(Clone, Debug)]
pub struct Reader {
    pub home: PathBuf,
    pub user: String,
}

/// Reads the servers with a name of their own, in the order of the file. Patterns such as `*.example.com` only add
/// settings to them. It reads files, so it doesn't belong on the UI thread.
pub fn read_ssh_config(file: &Path, reader: &Reader) -> io::Result<Vec<ConfiguredServer>> {
    let mut config = Config {
        folder: file.parent().map(Path::to_owned).unwrap_or_default(),
        home: reader.home.clone(),
        sections: Vec::new(),
        files: 0,
    };
    config.read(file, &[], 0)?;
    let mut seen = HashSet::new();
    let names = config.sections.iter().filter_map(|section| section.rules.last());
    let names: Vec<String> = names
        .flat_map(|rule| &rule.0)
        .filter(|name| !name.starts_with('!') && !name.contains(['*', '?']))
        .filter(|name| seen.insert(name.to_string()))
        .cloned()
        .collect();
    Ok(names.iter().filter_map(|name| config.server(name, reader)).collect())
}

/// The patterns after `Host`.
#[derive(Clone, Debug)]
struct Rule(Vec<String>);

impl Rule {
    fn matches(&self, name: &str) -> bool {
        let mut is_named = false;
        for pattern in &self.0 {
            match pattern.strip_prefix('!') {
                Some(pattern) if fits(pattern, name) => return false,
                Some(_) => {}
                None => is_named |= fits(pattern, name),
            }
        }
        is_named
    }
}

/// Settings that count for the servers that match every rule.
struct Section {
    rules: Vec<Rule>,
    settings: Vec<(String, String)>,
}

struct Config {
    folder: PathBuf,
    home: PathBuf,
    sections: Vec<Section>,
    files: usize,
}

impl Config {
    fn read(&mut self, file: &Path, outer: &[Rule], depth: usize) -> io::Result<()> {
        self.files += 1;
        let mut bytes = Vec::new();
        std::fs::File::open(file)?.take(LARGEST_FILE).read_to_end(&mut bytes)?;
        let text = String::from_utf8_lossy(&bytes);
        let mut rules = outer.to_vec();
        self.start(&rules);
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((key, values)) = parse(line) else { continue };
            match key.as_str() {
                "host" => {
                    rules = outer.to_vec();
                    rules.push(Rule(values));
                    self.start(&rules);
                }
                "match" => {
                    let is_for_all = matches!(values.as_slice(), [all] if all.eq_ignore_ascii_case("all"));
                    rules = outer.to_vec();
                    // Other conditions depend on more than the name, so their settings are left out.
                    if !is_for_all {
                        rules.push(Rule(Vec::new()));
                    }
                    self.start(&rules);
                }
                "include" => {
                    let files: Vec<_> = values.iter().flat_map(|pattern| self.included(pattern)).collect();
                    for file in files {
                        if depth < DEEPEST_INCLUDE && self.files < MOST_FILES {
                            // Like ssh, a file that is missing or can't be read is skipped.
                            let _ = self.read(&file, &rules, depth + 1);
                        }
                    }
                    self.start(&rules);
                }
                _ => {
                    if let (Some(section), Some(value)) = (self.sections.last_mut(), values.into_iter().next()) {
                        section.settings.push((key, value));
                    }
                }
            }
        }
        Ok(())
    }

    fn start(&mut self, rules: &[Rule]) {
        self.sections.push(Section {
            rules: rules.to_vec(),
            settings: Vec::new(),
        });
    }

    /// The files an `Include` means. Wildcards work in the file name, which is where they are used.
    fn included(&self, pattern: &str) -> Vec<PathBuf> {
        let path = self.folder.join(from_home(pattern, &self.home));
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned());
        let (Some(folder), Some(name)) = (path.parent(), name) else {
            return Vec::new();
        };
        if !name.contains(['*', '?']) {
            return vec![path];
        }
        let Ok(entries) = std::fs::read_dir(folder) else {
            return Vec::new();
        };
        let mut files: Vec<_> = entries
            .filter_map(Result::ok)
            .filter(|entry| {
                let file = entry.file_name();
                let file = file.to_string_lossy();
                fits(&name, &file) && (name.starts_with('.') || !file.starts_with('.'))
            })
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .collect();
        files.sort();
        files
    }

    /// The first value counts, as for `ssh`.
    fn setting(&self, name: &str, key: &str) -> Option<&str> {
        let sections = self.sections.iter();
        let mut settings = sections
            .filter(|section| section.rules.iter().all(|rule| rule.matches(name)))
            .flat_map(|section| &section.settings);
        settings
            .find(|(other, _)| other == key)
            .map(|(_, value)| value.as_str())
    }

    fn server(&self, name: &str, reader: &Reader) -> Option<ConfiguredServer> {
        let host = self.setting(name, "hostname").unwrap_or(name);
        let host = expand(host, &[('h', name)]);
        if host.is_empty() || host.contains(|letter: char| letter.is_whitespace() || letter.is_control()) {
            return None;
        }
        let user = self.setting(name, "user").unwrap_or(&reader.user).to_owned();
        let port = self.setting(name, "port").and_then(|port| port.parse().ok());
        let jumps = ["proxyjump", "proxycommand"].iter().any(|key| {
            let jump = self.setting(name, key);
            jump.is_some_and(|jump| !jump.eq_ignore_ascii_case("none"))
        });
        let mut profile = Profile::new(Protocol::Sftp, host, user);
        profile.auth = self.auth(name, &profile, reader);
        profile.port = port.filter(|port| *port > 0).unwrap_or(profile.port);
        if name != profile.host {
            profile.name = name.to_owned();
        }
        Some(ConfiguredServer {
            profile,
            needs_jump: jumps,
        })
    }

    fn auth(&self, name: &str, profile: &Profile, reader: &Reader) -> Auth {
        let named = self.setting(name, "identityfile");
        let Some(named) = named.filter(|file| !file.eq_ignore_ascii_case("none")) else {
            let keys = USUAL_KEYS.map(|key| self.home.join(".ssh").join(key));
            let usual = keys.into_iter().find(|key| key.is_file());
            return usual.map_or(Auth::Password, |file| Auth::Key { file });
        };
        let home = self.home.to_string_lossy();
        let tokens = [
            ('d', &*home),
            ('h', &profile.host),
            ('n', name),
            ('r', &profile.user),
            ('u', &reader.user),
        ];
        let file = self.home.join(from_home(&expand(named, &tokens), &self.home));
        // A public key picks one of the keys that the agent holds.
        match file.extension().is_some_and(|ending| ending == "pub") {
            true => Auth::Agent,
            false => Auth::Key { file },
        }
    }
}

/// Splits a line into its keyword, in small letters, and what follows it.
fn parse(line: &str) -> Option<(String, Vec<String>)> {
    let line = line.trim();
    if line.starts_with('#') {
        return None;
    }
    let end = line.find(|letter: char| letter.is_whitespace() || letter == '=')?;
    let (key, rest) = line.split_at(end);
    let rest = rest.trim_start();
    let values = words(rest.strip_prefix('=').unwrap_or(rest));
    (!key.is_empty() && !values.is_empty()).then(|| (key.to_lowercase(), values))
}

/// Splits at spaces outside of quotes, up to a comment.
fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut is_quoted = false;
    for letter in text.chars() {
        match letter {
            '"' => {
                is_quoted = !is_quoted;
                word.get_or_insert_default();
            }
            '#' if !is_quoted && word.is_none() => break,
            letter if letter.is_whitespace() && !is_quoted => words.extend(word.take()),
            letter => word.get_or_insert_default().push(letter),
        }
    }
    words.extend(word);
    words
}

/// Whether a name fits a pattern with `*` and `?`.
fn fits(pattern: &str, name: &str) -> bool {
    let (pattern, name): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut at, mut read) = (0, 0);
    let mut star = None;
    while read < name.len() {
        match pattern.get(at) {
            Some('*') => {
                star = Some((at, read));
                at += 1;
            }
            Some(letter) if *letter == '?' || *letter == name[read] => {
                at += 1;
                read += 1;
            }
            _ => {
                let Some((before, from)) = star else { return false };
                star = Some((before, from + 1));
                at = before + 1;
                read = from + 1;
            }
        }
    }
    pattern[at..].iter().all(|letter| *letter == '*')
}

fn from_home(path: &str, home: &Path) -> PathBuf {
    match path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        Some(rest) => home.join(rest),
        None => PathBuf::from(path),
    }
}

/// Fills in tokens such as `%h`. Unknown ones stay as they are.
fn expand(text: &str, tokens: &[(char, &str)]) -> String {
    let mut full = String::with_capacity(text.len());
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        if letter != '%' {
            full.push(letter);
            continue;
        }
        match letters.next() {
            Some('%') => full.push('%'),
            Some(token) => match tokens.iter().find(|(name, _)| *name == token) {
                Some((_, value)) => full.push_str(value),
                None => full.extend(['%', token]),
            },
            None => full.push('%'),
        }
    }
    full
}
