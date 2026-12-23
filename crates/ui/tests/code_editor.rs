use super::language_of;

#[test]
fn picks_the_language_from_the_name() {
    assert_eq!(language_of("Server.TS"), "typescript");
    assert_eq!(language_of(".env.production"), "bash");
    assert_eq!(language_of("Makefile"), "make");
    assert_eq!(language_of("notes"), "text");
}
