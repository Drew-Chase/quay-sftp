# quay_ui

The look of Quay: colors, fonts, icons, controls and the dock's appearance, on top of `gpui-kit`. It knows nothing
about files or servers.

- Call `gpui_kit::init` and then `quay_ui::init`, and start the application with `icon::IconAssets`.
- Most screens need only `use quay_ui::prelude::*`.
- Colors, radii and font sizes come from [`.design/tokens.json`](../../.design/tokens.json). Read them with `cx.colors()`.
- A dock panel implements `gpui-kit`'s `Panel` and our `dock::PanelFace`, and is registered with `dock::register_face`.

See every control with `just gallery`.
