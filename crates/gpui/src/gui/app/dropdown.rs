//! Buttons that drop down a list of choices, floating over the window: the preset
//! picker, the solver, the GA's selection strategy, the speed limit, and the theme. A
//! list takes ↑ ↓ to move its highlight, Enter or Space to pick the highlighted row,
//! and Esc to close; a click elsewhere closes it too, since the window takes focus back
//! from the list. One list is open at a time.

use gpui::{
    Anchor, Context, Div, MouseButton, SharedString, Stateful, Window, anchored, deferred, div,
    point, prelude::*, px, rgb,
};
use n_queens_problem::{Solver, ga::SelectionStrategy};

use super::{
    NQueensApp,
    driver::Speed,
    keys::{
        DROPDOWN_CONTEXT,
        actions::{CloseDropdown, HighlightNext, HighlightPrevious, PickHighlighted},
    },
};
use crate::gui::{
    presets::Preset,
    theme::{Theme, ThemeChoice},
    widgets::tip,
};

/// The width of the check mark column, so the labels line up.
const CHECK_WIDTH: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Dropdown {
    Presets,
    Solver,
    Strategy,
    Speed,
    Theme,
}

impl Dropdown {
    const fn len(self) -> usize {
        match self {
            Self::Presets => Preset::ALL.len(),
            Self::Solver => Solver::ALL.len(),
            Self::Strategy => SelectionStrategy::ALL.len(),
            Self::Speed => Speed::ALL.len(),
            Self::Theme => ThemeChoice::ALL.len(),
        }
    }

    /// The row of the choice in effect, if one is.
    fn current(self, app: &NQueensApp) -> Option<usize> {
        match self {
            Self::Presets => Preset::matching(&app.config)
                .and_then(|matching| Preset::ALL.iter().position(|preset| *preset == matching)),
            Self::Solver => Solver::ALL
                .iter()
                .position(|solver| *solver == app.config.solver),
            Self::Strategy => SelectionStrategy::ALL
                .iter()
                .position(|strategy| *strategy == app.config.ga.selection_strategy),
            Self::Speed => Speed::ALL.iter().position(|speed| *speed == app.speed),
            Self::Theme => ThemeChoice::ALL
                .iter()
                .position(|choice| *choice == app.theme_choice),
        }
    }

    /// Whether the list can open now: the run settings only while no run holds them.
    fn enabled(self, app: &NQueensApp) -> bool {
        match self {
            Self::Presets | Self::Solver | Self::Strategy => app.is_idle(),
            Self::Speed | Self::Theme => true,
        }
    }

    /// Whether the list opens above its button instead of below, as for a button at
    /// the bottom of the window.
    const fn opens_up(self) -> bool {
        matches!(self, Self::Theme)
    }
}

/// The open dropdown and its highlighted row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct OpenDropdown {
    pub(super) which: Dropdown,
    pub(super) highlight: usize,
}

/// A row of a dropdown list.
pub(super) struct Row {
    pub(super) label: SharedString,
    /// The key that picks this choice without the list, shown on the right.
    pub(super) shortcut: Option<&'static str>,
}

impl NQueensApp {
    /// Opens `which` with the choice in effect highlighted, or closes it if open.
    pub(super) fn toggle_dropdown(
        &mut self,
        which: Dropdown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dropdown.is_some_and(|open| open.which == which) {
            self.close_dropdown(window, cx);
            return;
        }
        let highlight = which.current(self).unwrap_or(0);
        self.dropdown = Some(OpenDropdown { which, highlight });
        self.dropdown_focus.focus(window, cx);
        cx.notify();
    }

    /// Closes the open list, handing the keys back to the window's shortcuts.
    fn close_dropdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dropdown = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// Closes the list when it loses focus, as to a click elsewhere in the window.
    pub(super) fn dropdown_blurred(&mut self, cx: &mut Context<Self>) {
        if self.dropdown.take().is_some() {
            cx.notify();
        }
    }

    /// Moves the highlight by `step` rows, stopping at the first and last.
    fn move_highlight(&mut self, step: isize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.dropdown {
            open.highlight = open
                .highlight
                .saturating_add_signed(step)
                .min(open.which.len() - 1);
            cx.notify();
        }
    }

