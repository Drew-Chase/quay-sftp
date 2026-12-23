use super::*;

fn one(slot: Slot) -> Arrangement {
    Arrangement::tabs([slot])
}

fn files_and_terminal() -> Arrangement {
    Arrangement::row([
        (1., one(Slot::Places)),
        (
            3.,
            Arrangement::column([(2., one(Slot::Files(0))), (1., one(Slot::Terminal(0)))]),
        ),
    ])
}

#[test]
fn empty_groups_and_splits_disappear() {
    let left = files_and_terminal().without(Slot::Terminal(0)).unwrap();
    let expected = Arrangement::row([(1., one(Slot::Places)), (3., one(Slot::Files(0)))]);
    assert_eq!(left, expected);
    assert_eq!(one(Slot::Editor).without(Slot::Editor), None);
}

#[test]
fn a_split_in_the_same_direction_joins_its_neighbors() {
    let layout = files_and_terminal().with_split_beside(Slot::Files(0), Side::Bottom, 0.5, Slot::Transfers);
    let Arrangement::Split { parts, .. } = &layout else {
        panic!()
    };
    let Arrangement::Split { direction, parts } = &parts[1].content else {
        panic!()
    };
    assert_eq!(*direction, Direction::Column);
    assert_eq!(parts.iter().map(|part| part.size).collect::<Vec<_>>(), [1., 1., 1.]);
}

#[test]
fn the_front_tab_stays_in_front() {
    let tabs = Arrangement::Tabs {
        slots: vec![Slot::Files(0), Slot::Files(1), Slot::Files(2)],
        active: 2,
    };
    let fewer = tabs.clone().without(Slot::Files(0)).unwrap();
    assert_eq!(fewer.shown().collect::<Vec<_>>(), [Slot::Files(2)]);
    let more = tabs.replace(Slot::Files(0), &[Slot::Files(7), Slot::Files(8)], 0);
    assert_eq!(more.shown().collect::<Vec<_>>(), [Slot::Files(2)]);
    let added = more.with_tab_after(Slot::Files(7), Slot::Files(9));
    assert_eq!(added.shown().collect::<Vec<_>>(), [Slot::Files(9)]);
}

#[test]
fn shapes_ignore_sizes() {
    let same = Arrangement::row([(9., one(Slot::Places)), (1., one(Slot::Editor))]);
    let other = Arrangement::row([(1., one(Slot::Places)), (1., one(Slot::Editor))]);
    assert!(same.has_same_shape(&other));
    assert!(!same.has_same_shape(&one(Slot::Places)));
}
