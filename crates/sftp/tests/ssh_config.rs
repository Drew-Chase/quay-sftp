use std::fs;
use std::path::Path;

use quay_core::Auth;
use quay_sftp::{ConfiguredServer, Reader, read_ssh_config};
use tempfile::TempDir;

struct Home(TempDir);

impl Home {
    fn new(files: &[(&str, &str)]) -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        for (name, text) in files {
            let file = home.path().join(".ssh").join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        home
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn servers(&self) -> Vec<ConfiguredServer> {
        let reader = Reader {
            home: self.path().to_owned(),
            user: "me".to_owned(),
        };
        read_ssh_config(&self.path().join(".ssh/config"), &reader).unwrap()
    }
}

fn addresses(servers: &[ConfiguredServer]) -> Vec<String> {
    let text = |server: &ConfiguredServer| format!("{} {}", server.profile.title(), server.profile.address());
    servers.iter().map(text).collect()
}

#[test]
fn servers_get_their_own_settings_and_the_shared_ones() {
    let home = Home::new(&[(
        "config",
        "\u{feff}# my servers\r\nHost web\r\n  HostName web.example.com\r\n  Port=2200\r\n  User deploy # not root\r\n\r\n\
         host \"db one\" db\r\n\tHostName = %h.internal\r\n\r\nHost plain.example.com\r\n\r\n\
         Host * !db\r\n  User shared\r\n  Port 1\r\n",
    )]);
    assert_eq!(
        addresses(&home.servers()),
        [
            "web deploy@web.example.com:2200",
            "db me@db.internal",
            "plain.example.com shared@plain.example.com:1",
        ]
    );
}

#[test]
fn keys_are_found() {
    let home = Home::new(&[
        (
            "config",
            "Host own\n IdentityFile ~/.ssh/work_%r\n User ann\nHost agent\n IdentityFile ~/.ssh/id.pub\nHost usual\n",
        ),
        ("id_rsa", "a key"),
    ]);
    let auths: Vec<_> = home.servers().into_iter().map(|server| server.profile.auth).collect();
    let key = |name: &str| Auth::Key {
        file: home.path().join(".ssh").join(name),
    };
    assert_eq!(auths.len(), 3);
    assert_eq!(auths[0], key("work_ann"));
    assert_eq!(auths[1], Auth::Agent);
    assert_eq!(auths[2], key("id_rsa"));
}

#[test]
fn without_a_key_the_password_is_asked() {
    let home = Home::new(&[("config", "Host a\n")]);
    assert_eq!(home.servers()[0].profile.auth, Auth::Password);
}

#[test]
fn servers_behind_others_are_marked() {
    let home = Home::new(&[(
        "config",
        "Host a\n ProxyJump gate\nHost b\n ProxyCommand nc %h\nHost c\n ProxyJump none\nHost gate\n",
    )]);
    let jumps: Vec<_> = home.servers().iter().map(|server| server.needs_jump).collect();
    assert_eq!(jumps, [true, true, false, false]);
}

#[test]
fn included_files_count_where_they_are_named() {
    let home = Home::new(&[
        (
            "config",
            "Include conf.d/*.conf missing\nHost last\nMatch user root\n Port 9\nMatch all\n Port 7\n",
        ),
        ("conf.d/a.conf", "Host first\n Port 5\n"),
        ("conf.d/b.conf", "Host second\n"),
        ("conf.d/ignored.txt", "Host never\n"),
    ]);
    assert_eq!(
        addresses(&home.servers()),
        ["first me@first:5", "second me@second:7", "last me@last:7"].map(|line| line.to_owned())
    );
}

#[test]
fn files_that_include_themselves_end() {
    let home = Home::new(&[("config", "Host a\nInclude config config config\n")]);
    assert_eq!(home.servers().len(), 1);
}

#[test]
fn a_missing_file_is_an_error() {
    let reader = Reader {
        home: "nowhere".into(),
        user: String::new(),
    };
    let error = read_ssh_config(Path::new("nowhere/config"), &reader).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}
