use super::*;

#[test]
fn narrow_lists_drop_the_less_important_columns() {
    let fitting = |width: f32| fitting_columns(&Column::ALL, px(width));
    assert_eq!(fitting(900.), Column::ALL);
    assert_eq!(
        fitting(600.),
        [Column::Name, Column::Size, Column::Modified, Column::Permissions]
    );
    assert_eq!(fitting(200.), [Column::Name]);
    assert_eq!(
        fitting(0.),
        Column::ALL,
        "nothing is hidden before the first measurement"
    );
}
