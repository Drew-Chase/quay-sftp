use serde_json::json;

use super::*;

#[test]
fn saved_layouts_come_back() {
    for preset in Preset::ALL {
        let layout = preset.arrangement();
        let written = write_layout(layout.clone(), &BeforeHiding::new()).unwrap();
        assert_eq!(read_layout(written), Some((layout, BeforeHiding::new())));
    }
}

#[test]
fn open_tabs_are_not_saved() {
    let layout = filled(
        Preset::EditorOverTerminal.arrangement(),
        &[Slot::Files(3), Slot::Files(4)],
        &[Slot::Terminal(5)],
        &[Slot::Document(6), Slot::Document(7)],
    );
    let (read, _) = read_layout(write_layout(layout, &BeforeHiding::new()).unwrap()).unwrap();
    assert!(read.has_same_shape(&Preset::EditorOverTerminal.arrangement()));
}

#[test]
fn unusable_layouts_are_refused() {
    let files = json!({ "tabs": { "slots": [{ "files": 0 }], "active": 0 } });
    assert!(read_layout(json!({ "version": 1, "layout": files })).is_some());
    assert!(read_layout(json!({ "version": 2, "layout": files })).is_none());
    let out_of_range = json!({ "tabs": { "slots": [{ "files": 0 }], "active": 4 } });
    assert!(read_layout(json!({ "version": 1, "layout": out_of_range })).is_none());
    let without_files = json!({ "tabs": { "slots": ["places"], "active": 0 } });
    assert!(read_layout(json!({ "version": 1, "layout": without_files })).is_none());
    let twice = json!({ "tabs": { "slots": ["places", { "files": 0 }, "places"], "active": 0 } });
    assert!(read_layout(json!({ "version": 1, "layout": twice })).is_none());
}

#[test]
fn the_places_of_hidden_panels_are_saved() {
    let before = Preset::EditorOverTerminal.arrangement();
    let hidden = before.clone().without(TERMINAL).unwrap();
    let remembered = BeforeHiding::from([(TERMINAL, before)]);
    let written = write_layout(hidden.clone(), &remembered).unwrap();
    assert_eq!(read_layout(written), Some((hidden, remembered)));
}

#[test]
fn unusable_places_of_hidden_panels_are_left_out() {
    let files = json!({ "tabs": { "slots": [{ "files": 0 }], "active": 0 } });
    let hidden = json!([{ "slot": "places", "before": files }]);
    let saved = json!({ "version": 1, "layout": files, "hidden": hidden });
    let (_, before_hiding) = read_layout(saved).unwrap();
    assert!(before_hiding.is_empty());
}

#[test]
fn a_preset_without_an_editor_keeps_open_files() {
    let layout = filled(
        Preset::FilesOnly.arrangement(),
        &[Slot::Files(1)],
        &[],
        &[Slot::Document(2), Slot::Document(3)],
    );
    assert!(layout.contains(Slot::Document(2)) && layout.contains(Slot::Document(3)));
}

#[test]
fn a_hidden_panel_returns_to_its_place() {
    let before = Preset::EditorOverTerminal.arrangement();
    let hidden = before.clone().without(Slot::Terminal(0)).unwrap();
    let files = Slot::Files(0);
    assert_eq!(with_panel(hidden, Slot::Terminal(0), Some(&before), files), before);
    let other = Preset::FilesOnly.arrangement();
    let shown = with_panel(other, Slot::Terminal(0), None, files);
    assert!(shown.has_same_shape(&Preset::TerminalBelow.arrangement()));
}
