//! The side panel: presets, the solver, board size, seed, and solver settings; the
//! run history; or batch runs.

use gpui::{Context, Div, Stateful, div, prelude::*, px, rgb};
use n_queens_problem::Solver;

use super::{
    LOCKED_TIP, NQueensApp, Panel, SideTab, outcome,
    toolbar::{button_base, icons},
};
use crate::gui::{
    history::{self, Entry, Slot},
    theme::Theme,
    widgets::{
        accent_button, board_size, button, compact, compact_button, format_elapsed, group_digits,
        join_parts, label, scroll_indicator, tip,
    },
};

impl NQueensApp {
    pub(super) fn render_side_panel(
        &self,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        // The panel takes the height its tab needs, leaving the rest to the charts;
        // past what the window allows, the tab's contents scroll under the tabs.
        let body = div()
            .id("side-panel")
            .track_scroll(&self.side_scroll)
            .overflow_y_scroll()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap_1()
            .map(|panel| match self.side_tab {
                SideTab::Settings => self.render_settings(panel, width, theme, cx),
                SideTab::History => self.render_history(panel, theme, cx),
                SideTab::Batch => self.render_batch(panel, theme, cx),
            });

        div()
            .debug_selector(|| "controls-panel".to_owned())
            .flex_shrink_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap_1()
            .p_4()
            .rounded_lg()
            .bg(rgb(theme.panel))
            .child(self.panel_header(
                Panel::Controls,
                self.render_side_tabs(width, theme, cx),
                self.render_side_action(width, theme, cx),
                theme,
                cx,
            ))
            .child(
                div()
                    .relative()
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .child(body)
                    .child(scroll_indicator(self.side_scroll.clone(), theme)),
            )
    }

    /// The button beside the tabs: Defaults for the settings, Clear otherwise.
    fn render_side_action(
        &self,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        // Leave room for the history count and the running batch indicator.
        let show_label = width
            >= if self.batch.is_running() {
                420.0
            } else {
                400.0
            };
        match self.side_tab {
            SideTab::Settings if !self.is_idle() => button_base("settings-locked")
                .text_color(rgb(theme.muted_text))
                .child(icons::LOCK.paint(theme.muted_text))
                .when(show_label, |action| action.child("Locked"))
                .tooltip(tip(theme, LOCKED_TIP)),
            SideTab::Settings => {
                let enabled = !self.has_default_settings();
                let color = if enabled {
                    theme.text
                } else {
                    theme.disabled_text
                };
                button_base("defaults")
                    .text_color(rgb(color))
                    .child(icons::RESET.paint(color))
                    .when(show_label, |action| action.child("Defaults"))
                    .tooltip(tip(
                        theme,
                        if enabled {
                            "Restore the library defaults, keeping the solver, size, and seed"
                        } else {
                            "The settings are the library defaults"
                        },
                    ))
                    .when(enabled, |button| {
                        button
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(theme.button_hover)))
                            .active(move |style| style.bg(rgb(theme.button_active)))
                            .on_click(
                                cx.listener(|this, _, _, cx| this.restore_default_settings(cx)),
                            )
                    })
            }
            SideTab::History => {
                let can_clear = !self.runs.is_empty();
                button(theme, "clear-history", "Clear", can_clear)
                    .tooltip(tip(
                        theme,
                        if can_clear {
                            "Forget the saved runs"
                        } else {
                            "No runs yet"
                        },
                    ))
                    .when(can_clear, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| this.clear_history(cx)))
                    })
            }
            SideTab::Batch => {
                let can_clear = self.batch.can_clear();
                button(theme, "clear-batch", "Clear", can_clear)
                    .tooltip(tip(
                        theme,
                        if can_clear {
                            "Clear the batch's results"
                        } else if self.batch.is_running() {
                            "Wait for the batch to finish, or cancel it"
                        } else {
                            "No batch yet"
                        },
                    ))
                    .when(can_clear, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| this.clear_batch(cx)))
                    })
            }
        }
    }

    fn render_history<E: ParentElement>(
        &self,
        panel: E,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> E {
        if self.runs.is_empty() {
            return panel.child(
                div()
                    .text_sm()
                    .text_color(rgb(theme.muted_text))
                    .child(format!(
                        "Finished and stopped runs appear here, the last {}. Click one to show it again, or pick two as A and B to compare them.",
                        history::CAPACITY
                    )),
            );
        }
        let rows: Vec<_> = self
            .runs
            .entries()
            .map(|entry| self.render_history_row(entry, theme, cx))
            .collect();
        panel
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.muted_text))
                    .child("Click a run to show it · A and B compare two runs"),
            )
            .children(rows)
    }

    fn render_history_row(
        &self,
        entry: &Entry,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let id = entry.id;
        let idle = self.is_idle();
        let config = &entry.config;
        let progress = &entry.progress;
        let (status, status_color) = progress.stop_reason.map_or_else(
            || ("Unfinished", rgb(theme.muted_text)),
            |reason| outcome(reason, theme),
        );
        let iteration_name = match config.solver {
            Solver::Ga => "epoch",
            Solver::MinConflicts => "pass",
        };
        let slot_buttons = Slot::BOTH.map(|slot| {
            compact(accent_button(
                theme,
                (slot.label(), id as usize),
                slot.label(),
                self.runs.picked(slot) == Some(id),
            ))
            .tooltip(tip(theme, format!("Compare as run {}", slot.label())))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.pick_run(slot, id, cx);
            }))
        });
        let shown = self.shown_entry == Some(id);

        div()
            .id(("run", id as usize))
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(if shown { theme.accent } else { theme.button }))
            .when(idle, |row| {
                row.cursor_pointer()
                    .hover(|style| style.bg(rgb(theme.button)))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_entry(id, cx)))
            })
            .child(
                div().text_sm().child(join_parts([
                    format!("#{}", group_digits(id)),
                    match config.solver {
                        Solver::Ga => "GA",
                        Solver::MinConflicts => "MC",
                    }
                    .to_owned(),
                    board_size(config.size),
                    format!("seed {}", group_digits(config.seed)),
                ])),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .text_xs()
                    .child(div().text_color(status_color).child(status))
                    .child(div().text_color(rgb(theme.muted_text)).child(format!(
                        "· {iteration_name} {} · {} conflicts · {}",
                        group_digits(progress.iteration),
                        group_digits(progress.board.get_conflicts_sum()),
                        format_elapsed(progress.elapsed)
                    ))),
            )
            // On a line of their own: beside the title, they don't fit the panel's width.
            .child(
                div().flex().gap_1().children(slot_buttons).child(
                    compact_button(theme, ("rerun", id as usize), "Rerun", idle)
                        .tooltip(tip(
                            theme,
                            if idle {
                                "Run these settings again"
                            } else {
                                "Stop or reset the run first"
                            },
                        ))
                        .when(idle, |button| {
                            button.on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.rerun(id, cx);
                            }))
                        }),
                ),
            )
    }
}

pub(super) fn setting_row(theme: &Theme, name: &'static str) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(label(theme, name))
}
