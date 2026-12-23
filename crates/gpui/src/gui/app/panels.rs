//! Controls fit their content; Charts take the remaining space. Only the shared
//! width is draggable. Fitting a smaller window never changes the saved width.
//!
//! A window too narrow for a board beside the sidebar shows the board alone, and opens
//! one panel at a time as a drawer over it. The saved panels return with the width.

use gpui::{
    AccessibleAction, Context, CursorStyle, Div, MouseButton, MouseDownEvent, MouseMoveEvent,
    Orientation, Pixels, Role, Size, Stateful, Window, canvas, div, prelude::*, px, rgb,
};

use super::{
    Direction, Hinted, Hints, NQueensApp, Theme,
    keys::{self, ResetSidebar, StepSidebar},
    toolbar::{TOOLBAR_HEIGHT, button_base, icons},
};
use crate::gui::widgets::{beside_segmented, control};

/// The height the tabs give a panel's header, for square buttons beside them.
pub(super) const HEADER_HEIGHT: f32 = 28.5;
pub(super) const PADDING: f32 = 16.0;
pub(super) const BOTH_EDGES: f32 = 2.0 * PADDING;
pub(super) const SIDEBAR_GAP: f32 = 24.0;
const MIN_SIDEBAR: f32 = 360.0;
const MIN_BOARD_AREA: f32 = 640.0;
/// The narrowest window with a sidebar.
const MIN_WIDE: f32 = BOTH_EDGES + MIN_BOARD_AREA + SIDEBAR_GAP + MIN_SIDEBAR;
const DEFAULT_SIDEBAR: f32 = 400.0;
/// How far one key press moves the divider.
const SIDEBAR_STEP: f32 = 20.0;
/// The key context of the focused divider, which takes ← and →.
pub(super) const DIVIDER_CONTEXT: &str = "Divider";
const DRAWER_GAP: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Panel {
    Controls,
    Charts,
}

fn max_width(viewport: Size<Pixels>) -> f32 {
    let max = f32::from(viewport.width) - BOTH_EDGES - SIDEBAR_GAP - MIN_BOARD_AREA;
    max.max(MIN_SIDEBAR)
}

fn fit_width(width: f32, viewport: Size<Pixels>) -> f32 {
    width.clamp(MIN_SIDEBAR, max_width(viewport))
}

impl NQueensApp {
    /// Whether the window is too narrow for a sidebar beside the board.
    pub(super) fn is_compact(&self) -> bool {
        self.content_width.is_some_and(|width| width < px(MIN_WIDE))
    }

    /// Follows the window's width. Crossing into or out of the compact layout closes
    /// the drawer.
    pub(super) fn window_resized(&mut self, width: Pixels) {
        let compact = self.is_compact();
        self.content_width = Some(width);
        if compact != self.is_compact() {
            self.drawer = None;
            keys::check_view_menu(self);
        }
    }

    /// Whether `panel` is open, or would be outside Focus mode.
    pub(super) fn shows(&self, panel: Panel) -> bool {
        if self.is_compact() {
            return self.drawer == Some(panel);
        }
        match panel {
            Panel::Controls => !self.panels.controls_hidden,
            Panel::Charts => !self.panels.charts_hidden,
        }
    }

    pub(super) fn sidebar_width(&self, viewport: Size<Pixels>) -> Option<f32> {
        let open = self.shows(Panel::Controls) || self.shows(Panel::Charts);
        (open && !self.focus_mode && !self.is_compact()).then(|| {
            fit_width(
                self.panels.sidebar_width.unwrap_or(DEFAULT_SIDEBAR),
                viewport,
            )
        })
    }

    /// Opens `panel` if it is not.
    pub(super) fn reveal_panel(&mut self, panel: Panel, cx: &Context<Self>) {
        if self.shows(panel) {
            return;
        }
        if self.is_compact() {
            self.drawer = Some(panel);
            keys::check_view_menu(self);
        } else {
            match panel {
                Panel::Controls => self.panels.controls_hidden = false,
                Panel::Charts => self.panels.charts_hidden = false,
            }
            self.panels_changed(cx);
        }
    }

    pub(super) fn close_drawer(&mut self) -> bool {
        let open = !self.focus_mode && self.drawer.take().is_some();
        if open {
            keys::check_view_menu(self);
        }
        open
    }