    fn pick(&mut self, which: Dropdown, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.close_dropdown(window, cx);
        match which {
            Dropdown::Presets => self.apply_preset(Preset::ALL[row], cx),
            Dropdown::Speed => self.select_speed(Speed::ALL[row], cx),
            Dropdown::Theme => self.select_theme(ThemeChoice::ALL[row], cx),
            Dropdown::Solver => self.select_solver(Solver::ALL[row], cx),
            Dropdown::Strategy => self.select_strategy(SelectionStrategy::ALL[row], cx),
        }
    }

    /// Whether `which` is open, for its button's ▾ or ▴.
    pub(super) fn is_open(&self, which: Dropdown) -> bool {
        self.dropdown.is_some_and(|open| open.which == which) && which.enabled(self)
    }

    /// `toggle` opening `which` on a press, with the list hanging from its bottom right
    /// corner while open. The tooltip shows only while the list is closed, since the
    /// list would sit under it. While `which` cannot open, the toggle ignores presses.
    pub(super) fn dropdown(
        &self,
        which: Dropdown,
        toggle: Stateful<Div>,
        tooltip: impl Into<SharedString>,
        rows: impl IntoIterator<Item = Row>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let enabled = which.enabled(self);
        let open = self.dropdown.filter(|open| open.which == which && enabled);
        toggle
            .relative()
            .when(open.is_none(), |toggle| toggle.tooltip(tip(theme, tooltip)))
            .when(enabled, |toggle| {
                // On press, not click: the window would otherwise take focus from an open
                // list first, closing it, and the click would open it again.
                toggle.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.toggle_dropdown(which, window, cx);
                    }),
                )
            })
            .when_some(open, |toggle, open| {
                let list = self.render_list(which, open.highlight, rows, theme, cx);
                // A zero-size point at the toggle's bottom right corner, where the list
                // hangs, or at its top right corner, where it stands.
                let (corner, anchor, offset) = if which.opens_up() {
                    (div().top_0(), Anchor::BottomRight, px(-4.0))
                } else {
                    (div().bottom_0(), Anchor::TopRight, px(4.0))
                };
                toggle.child(
                    corner.absolute().right_0().child(
                        deferred(
                            anchored()
                                .anchor(anchor)
                                .offset(point(px(0.0), offset))
                                .snap_to_window_with_margin(px(8.0))
                                .child(list),
                        )
                        .priority(1),
                    ),
                )
            })
    }

    /// The open list: a check mark beside the choice in effect, the highlighted row in
    /// the accent color, and each row's shortcut on the right.
    fn render_list(
        &self,
        which: Dropdown,
        highlight: usize,
        rows: impl IntoIterator<Item = Row>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let current = which.current(self);
        let rows = rows.into_iter().enumerate().map(|(index, row)| {
            let highlighted = index == highlight;
            div()
                .id(("dropdown-row", index))
                .flex()
                .items_center()
                .gap_4()
                .px_2()
                .py_1()
                .rounded_sm()
                .cursor_pointer()
                .when(highlighted, |row| {
                    row.bg(rgb(theme.accent)).text_color(rgb(theme.on_accent))
                })
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .child(div().w(px(CHECK_WIDTH)).child(if current == Some(index) {
                            "✓"
                        } else {
                            ""
                        }))
                        .child(row.label),
                )
                .children(row.shortcut.map(|key| {
                    div()
                        .when(!highlighted, |key| key.text_color(rgb(theme.muted_text)))
                        .child(key)
                }))
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if let Some(open) = &mut this.dropdown
                        && open.highlight != index
                    {
                        open.highlight = index;
                        cx.notify();
                    }
                }))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.pick(which, index, window, cx)),
                )
        });

        div()
            .id("dropdown-list")
            .track_focus(&self.dropdown_focus)
            .key_context(DROPDOWN_CONTEXT)
            .on_action(cx.listener(|this, _: &HighlightPrevious, _, cx| {
                this.move_highlight(-1, cx);
            }))
            .on_action(cx.listener(|this, _: &HighlightNext, _, cx| {
                this.move_highlight(1, cx);
            }))
            .on_action(cx.listener(|this, _: &PickHighlighted, window, cx| {
                if let Some(open) = this.dropdown {
                    this.pick(open.which, open.highlight, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CloseDropdown, window, cx| {
                this.close_dropdown(window, cx);
            }))
            // Presses on the list stay with it, instead of reaching the window behind.
            .occlude()
            .flex()
            .flex_col()
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(theme.button))
            .bg(rgb(theme.panel))
            .shadow_lg()
            .text_sm()
            .text_color(rgb(theme.text))
            .children(rows)
    }
}
