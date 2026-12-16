//! Drag either divider to size the sidebar. Only user choices are saved;
//! shrinking the window temporarily fits the panels without losing those choices.

use gpui::{
    Context, CursorStyle, Div, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Size, div,
    prelude::*, px, rgb,
};

use super::{NQueensApp, PanelSizes, Theme, tip};

pub(super) const PADDING: f32 = 16.0;
pub(super) const BOTH_EDGES: f32 = 2.0 * PADDING;
pub(super) const SIDEBAR_GAP: f32 = 24.0;
const CHART_GAP: f32 = 16.0;
const MIN_SIDEBAR: f32 = 360.0;
const MIN_BOARD_AREA: f32 = 640.0;
const MIN_SETTINGS: f32 = 150.0;
const MIN_CHARTS: f32 = 360.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Divider {
    Sidebar,
    Charts,
}

impl Divider {
    const fn cursor(self) -> CursorStyle {
        match self {
            Self::Sidebar => CursorStyle::ResizeLeftRight,
            Self::Charts => CursorStyle::ResizeUpDown,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Sidebar {
    pub(super) width: f32,
    settings_height: Option<f32>,
}

fn fit_width(width: f32, viewport: Size<Pixels>) -> f32 {
    let max = f32::from(viewport.width) - BOTH_EDGES - SIDEBAR_GAP - MIN_BOARD_AREA;
    width.clamp(MIN_SIDEBAR, max.max(MIN_SIDEBAR))
}

fn fit_height(height: f32, viewport: Size<Pixels>) -> f32 {
    let max = f32::from(viewport.height) - BOTH_EDGES - CHART_GAP - MIN_CHARTS;
    height.clamp(MIN_SETTINGS, max.max(MIN_SETTINGS))
}

impl PanelSizes {
    pub(super) fn fitted(self, viewport: Size<Pixels>) -> Sidebar {
        Sidebar {
            width: fit_width(self.sidebar_width.unwrap_or(400.0), viewport),
            settings_height: self.settings_height.map(|h| fit_height(h, viewport)),
        }
    }
}

impl NQueensApp {
    pub(super) fn render_sidebar(
        &self,
        sidebar: Sidebar,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .h_full()
            .w(px(sidebar.width))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .child(
                self.render_side_panel(theme, cx)
                    .when_some(sidebar.settings_height, |panel, height| panel.h(px(height))),
            )
            .child(self.divider(Divider::Charts, theme, cx))
            .child(self.render_charts(theme, cx))
    }

    pub(super) fn divider(
        &self,
        divider: Divider,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let (id, grip_width, grip_height) = match divider {
            Divider::Sidebar => ("sidebar-resize", 3.0, 40.0),
            Divider::Charts => ("charts-resize", 40.0, 3.0),
        };
        let active = self.resizing == Some(divider);
        div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .group(id)
            .map(|handle| match divider {
                Divider::Sidebar => handle.w(px(SIDEBAR_GAP)).h_full(),
                Divider::Charts => handle.w_full().h(px(CHART_GAP)),
            })
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor(divider.cursor())
            .tooltip(tip(theme, "Drag to resize · Double-click to reset"))
            .child(
                div()
                    .w(px(grip_width))
                    .h(px(grip_height))
                    .rounded_full()
                    .bg(rgb(if active {
                        theme.accent
                    } else {
                        theme.button_hover
                    }))
                    .group_hover(id, move |grip| grip.bg(rgb(theme.accent))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        match divider {
                            Divider::Sidebar => this.panels.sidebar_width = None,
                            Divider::Charts => this.panels.settings_height = None,
                        }
                        this.persist(cx);
                    } else {
                        this.resizing = Some(divider);
                    }
                    cx.notify();
                }),
            )
    }

    /// Keep the drag active off the grip without panning or previewing a plot
    /// as the pointer crosses it. Save once, on release.
    pub(super) fn resize_overlay(divider: Divider, cx: &Context<Self>) -> Div {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .cursor(divider.cursor())
            .on_mouse_move(
                cx.listener(move |this, event: &MouseMoveEvent, window, cx| {
                    if event.pressed_button != Some(MouseButton::Left) {
                        this.end_resize(cx);
                        return;
                    }
                    let size = window.viewport_size();
                    let (preference, value) = match divider {
                        Divider::Sidebar => {
                            let width = f32::from(size.width - event.position.x)
                                - PADDING
                                - SIDEBAR_GAP / 2.0;
                            (&mut this.panels.sidebar_width, fit_width(width, size))
                        }
                        Divider::Charts => {
                            let height = f32::from(event.position.y) - PADDING - CHART_GAP / 2.0;
                            (&mut this.panels.settings_height, fit_height(height, size))
                        }
                    };
                    let next = Some(value.round());
                    if *preference != next {
                        *preference = next;
                        cx.notify();
                    }
                }),
            )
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
        self.resizing = None;
        self.persist(cx);
        cx.notify();
    }
}
