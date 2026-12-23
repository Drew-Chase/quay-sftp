use gpui_kit::Rgba;

use super::{Tokens, oklch};

fn assert_close(color: Rgba, [r, g, b]: [f32; 3]) {
    let is_close = |left: f32, right: f32| (left - right).abs() < 0.01;
    assert!(
        is_close(color.r, r) && is_close(color.g, g) && is_close(color.b, b),
        "{color:?}"
    );
}

#[test]
fn the_embedded_tokens_are_valid() {
    let tokens = Tokens::embedded();
    assert_eq!(Rgba::from(tokens.colors.background).r, 0.);
    assert_eq!(tokens.code_size, 12.5);
}

#[test]
fn converts_oklch_like_css_does() {
    assert_close(oklch(1., 0., 0.).into(), [1., 1., 1.]);
    assert_close(oklch(0.627_955, 0.257_683, 29.234).into(), [1., 0., 0.]);
    assert_close(oklch(0.519_752, 0.176_858, 142.495).into(), [0., 0.5, 0.]);
}
