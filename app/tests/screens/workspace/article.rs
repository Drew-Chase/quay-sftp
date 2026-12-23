use super::*;

#[test]
fn links_lead_to_files_beside_the_article_only() {
    let folder = RemotePath::new("/srv/api");
    let path_of = |link: &str| beside(&folder, link).map(|path| path.to_string());
    assert_eq!(
        path_of("docs/my%20picture.png?raw=1"),
        Some("/srv/api/docs/my picture.png".to_owned())
    );
    assert_eq!(path_of("../other.md#part"), Some("/srv/other.md".to_owned()));
    assert_eq!(path_of("/etc/hosts"), Some("/etc/hosts".to_owned()));
    for elsewhere in [
        "#part",
        "https://example.com/a.png",
        "//example.com/a.png",
        "file:///c:/a",
        "javascript:x",
    ] {
        assert_eq!(path_of(elsewhere), None, "{elsewhere}");
    }
}

#[test]
fn the_head_of_a_page_is_left_out() {
    assert_eq!(without_head("<HEAD><title>a</title></HEAD><p>b"), "<p>b");
    assert_eq!(without_head("<p>b"), "<p>b");
}
