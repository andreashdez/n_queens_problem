//! The side panel: solver settings and presets, or the session's run history.

use gpui::{Context, div, prelude::*, px, rgb};
use n_queens_problem::{Solver, ga::SelectionStrategy};

use super::{LOCKED_TIP, NQueensApp, SideTab, field::Field, outcome, solver_label};
use crate::gui::{
    history::{self, Entry, Slot},
    presets::Preset,
    settings::{Direction, Setting},
    theme::Theme,
    widgets::{
        accent_button, format_elapsed, group_digits, label, option_button, step_button, tip,
    },
};

impl NQueensApp {
    fn show_side_tab(&mut self, tab: SideTab, cx: &mut Context<Self>) {
        self.side_tab = tab;
        cx.notify();
    }

    pub(super) fn render_side_panel(
        &self,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let tab = |id: &'static str, text: String, side_tab: SideTab| {
            accent_button(theme, id, text, self.side_tab == side_tab)
                .px_2()
                .py_0()
                .on_click(cx.listener(move |this, _, _, cx| this.show_side_tab(side_tab, cx)))
        };
        let history_label = if self.runs.is_empty() {
            "History".to_owned()
        } else {
            format!("History ({})", self.runs.len())
        };
        let action = match self.side_tab {
            SideTab::Settings => {
                let at_defaults = self.has_default_settings();
                let can_restore = self.is_idle() && !at_defaults;
                let defaults_tip = if !self.is_idle() {
                    LOCKED_TIP
                } else if at_defaults {
                    "The settings are the library defaults"
                } else {
                    "Restore the library defaults, keeping the solver, size, and seed"
                };
                step_button(theme, "defaults", "Defaults", can_restore)
                    .tooltip(tip(theme, defaults_tip))
                    .when(can_restore, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| {
                            this.restore_default_settings(cx);
                        }))
                    })
            }
            SideTab::History => {
                let can_clear = !self.runs.is_empty();
                step_button(theme, "clear-history", "Clear", can_clear)
                    .tooltip(tip(
                        theme,
                        if can_clear {
                            "Forget this session's runs"
                        } else {
                            "No runs yet"
                        },
                    ))
                    .when(can_clear, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| this.clear_history(cx)))
                    })
            }
        };

        div()
            .id("side-panel")
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .p_4()
            .rounded_lg()
            .bg(rgb(theme.panel))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .child(tab(
                                "tab-settings",
                                "Settings".to_owned(),
                                SideTab::Settings,
                            ))
                            .child(tab("tab-history", history_label, SideTab::History)),
                    )
                    .child(action),
            )
            .map(|panel| match self.side_tab {
                SideTab::Settings => self.render_settings(panel, theme, cx),
                SideTab::History => self.render_history(panel, theme, cx),
            })
    }

    fn render_settings<E: ParentElement>(
        &self,
        panel: E,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> E {
        let config = &self.config;
        let idle = self.is_idle();
        let matching = Preset::matching(config);
        let presets = Preset::ALL.map(|preset| {
            option_button(
                theme,
                preset.label(),
                preset.label(),
                matching == Some(preset),
                idle,
            )
            .px_2()
            .py_0()
            .text_xs()
            .tooltip(tip(
                theme,
                if idle {
                    "Set the solver, size, and every setting; keeps the seed"
                } else {
                    LOCKED_TIP
                },
            ))
            .when(idle, |button| {
                button.on_click(cx.listener(move |this, _, _, cx| this.apply_preset(preset, cx)))
            })
        });
        let rows = Setting::visible(config).map(|setting| self.render_setting(setting, theme, cx));

        let strategy_row = (config.solver == Solver::Ga).then(|| {
            let strategies = [
                (
                    SelectionStrategy::Roulette,
                    "Roulette",
                    "Pick each parent with a chance in proportion to its fitness",
                ),
                (
                    SelectionStrategy::Tournament,
                    "Tournament",
                    "Pick each parent as the board with the fewest conflicts among a random few; Tournament size sets how many",
                ),
            ];
            setting_row(theme, "Selection").child(div().flex().gap_1().children(strategies.map(
                |(strategy, name, tip_text)| {
                    option_button(
                        theme,
                        name,
                        name,
                        strategy == config.ga.selection_strategy,
                        idle,
                    )
                    .px_2()
                    .py_0()
                    .tooltip(tip(theme, if idle { tip_text } else { LOCKED_TIP }))
                    .when(idle, |button| {
                        button.on_click(
                            cx.listener(move |this, _, _, cx| this.select_strategy(strategy, cx)),
                        )
                    })
                },
            )))
        });
        let note = if idle {
            "Click a value to type it. Changing a setting clears the board. Values in blue differ from the defaults."
        } else {
            "Stop or reset the run to change settings."
        };

        panel
            .child(div().pt_1().flex().flex_wrap().gap_1().children(presets))
            .child(div().pt_2().child(label(
                theme,
                if matching.is_some() {
                    solver_label(config.solver).to_owned()
                } else {
                    format!("{} · custom settings", solver_label(config.solver))
                },
            )))
            .children(strategy_row)
            .children(rows)
            .child(
                div()
                    .pt_2()
                    .text_xs()
                    .text_color(rgb(theme.muted_text))
                    .child(note),
            )
    }

    /// A numeric setting: its name, then `−`, the value to click and type, and `+`.
    fn render_setting(
        &self,
        setting: Setting,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let config = &self.config;
        let idle = self.is_idle();
        let id = setting as usize;
        let can_lower = idle && setting.can_step(config, Direction::Down);
        let can_raise = idle && setting.can_step(config, Direction::Up);
        let value_color = if setting.is_changed(config) {
            theme.changed_text
        } else {
            theme.text
        };
        setting_row(theme, setting.label()).child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    step_button(theme, ("setting-down", id), "−", can_lower).when(
                        can_lower,
                        |button| {
                            button.on_click(cx.listener(move |this, _, _, cx| {
                                this.step_setting(setting, Direction::Down, cx);
                            }))
                        },
                    ),
                )
                .child(
                    self.render_field(
                        Field::Setting(setting),
                        setting.value(config),
                        value_color,
                        theme,
                        cx,
                    )
                    .w(px(72.0))
                    .justify_center(),
                )
                .child(step_button(theme, ("setting-up", id), "+", can_raise).when(
                    can_raise,
                    |button| {
                        button.on_click(cx.listener(move |this, _, _, cx| {
                            this.step_setting(setting, Direction::Up, cx);
                        }))
                    },
                )),
        )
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
            accent_button(
                theme,
                (slot.label(), id as usize),
                slot.label(),
                self.runs.picked(slot) == Some(id),
            )
            .px_2()
            .py_0()
            .text_xs()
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
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_sm().child(format!(
                        "#{id} · {} · {}×{} · seed {}",
                        match config.solver {
                            Solver::Ga => "GA",
                            Solver::MinConflicts => "MC",
                        },
                        config.size,
                        config.size,
                        config.seed
                    )))
                    .child(
                        div().flex().gap_1().children(slot_buttons).child(
                            step_button(theme, ("rerun", id as usize), "Rerun", idle)
                                .text_xs()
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
                    ),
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
    }
}

fn setting_row(theme: &Theme, name: &'static str) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(label(theme, name))
}
