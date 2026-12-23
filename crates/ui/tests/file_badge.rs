use super::{Icon, Mark, kind_of};

#[test]
fn reads_the_kind_from_the_ending() {
    assert_eq!(kind_of("server.TS").unwrap().1, Mark::Letters("TS"));
    assert_eq!(kind_of("backup.tar.gz").unwrap().1, Mark::Letters("ZIP"));
    assert!(kind_of("Makefile").is_none());
}

#[test]
fn environment_files_look_locked() {
    assert_eq!(kind_of(".env.production").unwrap().1, Mark::Icon(Icon::Lock));
}
