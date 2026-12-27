//! Buttons that drop down a list floating over the window: pickers, row actions,
//! and toolbar menus.
//! A list takes ↑ ↓ (also ← → within the appearance gallery) to move its highlight, skipping rows
//! that cannot be picked now, Enter or Space to pick the highlighted row, and Esc to
//! close; a click elsewhere closes it too, since the window takes focus back from the
//! list. One list is open at a time.

mod appearance;

use gpui::{
    Anchor, ClickEvent, Context, Div, MouseButton, Role, SharedString, Stateful, Window, anchored,
    deferred, div, point, prelude::*, px, rgb,
};
use n_queens_problem::ga::SelectionStrategy;

use super::{
    NQueensApp,
    batch_panel::table::BatchAction,
    driver::Speed,
    history_panel::HistoryAction,
    keys::{
        DROPDOWN_CONTEXT,
        actions::{
            CloseDropdown, HighlightLeft, HighlightNext, HighlightPrevious, HighlightRight,
            PickHighlighted,
        },
    },
    toolbar::{Menu, Tool, icons},
};
use crate::gui::{hints::Hinted, presets::Preset, theme::Theme};

/// The width of the check mark column, with a gap after the mark, so the labels line up.
const CHECK_WIDTH: f32 = 20.0;

#[derive(Clone, Copy)]
enum Arrow {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Dropdown {
    Presets,
    ManagePreset(usize),
    History(u32),
    Batch(u64),
    Strategy,
    Speed,
    Tools(Menu),
}

impl Dropdown {
    const fn len(self, app: &NQueensApp) -> usize {
        match self {
            Self::Presets => Preset::ALL.len() + app.custom_presets.len(),
            Self::ManagePreset(_) => 2,
            Self::History(_) => HistoryAction::ALL.len(),
            Self::Batch(_) => BatchAction::ALL.len(),
            Self::Strategy => SelectionStrategy::ALL.len(),
            Self::Speed => Speed::ALL.len(),
            Self::Tools(menu) => menu.items().len(),
        }
    }

    /// The row of the choice in effect, if one is.
    fn current(self, app: &NQueensApp) -> Option<usize> {
        match self {
            Self::Presets => app.matching_preset_row(),
            Self::Strategy => SelectionStrategy::ALL
                .iter()
                .position(|strategy| *strategy == app.config.ga.selection_strategy),
            Self::Speed => Speed::ALL
                .iter()
                .position(|speed| *speed == app.playback_speed()),
            Self::Tools(Menu::Appearance) => Menu::Appearance
                .items()
                .iter()
                .position(|tool| tool.checked(app)),
            Self::Tools(_) | Self::ManagePreset(_) | Self::History(_) | Self::Batch(_) => None,
        }
    }

    const fn tool(self, row: usize) -> Option<Tool> {
        match self {
            Self::Tools(menu) => Some(menu.items()[row]),
            _ => None,
        }
    }

    /// Whether a line separates `row` from the one above it.
    const fn starts_group(self, row: usize) -> bool {
        match self {
            Self::Tools(menu) => {
                row > 0 && matches!(menu.items()[row], Tool::Controls | Tool::UserGuide)
            }
            Self::History(_) => matches!(
                HistoryAction::ALL[row],
                HistoryAction::Seed | HistoryAction::Delete
            ),
            Self::Batch(_) => matches!(BatchAction::ALL[row], BatchAction::Seed),
            _ => false,
        }
    }

    /// Recheck at selection time: a run can finish while a menu is open.
    fn row_enabled(self, app: &NQueensApp, row: usize) -> bool {
        match self {
            Self::History(id) => app
                .runs
                .get(id)
                .is_some_and(|entry| HistoryAction::ALL[row].enabled(app, entry)),
            Self::Batch(_) => BatchAction::ALL[row].enabled(app),
            _ => self.tool(row).is_none_or(|tool| tool.enabled(app)),
        }
    }

