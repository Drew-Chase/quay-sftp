use gpui_kit::AssetSource;

use super::{Icon, IconAssets};

#[test]
fn every_icon_has_a_drawing() {
    for icon in Icon::ALL {
        let drawing = IconAssets.load(&icon.path());
        assert!(matches!(drawing, Ok(Some(_))), "{} is missing", icon.path());
    }
}
