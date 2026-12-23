use super::*;
use crate::screens::palette::items::Target;
use quay_ui::prelude::Icon;

fn item(group: Group, search: &str) -> Item {
    Item {
        group,
        target: Target::Command(0),
        label: search.to_owned(),
        detail: String::new(),
        icon: Icon::File,
        search: search.to_owned(),
    }
}

#[test]
fn groups_appear_in_order_and_only_with_a_match() {
    let items = [
        item(Group::Commands, "New folder"),
        item(Group::Places, "/new"),
        item(Group::Connections, "Work"),
    ];
    let groups: Vec<Group> = search("new", &items).iter().map(|section| section.group).collect();
    assert_eq!(groups, [Group::Places, Group::Commands]);
    assert!(search("zzz", &items).is_empty());
}

#[test]
fn the_best_match_comes_first_within_a_group() {
    let items = [item(Group::Places, "/srv/logs"), item(Group::Places, "/logs")];
    assert_eq!(search("logs", &items)[0].hits, [1, 0]);
}

#[test]
fn an_empty_query_keeps_the_original_order() {
    let items = [item(Group::Places, "/b"), item(Group::Places, "/a")];
    assert_eq!(search("", &items)[0].hits, [0, 1]);
}

#[test]
fn a_result_maps_to_its_row_after_the_group_headings() {
    let section = |group, hits| Section { group, hits };
    let sections = [section(Group::Places, vec![0, 1]), section(Group::Commands, vec![2])];
    assert_eq!(child_index(&sections, 0), 1);
    assert_eq!(child_index(&sections, 1), 2);
    assert_eq!(child_index(&sections, 2), 4);
}
