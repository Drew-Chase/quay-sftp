use super::*;

#[test]
fn only_pages_in_view_are_drawn() {
    let pages = [size(100., 200.), size(300., 200.), size(100., 200.)];
    let places = Places::new(pages.into_iter(), 2., size(px(500.), px(400.)));
    assert_eq!(places.size.width, px(648.));
    assert_eq!(places.pages[0].left(), px(224.));
    assert_eq!(places.pages[1].top(), px(24. + 400. + 16.));
    assert_eq!(places.visible(px(0.), px(400.)), 0..1);
    assert_eq!(places.visible(px(300.), px(400.)), 0..2);
    assert_eq!(places.visible(px(900.), px(400.)), 2..3);
}

#[test]
fn a_small_page_is_in_the_middle() {
    let places = Places::new([size(100., 100.)].into_iter(), 1., size(px(500.), px(300.)));
    assert_eq!(places.pages[0].origin, point(px(200.), px(100.)));
}
