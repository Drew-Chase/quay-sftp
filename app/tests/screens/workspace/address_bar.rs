use super::*;

#[test]
fn typed_folders_are_resolved_like_cd() {
    let (current, home) = (RemotePath::new("/srv/app"), RemotePath::new("/home/me"));
    let go = |typed| resolve(typed, &current, &home).to_string();
    assert_eq!(go("/etc"), "/etc");
    assert_eq!(go("logs"), "/srv/app/logs");
    assert_eq!(go(".."), "/srv");
    assert_eq!(go("~"), "/home/me");
    assert_eq!(go("~/bin"), "/home/me/bin");
    assert_eq!(go("~old"), "/srv/app/~old");
}
