use std::rc::Rc;

use gpui_kit::{
    AnyElement, AnyView, App, Axis, Div, InteractiveElement, IntoElement, ParentElement, Stateful, Styled, WeakEntity,
    Window,
    base::{
        ResizeHandleContext,
        dock::{DockArea, DockAreaRenderer, DropIndicator, TabGroupContext, TabGroupRenderer},
    },
    div,
    prelude::FluentBuilder,
    px,
};

use super::{drop_preview::drop_preview, tab_bar::tab_bar, tab_menu::TabMenus};
use crate::theme::ThemeContext;

pub(super) struct DockSkin {
    area: WeakEntity<DockArea>,
    menus: TabMenus,
}

impl DockSkin {
    pub(super) fn shared(area: WeakEntity<DockArea>, menus: TabMenus) -> Rc<dyn DockAreaRenderer> {
        Rc::new(Self { area, menus })
    }
}

impl DockAreaRenderer for DockSkin {
    fn render_split_handle(&self, handle: &ResizeHandleContext, _: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let colors = cx.colors();
        let between_columns = handle.axis() == Axis::Horizontal;
        let seam = div().flex_none().map(|seam| {
            let seam = if handle.is_active() {
                seam.bg(colors.accent)
            } else {
                seam.bg(colors.line)
            };
            if between_columns {
                seam.w(px(1.)).h_full()
            } else {
                seam.w_full().h(px(1.))
            }
        });
        Some(
            div()
                .flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(seam)
                .into_any_element(),
        )
    }

    fn tab_group_renderer(&self) -> Rc<dyn TabGroupRenderer> {
        Rc::new(TabGroupSkin {
            area: self.area.clone(),
            menus: self.menus.clone(),
        })
    }
}

struct TabGroupSkin {
    area: WeakEntity<DockArea>,
    menus: TabMenus,
}

impl TabGroupRenderer for TabGroupSkin {
    fn frame(&self, group: &TabGroupContext, _: &mut Window, cx: &mut App) -> Stateful<Div> {
        div()
            .id(("group", group.node().as_u64()))
            .relative()
            .bg(cx.colors().background)
    }

    fn content_frame(&self, group: &TabGroupContext, _: &mut Window, _: &mut App) -> Stateful<Div> {
        div().id(("content", group.node().as_u64())).relative()
    }

    fn render_tab_bar(&self, group: &TabGroupContext, window: &mut Window, cx: &mut App) -> AnyElement {
        tab_bar(group, &self.area, &self.menus, window, cx)
    }

    fn render_active_panel(&self, panel: AnyView, _: &TabGroupContext, _: &mut Window, _: &mut App) -> AnyElement {
        div().size_full().child(panel).into_any_element()
    }

    fn render_drop_indicator(&self, drop: DropIndicator, _: &mut Window, cx: &mut App) -> Option<AnyElement> {
        Some(drop_preview(drop.placement(), drop.bounds().size, cx))
    }
}
