//! The side panel: presets, the solver, board size, seed, and solver settings; the
//! run history; or batch runs.

use gpui::{Context, Div, Stateful, div, prelude::*, px, rgb};
use n_queens_problem::{Solver, ga::SelectionStrategy};

use super::{
    Dropdown, LOCKED_TIP, MAX_BOARD_SIZE, MIN_BOARD_SIZE, NQueensApp, Row, SideTab, field::Field,
    outcome, solver_label,
};
use crate::gui::{
    history::{self, Entry, Slot},
    presets::Preset,
    settings::{Direction, Setting},
    theme::Theme,
    widgets::{
        accent_button, button, fit_labels, format_elapsed, group_digits, label, scroll_indicator,
        step_button, tip,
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
                .text_sm()
                .on_click(cx.listener(move |this, _, _, cx| this.show_side_tab(side_tab, cx)))
        };
        let history_label = if self.runs.is_empty() {
            "History".to_owned()
        } else {
            format!("History ({})", self.runs.len())
        };
        let action = self.render_side_action(theme, cx);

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
                SideTab::Settings => self.render_settings(panel, theme, cx),
                SideTab::History => self.render_history(panel, theme, cx),
                SideTab::Batch => self.render_batch(panel, theme, cx),
            });

        div()
            .flex_shrink_1()
            .min_h(px(0.0))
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
                            .child(tab("tab-history", history_label, SideTab::History))
                            .child(tab(
                                "tab-batch",
                                self.batch.tab_label().to_owned(),
                                SideTab::Batch,
                            )),
                    )
                    .child(action),
            )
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
    fn render_side_action(&self, theme: &'static Theme, cx: &Context<Self>) -> Stateful<Div> {
        match self.side_tab {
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
                step_button(theme, "clear-batch", "Clear", can_clear)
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

    fn render_settings<E: ParentElement>(
        &self,
        panel: E,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> E {
        let config = &self.config;
        let idle = self.is_idle();
        let matching = Preset::matching(config);
        let rows = Setting::visible(config).map(|setting| self.render_setting(setting, theme, cx));

        let strategy_row = (config.solver == Solver::Ga).then(|| {
            let strategy_label = |strategy| match strategy {
                SelectionStrategy::Roulette => "Roulette",
                SelectionStrategy::Tournament => "Tournament",
            };
            let open = self.is_open(Dropdown::Strategy);
            let toggle = fit_labels(
                button(
                    theme,
                    "strategy",
                    format!(
                        "{} {}",
                        strategy_label(config.ga.selection_strategy),
                        if open { "▴" } else { "▾" }
                    ),
                    idle,
                )
                .px_2()
                .py_0()
                .text_sm(),
                &["Roulette ▾", "Tournament ▾"],
            );
            // Each row says how it picks parents.
            let rows = SelectionStrategy::ALL.into_iter().map(|strategy| Row {
                label: match strategy {
                    SelectionStrategy::Roulette => "Roulette: a chance in proportion to fitness",
                    SelectionStrategy::Tournament => {
                        "Tournament: the fewest conflicts of a random few"
                    }
                }
                .into(),
                shortcut: None,
            });
            let picker = self.dropdown(
                Dropdown::Strategy,
                toggle,
                if idle {
                    "How each parent is picked; Tournament size sets how many boards a tournament compares"
                } else {
                    LOCKED_TIP
                },
                rows,
                theme,
                cx,
            );
            setting_row(theme, "Selection").child(picker)
        });
        let note = if idle {
            "Click a value to type it. Changing a setting clears the board. Values in blue differ from the defaults."
        } else {
            "Stop or reset the run to change settings."
        };

        panel
            .child(self.render_preset_picker(matching, theme, cx))
            .children(self.render_run_settings(theme, cx))
            .child(div().pt_2().child(label(
                theme,
                format!("{} settings", solver_label(config.solver)),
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

    /// The preset the settings match, or Custom, on a button that drops down every
    /// preset; picking one fills in its settings, keeping the seed.
    fn render_preset_picker(
        &self,
        matching: Option<Preset>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let idle = self.is_idle();
        let current = matching.map_or("Custom", Preset::label);
        let arrow = if self.is_open(Dropdown::Presets) {
            "▴"
        } else {
            "▾"
        };
        let toggle = button(theme, "preset-picker", format!("{current} {arrow}"), idle)
            .px_2()
            .py_0()
            .text_sm();
        let rows = Preset::ALL.iter().map(|preset| Row {
            label: preset.label().into(),
            shortcut: None,
        });
        let picker = self.dropdown(
            Dropdown::Presets,
            toggle,
            if idle {
                "Pick a preset: it sets the solver, size, and every setting, and keeps the seed"
            } else {
                LOCKED_TIP
            },
            rows,
            theme,
            cx,
        );
        div()
            .pt_1()
            .child(setting_row(theme, "Preset").child(picker))
    }

    /// The solver, the board size, and the seed.
    fn render_run_settings(&self, theme: &'static Theme, cx: &Context<Self>) -> [gpui::Div; 3] {
        let config = &self.config;
        let idle = self.is_idle();
        let solver_open = self.is_open(Dropdown::Solver);
        let solver_toggle = fit_labels(
            button(
                theme,
                "solver",
                format!(
                    "{} {}",
                    solver_label(config.solver),
                    if solver_open { "▴" } else { "▾" }
                ),
                idle,
            )
            .px_2()
            .py_0()
            .text_sm(),
            &["Genetic algorithm ▾", "Min-conflicts ▾"],
        );
        let solver_rows = Solver::ALL
            .into_iter()
            .zip(["G", "M"])
            .map(|(solver, key)| Row {
                label: solver_label(solver).into(),
                shortcut: Some(key),
            });
        let solver_picker = self.dropdown(
            Dropdown::Solver,
            solver_toggle,
            if idle {
                "The search that places the queens: the genetic algorithm (G) or min-conflicts repair (M)"
            } else {
                LOCKED_TIP
            },
            solver_rows,
            theme,
            cx,
        );
        let seed_row = setting_row(theme, "Seed").child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap_1()
                .child(
                    self.render_field(Field::Seed, config.seed.to_string(), theme.text, theme, cx)
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden(),
                )
                .child(
                    button(theme, "new-seed", "New", idle)
                        .px_2()
                        .py_0()
                        .tooltip(tip(
                            theme,
                            if idle {
                                "Pick a random seed (N)"
                            } else {
                                LOCKED_TIP
                            },
                        ))
                        .when(idle, |button| {
                            button.on_click(cx.listener(|this, _, _, cx| this.new_seed(cx)))
                        }),
                ),
        );
        [
            setting_row(theme, "Solver").child(solver_picker),
            self.render_size_row(theme, cx),
            seed_row,
        ]
    }

    /// The board size: `−`, the size to click and type, and `+`.
    fn render_size_row(&self, theme: &'static Theme, cx: &Context<Self>) -> gpui::Div {
        let size = self.config.size;
        let idle = self.is_idle();
        let can_shrink = idle && size > MIN_BOARD_SIZE;
        let can_grow = idle && size < MAX_BOARD_SIZE;
        let resize_tip = |enabled: bool, hint: &'static str, limit: String| {
            tip(
                theme,
                match (idle, enabled) {
                    (false, _) => LOCKED_TIP.to_owned(),
                    (true, true) => hint.to_owned(),
                    (true, false) => limit,
                },
            )
        };

        setting_row(theme, "Board size").child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    step_button(theme, "smaller", "−", can_shrink)
                        .tooltip(resize_tip(
                            can_shrink,
                            "Smaller board (↓ or −)",
                            format!("The smallest board is {MIN_BOARD_SIZE}×{MIN_BOARD_SIZE}"),
                        ))
                        .when(can_shrink, |button| {
                            button.on_click(
                                cx.listener(|this, _, _, cx| this.resize(Direction::Down, cx)),
                            )
                        }),
                )
                .child(
                    self.render_field(Field::Size, format!("{size}×{size}"), theme.text, theme, cx)
                        .w(px(104.0))
                        .justify_center(),
                )
                .child(
                    step_button(theme, "larger", "+", can_grow)
                        .tooltip(resize_tip(
                            can_grow,
                            "Larger board (↑ or =)",
                            format!("The largest board is {0}×{0}", group_digits(MAX_BOARD_SIZE)),
                        ))
                        .when(can_grow, |button| {
                            button.on_click(
                                cx.listener(|this, _, _, cx| this.resize(Direction::Up, cx)),
                            )
                        }),
                ),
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

pub(super) fn setting_row(theme: &Theme, name: &'static str) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(label(theme, name))
}