    /// Whether the list can open now: the run settings only while no run holds them.
    const fn enabled(self, app: &NQueensApp) -> bool {
        match self {
            Self::Presets | Self::ManagePreset(_) | Self::Strategy => app.is_idle(),
            Self::Speed | Self::Tools(_) | Self::History(_) | Self::Batch(_) => true,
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

/// `row` under a line centered between it and the row above. The line is outside the row,
/// so the highlight cannot reach it.
fn separated(row: Stateful<Div>, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .child(div().h(px(1.0)).my_1().bg(rgb(theme.button)))
        .child(row)
}

/// `row` under the title of the group it starts.
fn titled(title: SharedString, row: Stateful<Div>, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .child(
            div()
                .text_xs()
                .px_2()
                .py_1()
                .truncate()
                .text_color(rgb(theme.muted_text))
                .child(title),
        )
        .child(row)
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
        // Managing a preset replaces the list it was opened from.
        if self.dropdown.is_none() {
            self.remember_focus(window, cx);
        }
        self.dropdown = Some(OpenDropdown { which, highlight });
        self.dropdown_focus.focus(window, cx);
        cx.notify();
    }

    /// Closes the open list, handing the keys back to the toggle Tab reached, or else to
    /// the window's shortcuts.
    fn close_dropdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dropdown = None;
        self.restore_focus(window, cx);
        cx.notify();
    }

    /// Closes the list when it loses focus, as to a click elsewhere in the window.
    pub(super) fn dropdown_blurred(&mut self, cx: &mut Context<Self>) {
        if self.dropdown.take().is_some() {
            self.return_focus = None;
            cx.notify();
        }
    }

    /// Skip disabled items and stop at the edge of the list or gallery.
    fn move_highlight(&mut self, arrow: Arrow, cx: &mut Context<Self>) {
        let Some(open) = self.dropdown else {
            return;
        };
        let mut row = open.highlight;
        while let Some(next) =
            appearance::neighbor(open.which, row, arrow).filter(|next| *next < open.which.len(self))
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
            Dropdown::Tools(menu) => menu.items()[row].pick(self, window, cx),
            Dropdown::ManagePreset(index) => self.manage_preset(index, row, window, cx),
            Dropdown::History(id) => HistoryAction::ALL[row].pick(id, self, window, cx),
            Dropdown::Batch(seed) => BatchAction::ALL[row].pick(seed, self, cx),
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
            .aria_expanded(open.is_some())
            .when(open.is_none(), |toggle| toggle.hint(theme, tooltip))
            .when(enabled, |toggle| {
                // On press, not click: the window would otherwise take focus from an open
                // list first, closing it, and the click would open it again.
                toggle
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.toggle_dropdown(which, window, cx);
                        }),
                    )
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if event.is_keyboard() {
                            this.toggle_dropdown(which, window, cx);
                        }
                    }))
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

    /// The title above `row`, if it starts a titled group.
    fn group_title(&self, which: Dropdown, row: usize) -> Option<SharedString> {
        match which {
            Dropdown::Presets if row == 0 => Some("Built-in".into()),
            Dropdown::Presets if row == Preset::ALL.len() => Some("My presets".into()),
            Dropdown::ManagePreset(item) if row == 0 => Some(self.preset_name(item)),
            Dropdown::History(id) if row == 0 => Some(format!("Run #{id}").into()),
            Dropdown::Batch(seed) if row == 0 => Some(format!("Seed {seed}").into()),
            _ => None,
        }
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
        let gallery = appearance::start(which);
        let rows = rows.into_iter().enumerate().map(|(index, row)| {
            let highlighted = index == highlight;
            let enabled = which.row_enabled(self, index);
            let tool = which.tool(index);
            let checked = tool.map_or_else(|| current == Some(index), |item| item.checked(self));
            let item = Self::dropdown_item(which, index, enabled, cx)
                .role(Role::MenuItem)
                .aria_label(row.label.clone())
                .aria_selected(checked)
                .when(
                    highlighted,
                    StatefulInteractiveElement::aria_active_descendant,
                );
            if let Some(tool) = tool
                && gallery.is_some_and(|first| index >= first)
            {
                return appearance::control(item, self, tool, row.label, highlighted, theme)
                    .into_any_element();
            }
            let ink = if !enabled {
                theme.disabled_text
            } else if highlighted {
                theme.on_accent
            } else {
                theme.text
            };
            let row_div = item
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap_4()
                .px_2()
                .py_1()
                .rounded_sm()
                .when(highlighted, |row| row.bg(rgb(theme.accent)))
                .text_color(rgb(ink))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .when(
                            !matches!(
                                which,
                                Dropdown::Tools(Menu::Export)
                                    | Dropdown::ManagePreset(_)
                                    | Dropdown::History(_)
                                    | Dropdown::Batch(_)
                            ),
                            |label| {
                                label.child(
                                    div()
                                        .w(px(CHECK_WIDTH))
                                        .flex_shrink_0()
                                        .when(checked, |mark| mark.child(icons::CHECK.paint(ink))),
                                )
                            },
                        )
                        .map(|label| {
                            if which == Dropdown::Presets {
                                label.min_w(px(0.0)).child(self.preset_details(
                                    index,
                                    row.label,
                                    highlighted,
                                    theme,
                                    cx,
                                ))
                            } else {
                                label.child(row.label)
                            }
                        }),
                )
                .children(row.shortcut.map(|key| {
                    div()
                        .when(!highlighted && enabled, |key| {
                            key.text_color(rgb(theme.muted_text))
                        })
                        .child(key)
                }));
            // Wrap a group title with its first item so scroll_to_item still uses row indices.
            if let Some(title) = self.group_title(which, index) {
                titled(title, row_div, theme).into_any_element()
            } else if which.starts_group(index) {
                separated(row_div, theme).into_any_element()
            } else {
                row_div.into_any_element()
            }
        });

        let list = self.dropdown_surface(which, theme, cx);
        if let Some(start) = gallery {
            appearance::layout(list, start, rows, theme)
        } else {
            list.children(rows)
        }
    }

    fn dropdown_item(
        which: Dropdown,
        index: usize,
        enabled: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(("dropdown-row", index))
            .debug_selector(move || match which {
                Dropdown::ManagePreset(item) => format!(
                    "{} preset {item}",
                    if index == 0 { "Rename" } else { "Delete" }
                ),
                _ => format!("dropdown-row-{index}"),
            })
            .when(enabled, |row| {
                row.cursor_pointer()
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
            })
    }

    fn dropdown_surface(
        &self,
        which: Dropdown,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id("dropdown-list")
            .role(Role::Menu)
            .aria_label("Choices")
            .when(which == Dropdown::Presets, |list| {
                list.w(px(410.0))
                    .max_h(px(420.0))
                    .track_scroll(&self.custom_presets.scroll)
                    .overflow_y_scroll()
            })
            .when(
                matches!(which, Dropdown::ManagePreset(_) | Dropdown::Batch(_)),
                |list| list.w(px(240.0)),
            )
            .when(matches!(which, Dropdown::History(_)), |list| {
                list.w(px(190.0))
            })
            .track_focus(&self.dropdown_focus)
            .key_context(DROPDOWN_CONTEXT)
            .on_action(cx.listener(|this, _: &HighlightPrevious, _, cx| {
                this.move_highlight(Arrow::Up, cx);
            }))
            .on_action(cx.listener(|this, _: &HighlightNext, _, cx| {
                this.move_highlight(Arrow::Down, cx);
            }))
            .on_action(cx.listener(|this, _: &PickHighlighted, window, cx| {
                if let Some(open) = this.dropdown {
                    this.pick(open.which, open.highlight, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &HighlightLeft, _, cx| {
                this.move_highlight(Arrow::Left, cx);
            }))
            .on_action(cx.listener(|this, _: &HighlightRight, window, cx| {
                if let Some(OpenDropdown {
                    which: Dropdown::Presets,
                    highlight,
                }) = this.dropdown
                    && let Some(index) = highlight.checked_sub(Preset::ALL.len())
                {
                    this.toggle_dropdown(Dropdown::ManagePreset(index), window, cx);
                } else {
                    this.move_highlight(Arrow::Right, cx);
                }
            }))
            .on_action(cx.listener(move |this, _: &CloseDropdown, window, cx| {
                if let Dropdown::ManagePreset(index) = which {
                    let highlight = Preset::ALL.len() + index;
                    this.custom_presets.scroll.scroll_to_item(highlight);
                    this.dropdown = Some(OpenDropdown {
                        which: Dropdown::Presets,
                        highlight,
                    });
                    cx.notify();
                } else {
                    this.close_dropdown(window, cx);
                }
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
