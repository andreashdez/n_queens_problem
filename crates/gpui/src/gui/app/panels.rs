//! Controls fit their content; Charts take the remaining space. Only the shared
//! width is draggable. Fitting a smaller window never changes the saved width.

use gpui::{
    Context, CursorStyle, Div, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Size, Stateful,
    Window, div, prelude::*, px, rgb,
};

use super::{NQueensApp, Theme, compact_button, keys, tip};
use crate::gui::widgets::beside_segmented;

pub(super) const PADDING: f32 = 16.0;
pub(super) const BOTH_EDGES: f32 = 2.0 * PADDING;
pub(super) const SIDEBAR_GAP: f32 = 24.0;
const MIN_SIDEBAR: f32 = 360.0;
const MIN_BOARD_AREA: f32 = 640.0;

#[derive(Clone, Copy)]
pub(super) enum Panel {
    Controls,
    Charts,
}

fn fit_width(width: f32, viewport: Size<Pixels>) -> f32 {
    let max = f32::from(viewport.width) - BOTH_EDGES - SIDEBAR_GAP - MIN_BOARD_AREA;
    width.clamp(MIN_SIDEBAR, max.max(MIN_SIDEBAR))
}

impl NQueensApp {
    pub(super) fn sidebar_width(&self, viewport: Size<Pixels>) -> Option<f32> {
        (!(self.focus_mode || self.panels.controls_hidden && self.panels.charts_hidden))
            .then(|| fit_width(self.panels.sidebar_width.unwrap_or(400.0), viewport))
    }

    pub(super) fn toggle_panel(
        &mut self,
        panel: Panel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hidden = match panel {
            Panel::Controls => &mut self.panels.controls_hidden,
            Panel::Charts => &mut self.panels.charts_hidden,
        };
        *hidden = !*hidden;
        self.layout_changed(window, cx);
        self.panels_changed(cx);
    }

    pub(super) fn panels_changed(&mut self, cx: &Context<Self>) {
        keys::check_view_menu(self);
        self.persist(cx);
    }

    pub(super) fn render_sidebar(
        &self,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .h_full()
            .w(px(width))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_4()
            .when(!self.panels.controls_hidden, |column| {
                column.child(self.render_side_panel(theme, cx))
            })
            .when(!self.panels.charts_hidden, |column| {
                column.child(self.render_charts(theme, cx))
            })
    }

    pub(super) fn panel_header(
        &self,
        panel: Panel,
        tabs: Stateful<Div>,
        action: Stateful<Div>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let (id, hint) = match panel {
            Panel::Controls => ("hide-controls", "Hide Controls"),
            Panel::Charts => ("hide-charts", "Hide Charts"),
        };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .child(tabs)
            .child(beside_segmented(action).ml_auto())
            .child(
                compact_button(theme, id, "×", true)
                    .debug_selector(move || id.to_owned())
                    .tooltip(tip(theme, hint))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.toggle_panel(panel, window, cx);
                    })),
            )
    }

    /// Keep a way back even on platforms without a native View menu.
    pub(super) fn show_panel_button(
        &self,
        panel: Panel,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let (id, label, hint) = match panel {
            Panel::Controls => ("show-controls", "Controls", "Show Controls"),
            Panel::Charts => ("show-charts", "Charts", "Show Charts"),
        };
        compact_button(theme, id, label, true)
            .debug_selector(move || id.to_owned())
            .tooltip(tip(theme, hint))
            .on_click(cx.listener(move |this, _, window, cx| this.toggle_panel(panel, window, cx)))
    }

    pub(super) fn divider(&self, theme: &'static Theme, cx: &Context<Self>) -> impl IntoElement {
        let id = "sidebar-resize";
        div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .group(id)
            .w(px(SIDEBAR_GAP))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::ResizeLeftRight)
            .tooltip(tip(theme, "Drag to resize · Double-click to reset"))
            .child(
                div()
                    .w(px(3.0))
                    .h(px(40.0))
                    .rounded_full()
                    .bg(rgb(if self.resizing {
                        theme.accent
                    } else {
                        theme.button_hover
                    }))
                    .group_hover(id, move |grip| grip.bg(rgb(theme.accent))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        this.panels.sidebar_width = None;
                        this.persist(cx);
                    } else {
                        this.resizing = true;
                    }
                    cx.notify();
                }),
            )
    }

    /// Keep the drag active off the grip without panning or previewing a plot
    /// as the pointer crosses it. Save once, on release.
    pub(super) fn resize_overlay(cx: &Context<Self>) -> Div {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    this.end_resize(cx);
                    return;
                }
                let size = window.viewport_size();
                let width = f32::from(size.width - event.position.x) - PADDING - SIDEBAR_GAP / 2.0;
                let next = Some(fit_width(width, size).round());
                if this.panels.sidebar_width != next {
                    this.panels.sidebar_width = next;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_resize(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_resize(cx)),
            )
    }

    fn end_resize(&mut self, cx: &mut Context<Self>) {
        self.resizing = false;
        self.persist(cx);
        cx.notify();
    }
}
