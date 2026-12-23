use super::*;

fn launch(arguments: &[&str]) -> Launch {
    Launch::from_arguments(arguments.iter().map(OsString::from))
}

#[test]
fn arguments_choose_what_happens() {
    assert_eq!(launch(&[]), Launch::Open);
    assert_eq!(launch(&["--version"]), Launch::ShowVersion);
    assert_eq!(launch(&["-h"]), Launch::ShowUsage);
    assert_eq!(
        launch(&["--nonsense"]),
        Launch::Refuse("Unknown argument --nonsense.".to_owned())
    );
}
