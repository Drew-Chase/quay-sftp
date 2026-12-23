use super::*;

#[test]
fn saving_an_unchanged_file_changes_no_byte() {
    for bytes in [
        &b"one\ntwo\n"[..],
        b"one\r\ntwo\r\n",
        b"\xef\xbb\xbfone\r\ntwo",
        b"one\r\ntwo\nthree\r\n",
        b"lonely\rreturn",
        b"",
    ] {
        let (text, encoding) = decode(bytes.to_vec()).unwrap();
        assert_eq!(encode(&text, encoding), bytes, "{encoding:?}");
    }
}

#[test]
fn windows_lines_look_like_others_in_the_editor() {
    let (text, encoding) = decode(b"one\r\ntwo".to_vec()).unwrap();
    assert_eq!((text.as_str(), encoding.line_ending), ("one\ntwo", LineEnding::Windows));
}

#[test]
fn what_saving_would_damage_is_refused() {
    assert!(decode(b"\x7fELF\0\0".to_vec()).is_err());
    assert!(decode(b"caf\xe9".to_vec()).is_err());
}
