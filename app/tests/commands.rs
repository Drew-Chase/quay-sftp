use std::collections::HashSet;

use super::*;

#[test]
fn every_shortcut_is_valid_and_used_once() {
    let mut used = HashSet::new();
    for command in all().iter().filter(|command| command.shortcut.is_some()) {
        assert!(command.shortcut_text().is_some(), "{}", command.title);
        assert!(used.insert(command.shortcut), "{} is used twice", command.title);
    }
}

#[test]
fn the_shell_keeps_its_control_letters() {
    assert!(belongs_to_the_shell("ctrl-w"));
    assert!(!belongs_to_the_shell("ctrl-shift-n"));
    assert!(!belongs_to_the_shell("ctrl-`"));
}
