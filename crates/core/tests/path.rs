use super::*;

#[test]
fn typed_paths_are_cleaned_up() {
    for (typed, expected) in [
        ("", "/"),
        ("/", "/"),
        ("var//www/", "/var/www"),
        ("/var/./www/../log", "/var/log"),
        ("/../../etc", "/etc"),
        ("/a\\b", "/a\\b"),
        ("/a\r\nDELE b", "/aDELE b"),
    ] {
        assert_eq!(RemotePath::new(typed).as_str(), expected, "{typed}");
    }
}

#[test]
fn a_name_can_never_lead_out_of_its_folder() {
    let folder = RemotePath::new("/srv");
    assert_eq!(folder.join("site").unwrap().as_str(), "/srv/site");
    assert_eq!(RemotePath::root().join("srv").unwrap().as_str(), "/srv");
    for name in ["", ".", "..", "../etc", "/etc", "a/b", "a\0", "a\r\nDELE b"] {
        assert!(folder.join(name).is_err(), "{name:?}");
    }
}

#[test]
fn parents_end_at_the_root() {
    let path = RemotePath::new("/var/www");
    assert_eq!(path.name(), "www");
    assert_eq!(path.parent(), Some(RemotePath::new("/var")));
    assert_eq!(RemotePath::root().parent(), None);
    let trail: Vec<_> = path.trail().iter().map(ToString::to_string).collect();
    assert_eq!(trail, ["/", "/var", "/var/www"]);
}

#[test]
fn a_similar_name_is_not_inside_a_folder() {
    let folder = RemotePath::new("/var/www");
    assert!(RemotePath::new("/var/www/a").is_within(&folder));
    assert!(folder.is_within(&folder));
    assert!(!RemotePath::new("/var/www2").is_within(&folder));
    assert!(folder.is_within(&RemotePath::root()));
}
