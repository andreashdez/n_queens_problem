//! Buttons that drop down a list floating over the window: choices for the preset
//! picker, the solver, the GA's selection strategy, the speed limit, and the theme,
//! and the export menu's actions. A list takes ↑ ↓ to move its highlight, skipping rows
//! that cannot be picked now, Enter or Space to pick the highlighted row, and Esc to
//! close; a click elsewhere closes it too, since the window takes focus back from the
//! list. One list is open at a time.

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
    toolbar::ExportItem,
};
use crate::gui::{
    presets::Preset,
    theme::{BoardTheme, Theme, ThemeChoice},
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
    BoardTheme,
    Export,
}

impl Dropdown {
    const fn len(self, app: &NQueensApp) -> usize {
        match self {
            Self::Presets => Preset::ALL.len() + app.custom_presets.len(),
            Self::Solver => Solver::ALL.len(),
            Self::Strategy => SelectionStrategy::ALL.len(),
            Self::Speed => Speed::ALL.len(),
            Self::Theme => ThemeChoice::ALL.len(),
            Self::BoardTheme => BoardTheme::ALL.len(),
            Self::Export => ExportItem::ALL.len(),
        }
    }

    /// The row of the choice in effect, if one is.
    fn current(self, app: &NQueensApp) -> Option<usize> {
        match self {
            Self::Presets => app.matching_preset_row(),
            Self::Solver => Solver::ALL
                .iter()
                .position(|solver| *solver == app.config.solver),
            Self::Strategy => SelectionStrategy::ALL
                .iter()
                .position(|strategy| *strategy == app.config.ga.selection_strategy),
            Self::Speed => Speed::ALL
                .iter()
                .position(|speed| *speed == app.playback_speed()),
            Self::Theme => ThemeChoice::ALL
                .iter()
                .position(|choice| *choice == app.theme_choice),
            Self::BoardTheme => BoardTheme::ALL
                .iter()
                .position(|choice| *choice == app.board_theme),
            Self::Export => None,
        }
    }

    /// Whether the list offers choices, one of them in effect and checked, rather than
    /// actions, which leave out the check mark column.
    const fn has_checks(self) -> bool {
        !matches!(self, Self::Export)
    }

    /// Whether `row` can be picked now: Export CSV only while there is a run to export.
    fn row_enabled(self, app: &NQueensApp, row: usize) -> bool {
        match self {
            Self::Export => ExportItem::ALL[row] != ExportItem::Csv || app.can_export(),
            _ => true,
        }
    }

    /// Whether the list can open now: the run settings only while no run holds them.
    const fn enabled(self, app: &NQueensApp) -> bool {
        match self {
            Self::Presets | Self::Solver | Self::Strategy => app.is_idle(),
            Self::Speed | Self::Theme | Self::BoardTheme | Self::Export => true,
        }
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
    /// Opens `which` with the choice in effect highlighted, or else the first row that
    /// can be picked, or closes it if open.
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
        let highlight = which
            .current(self)
            .or_else(|| (0..which.len(self)).find(|row| which.row_enabled(self, *row)))
            .unwrap_or(0);
        if which == Dropdown::Presets {
            self.custom_presets.scroll.scroll_to_item(highlight);
        }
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

    /// Moves the highlight by `step` rows, skipping the ones that cannot be picked and
    /// staying put when no such row lies that way.
    fn move_highlight(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(open) = self.dropdown else {
            return;
        };
        let mut row = open.highlight;
        while let Some(next) = row
            .checked_add_signed(step)
            .filter(|next| *next < open.which.len(self))
        {
            row = next;
            if open.which.row_enabled(self, row) {
                if open.which == Dropdown::Presets {
                    self.custom_presets.scroll.scroll_to_item(row);
                }
                self.dropdown = Some(OpenDropdown {
                    highlight: row,
                    ..open
                });
                cx.notify();
                return;
            }
        }
    }

    fn pick(&mut self, which: Dropdown, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !which.row_enabled(self, row) {
            return;
        }
        self.close_dropdown(window, cx);
        match which {
            Dropdown::Presets => self.choose_preset_row(row, cx),
            Dropdown::Speed => self.select_speed(Speed::ALL[row], cx),
            Dropdown::Theme => self.select_theme(ThemeChoice::ALL[row], cx),
            Dropdown::BoardTheme => self.select_board_theme(BoardTheme::ALL[row], cx),
            Dropdown::Solver => self.select_solver(Solver::ALL[row], cx),
            Dropdown::Strategy => self.select_strategy(SelectionStrategy::ALL[row], cx),
            Dropdown::Export => match ExportItem::ALL[row] {
                ExportItem::Csv => self.export_csv(window, cx),
                ExportItem::CliCommand => self.copy_cli_command(cx),
            },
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
                // hangs.
                toggle.child(
                    div().absolute().bottom_0().right_0().child(
                        deferred(
                            anchored()
                                .anchor(Anchor::TopRight)
                                .offset(point(px(0.0), px(4.0)))
                                .snap_to_window_with_margin(px(8.0))
                                .child(list),
                        )
                        .priority(1),
                    ),
                )
            })
    }

    /// The open list: a check mark beside the choice in effect, the highlighted row in
    /// the accent color, rows that cannot be picked now dimmed, and each row's shortcut
    /// on the right.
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
            let enabled = which.row_enabled(self, index);
            let row_div = div()
                .id(("dropdown-row", index))
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap_4()
                .px_2()
                .py_1()
                .rounded_sm()
                .when(highlighted, |row| {
                    row.bg(rgb(theme.accent)).text_color(rgb(theme.on_accent))
                })
                .when(!enabled, |row| row.text_color(rgb(theme.disabled_text)))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .when(which.has_checks(), |label| {
                            label.child(div().w(px(CHECK_WIDTH)).child(if current == Some(index) {
                                "✓"
                            } else {
                                ""
                            }))
                        })
                        .when(which == Dropdown::BoardTheme, |label| {
                            label
                                .items_center()
                                .child(super::toolbar::board_swatch(BoardTheme::ALL[index]).mr_2())
                        })
                        .map(|label| {
                            if which == Dropdown::Presets && !self.custom_presets.is_empty() {
                                label
                                    .min_w(px(0.0))
                                    .child(div().truncate().child(row.label))
                            } else {
                                label.child(row.label)
                            }
                        }),
                )
                .when(
                    which == Dropdown::Presets && index >= Preset::ALL.len(),
                    |row| row.child(Self::preset_actions(index - Preset::ALL.len(), theme, cx)),
                )
                .children(row.shortcut.map(|key| {
                    div()
                        .when(!highlighted && enabled, |key| {
                            key.text_color(rgb(theme.muted_text))
                        })
                        .child(key)
                }));
            if !enabled {
                return row_div;
            }
            row_div
                .cursor_pointer()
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

        self.dropdown_surface(which, theme, cx).children(rows)
    }

    fn dropdown_surface(
        &self,
        which: Dropdown,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id("dropdown-list")
            .when(
                which == Dropdown::Presets && !self.custom_presets.is_empty(),
                |list| {
                    list.w(px(620.0))
                        .max_h(px(420.0))
                        .track_scroll(&self.custom_presets.scroll)
                        .overflow_y_scroll()
                },
            )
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
    }
}