    pub(super) fn toggle_panel(
        &mut self,
        panel: Panel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.shows(panel) {
            self.reveal_panel(panel, cx);
        } else if self.is_compact() {
            self.close_drawer();
        } else {
            match panel {
                Panel::Controls => self.panels.controls_hidden = true,
                Panel::Charts => self.panels.charts_hidden = true,
            }
            self.panels_changed(cx);
        }
        self.layout_changed(window, cx);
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
                column.child(self.render_side_panel(width, theme, cx))
            })
            .when(!self.panels.charts_hidden, |column| {
                column.child(self.render_charts(width, theme, cx))
            })
    }

    /// The open panel over the right of the board, below the toolbar, so a run can start
    /// or stop while it is open.
    pub(super) fn render_drawer(
        &self,
        viewport: Size<Pixels>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let panel = self
            .drawer
            .filter(|_| self.is_compact() && !self.focus_mode)?;
        let width = self.panels.sidebar_width.unwrap_or(DEFAULT_SIDEBAR).clamp(
            MIN_SIDEBAR,
            (f32::from(viewport.width) - BOTH_EDGES).max(MIN_SIDEBAR),
        );
        Some(
            div()
                .debug_selector(|| "drawer".to_owned())
                .absolute()
                .top(px(PADDING + TOOLBAR_HEIGHT + DRAWER_GAP))
                .bottom(px(PADDING))
                .right(px(PADDING))
                .w(px(width))
                .flex()
                .flex_col()
                .child(
                    div()
                        .occlude()
                        .flex()
                        .flex_col()
                        .min_h(px(0.0))
                        .when(panel == Panel::Charts, gpui::Styled::flex_1)
                        .rounded_lg()
                        .border_1()
                        .border_color(rgb(theme.button))
                        .shadow_lg()
                        .child(
                            canvas(|area, _, cx| Hints::cover(area, cx), |_, (), _, _| {})
                                .absolute()
                                .size_full(),
                        )
                        .child(match panel {
                            Panel::Controls => self.render_side_panel(width, theme, cx),
                            Panel::Charts => self.render_charts(width, theme, cx),
                        }),
                ),
        )
    }

    pub(super) fn panel_header(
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
            .items_stretch()
            .gap_1()
            .child(tabs)
            .child(
                beside_segmented(action)
                    // Leave the tabs their normal padding even with History (10).
                    .when(matches!(panel, Panel::Controls), |action| {
                        action.px(px(3.0))
                    })
                    .ml_auto(),
            )
            .child(
                beside_segmented(button_base(theme, id, hint, true))
                    .w(px(HEADER_HEIGHT))
                    .px_0()
                    .bg(rgb(theme.button))
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(theme.button_hover)))
                    .active(move |style| style.bg(rgb(theme.button_active)))
                    .child(icons::CLOSE.paint(theme.text))
                    .visual_hint(theme, hint)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.toggle_panel(panel, window, cx);
                    })),
            )
    }

    /// Widens or narrows the sidebar by one step. At either end the saved width stays,
    /// which a smaller window may be fitting.
    fn step_sidebar(&mut self, direction: Direction, window: &Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size();
        let width = self.sidebar_width(viewport);
        let step = match direction {
            Direction::Up => SIDEBAR_STEP,
            Direction::Down => -SIDEBAR_STEP,
        };
        let next = width.map(|width| fit_width(width + step, viewport));
        if next != width {
            self.panels.sidebar_width = next;
            self.persist(cx);
            cx.notify();
        }
    }

    fn reset_sidebar(&mut self, cx: &mut Context<Self>) {
        self.panels.sidebar_width = None;
        self.persist(cx);
        cx.notify();
    }

    /// The handle between the board and a sidebar `width` wide.
    pub(super) fn divider(
        &self,
        width: f32,
        viewport: Size<Pixels>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let id = "sidebar-resize";
        let step = |direction| {
            let app = cx.entity();
            move |_: Option<&_>, window: &mut Window, cx: &mut gpui::App| {
                app.update(cx, |this, cx| this.step_sidebar(direction, window, cx));
            }
        };
        control(div().id(id), theme, Role::Splitter, "Sidebar width", true)
            .key_context(DIVIDER_CONTEXT)
            .aria_orientation(Orientation::Vertical)
            .aria_numeric_value(width.into())
            .aria_numeric_value_step(SIDEBAR_STEP.into())
            .aria_min_numeric_value(MIN_SIDEBAR.into())
            .aria_max_numeric_value(max_width(viewport).into())
            .on_a11y_action(AccessibleAction::Increment, step(Direction::Up))
            .on_a11y_action(AccessibleAction::Decrement, step(Direction::Down))
            .on_action(cx.listener(|this, &StepSidebar(direction), window, cx| {
                this.step_sidebar(direction, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ResetSidebar, _, cx| this.reset_sidebar(cx)))
            .debug_selector(move || id.to_owned())
            .group(id)
            .w(px(SIDEBAR_GAP))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::ResizeLeftRight)
            .rounded_md()
            .hint(
                theme,
                "Drag or focus and press ← → to resize · Double-click or press Enter to reset",
            )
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
                        this.reset_sidebar(cx);
                    } else {
                        this.resizing = true;
                        cx.notify();
                    }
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
