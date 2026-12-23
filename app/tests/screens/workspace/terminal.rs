use gpui_kit::{point, size};

use super::*;

#[test]
fn folders_are_quoted_for_the_shell() {
    assert_eq!(quoted("/srv/my files"), "'/srv/my files'");
    assert_eq!(quoted("/it's; rm -rf"), r"'/it'\''s; rm -rf'");
}

#[test]
fn positions_become_cells() {
    let metrics = Metrics {
        origin: point(px(100.), px(50.)),
        area: size(px(800.), px(400.)),
        cell_width: px(8.),
        line_height: px(20.),
    };
    assert_eq!(metrics.grid(), (100, 20));
    let cell = metrics.cell_at(point(px(117.), px(95.)));
    assert_eq!((cell.row, cell.column, cell.right_half), (2, 2, false));
    let outside = metrics.cell_at(point(px(0.), px(9000.)));
    assert_eq!((outside.row, outside.column), (19, 0));
}
