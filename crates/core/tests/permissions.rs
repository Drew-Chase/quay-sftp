use super::*;

#[test]
fn permissions_read_like_ls() {
    for (mode, text) in [
        (0o755, "rwxr-xr-x"),
        (0o600, "rw-------"),
        (0o4755, "rwsr-xr-x"),
        (0o1777, "rwxrwxrwt"),
        (0o2644, "rw-r-Sr--"),
    ] {
        assert_eq!(Permissions::from_mode(mode).to_string(), text);
    }
}

#[test]
fn only_real_octal_numbers_are_accepted() {
    assert_eq!(Permissions::from_octal("0644"), Some(Permissions::from_mode(0o644)));
    assert_eq!(
        Permissions::from_octal("755").map(Permissions::octal).as_deref(),
        Some("755")
    );
    for text in ["", "7", "888", "+644", "00644"] {
        assert_eq!(Permissions::from_octal(text), None, "{text}");
    }
}

#[test]
fn the_file_type_is_left_out() {
    let permissions = Permissions::from_mode(0o100600);
    assert_eq!(permissions.mode(), 0o600);
    assert!(permissions.is_private());
    assert!(!permissions.with(0o040, true).is_private());
}
