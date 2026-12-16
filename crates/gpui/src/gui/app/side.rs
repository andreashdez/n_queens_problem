//! The side panel: presets, the solver, board size, seed, and solver settings; the
//! run history; or batch runs.

use gpui::{Context, Div, FontWeight, Pixels, Stateful, div, prelude::*, px, rgb};
use n_queens_problem::{Solver, ga::SelectionStrategy};

use super::{
    Dropdown, LOCKED_TIP, MAX_BOARD_SIZE, MIN_BOARD_SIZE, NQueensApp, Row, SideTab,
    board_panel::measure, field::Field, outcome, solver_label, strategy_label,
};
use crate::gui::{
    history::{self, Entry, Slot},
    presets::Preset,
    settings::{Direction, Section, Setting},
    theme::Theme,
    widgets::{
        NEW_SEED_ICON, accent_button, beside_segmented, board_size, button, compact,
        compact_button, fit_labels, format_elapsed, group_digits, icon_button, join_parts, label,
        scroll_indicator, tip,
    },
};

impl NQueensApp {
    /// A stat card's width, which the side panel's value fields take, once measured.
    fn card_width(&self) -> Option<Pixels> {
        self.board_layout.get().card_width
    }

    /// `toggle`, a dropdown's button, as wide as a stepper's `−`, value, and `+`, so
    /// the side panel's dropdowns and steppers form one column, once it is measured.
    fn span_steppers(&self, toggle: Stateful<Div>) -> Stateful<Div> {
        match self.board_layout.get().stepper_width {
            Some(width) => toggle.w(width),
            None => toggle,
        }
    }

    pub(super) fn render_side_panel(
        &self,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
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
                    .child(self.render_side_tabs(theme, cx))
                    .child(beside_segmented(action)),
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
                button(theme, "defaults", "Defaults", can_restore)
                    .tooltip(tip(theme, defaults_tip))
                    .when(can_restore, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| {
                            this.restore_default_settings(cx);
                        }))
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

    fn render_settings<E: ParentElement>(
        &self,
        mut panel: E,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> E {
        let config = &self.config;
        for &section in Section::for_solver(config.solver) {
            let expanded = self.expanded_sections.contains(&section);
            panel = panel.child(self.section_header(section, expanded, theme, cx));
            if !expanded {
                continue;
            }
            if section == Section::General {
                panel = panel
                    .child(self.render_preset_picker(Preset::matching(config), theme, cx))
                    .children(self.render_run_settings(theme, cx));
                continue;
            }
            if section == Section::Algorithm && config.solver == Solver::Ga {
                panel = panel.child(self.render_strategy(theme, cx));
            }
            panel = panel.children(
                Setting::visible(config)
                    .filter(|setting| setting.section() == section)
                    .map(|setting| self.render_setting(setting, theme, cx)),
            );
        }
        panel
    }

    /// Keep a collapsed group's most useful information in view.
    fn section_summary(&self, section: Section) -> String {
        let config = &self.config;
        match section {
            Section::General => format!(
                "{} · {}",
                solver_label(config.solver),
                board_size(config.size)
            ),
            Section::Algorithm => match config.solver {
                Solver::Ga => format!("{} epochs max", group_digits(config.ga.max_epochs)),
                Solver::MinConflicts => format!("{} passes max", group_digits(config.max_passes)),
            },
            Section::Advanced => {
                let changed = Setting::visible(config)
                    .filter(|setting| setting.section() == section && setting.is_changed(config))
                    .count();
                if changed == 0 {
                    "Defaults".to_owned()
                } else {
                    format!("{changed} changed")
                }
            }
            Section::LocalSearch if config.ga.local_search_rate == 0.0 => "Off".to_owned(),
            Section::LocalSearch => Setting::LocalSearchRate.value(config),
        }
    }

    fn section_header(
        &self,
        section: Section,
        expanded: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(("settings-section", section as usize))
            .debug_selector(|| section.label().to_owned())
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .px_1()
            .py(px(2.0))
            .when(section != Section::General, |row| {
                row.mt_1().border_t_1().border_color(rgb(theme.button))
            })
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(theme.button)))
            .text_sm()
            .child(
                div()
                    .w(px(12.0))
                    .text_color(rgb(theme.muted_text))
                    .child(if expanded { "▾" } else { "▸" }),
            )
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(section.label()),
            )
            .when(!expanded, |row| {
                row.child(
                    label(theme, self.section_summary(section))
                        .ml_auto()
                        .text_xs(),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.expanded_sections.remove(&section) {
                    this.expanded_sections.insert(section);
                }
                cx.notify();
            }))
    }

    fn render_strategy(&self, theme: &'static Theme, cx: &Context<Self>) -> Div {
        let config = &self.config;
        let idle = self.is_idle();
        let open = self.is_open(Dropdown::Strategy);
        let toggle = self.span_steppers(fit_labels(
            compact_button(
                theme,
                "strategy",
                format!(
                    "{} {}",
                    strategy_label(config.ga.selection_strategy),
                    if open { "▴" } else { "▾" }
                ),
                idle,
            ),
            &["Roulette ▾", "Tournament ▾"],
        ));
        // Each row says how it picks parents.
        let rows = SelectionStrategy::ALL.into_iter().map(|strategy| Row {
            label: match strategy {
                SelectionStrategy::Roulette => "Roulette: a chance in proportion to fitness",
                SelectionStrategy::Tournament => "Tournament: the fewest conflicts of a random few",
            }
            .into(),
            shortcut: None,
        });
        let picker = self.dropdown(
            Dropdown::Strategy,
            toggle,
            if idle {
                "How to pick parents. Tournament size sets how many boards compete."
            } else {
                LOCKED_TIP
            },
            rows,
            theme,
            cx,
        );
        setting_row(theme, "Selection").child(picker)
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
        // The name alone, so it fits the button; the size shows in its own row below.
        let current = matching.map_or("Custom", Preset::name);
        let arrow = if self.is_open(Dropdown::Presets) {
            "▴"
        } else {
            "▾"
        };
        let toggle = self.span_steppers(
            compact_button(theme, "preset-picker", format!("{current} {arrow}"), idle)
                .flex()
                .justify_center(),
        );
        let rows = Preset::ALL.iter().map(|preset| Row {
            label: format!("{} · {}", preset.label(), preset.description()).into(),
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
        setting_row(theme, "Preset").child(picker)
    }

    /// The solver, the board size, and the seed.
    fn render_run_settings(&self, theme: &'static Theme, cx: &Context<Self>) -> [gpui::Div; 3] {
        let config = &self.config;
        let idle = self.is_idle();
        let solver_open = self.is_open(Dropdown::Solver);
        let solver_toggle = self.span_steppers(fit_labels(
            compact_button(
                theme,
                "solver",
                format!(
                    "{} {}",
                    solver_label(config.solver),
                    if solver_open { "▴" } else { "▾" }
                ),
                idle,
            ),
            &["Genetic algorithm ▾", "Min-conflicts ▾"],
        ));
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
        // At least as wide as a stat card, as is the board size, and wider for a seed
        // too long for it; until the cards are measured, the row's free width.
        let card_width = self.card_width();
        let seed_row = setting_row(theme, "Seed").child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .when(card_width.is_none(), |controls| {
                    controls.flex_1().min_w(px(0.0))
                })
                .child(
                    self.render_field(
                        Field::Seed,
                        group_digits(config.seed),
                        theme.text,
                        theme,
                        cx,
                    )
                    .justify_center()
                    .overflow_hidden()
                    .map(|field| match card_width {
                        Some(width) => field.min_w(width),
                        None => field.flex_1().min_w(px(0.0)),
                    }),
                )
                .child(
                    icon_button(theme, "new-seed", NEW_SEED_ICON, idle)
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
                .relative()
                .flex()
                .items_center()
                .gap_1()
                // Every stepper's width, which the dropdowns above and below take.
                .child(measure(&self.board_layout, |layout, bounds| {
                    layout.stepper_width = Some(bounds.size.width);
                }))
                .child(
                    icon_button(theme, "smaller", "−", can_shrink)
                        .tooltip(resize_tip(
                            can_shrink,
                            "Smaller board (↓ or −)",
                            format!("The smallest board is {}", board_size(MIN_BOARD_SIZE)),
                        ))
                        .when(can_shrink, |button| {
                            button.on_click(
                                cx.listener(|this, _, _, cx| this.resize(Direction::Down, cx)),
                            )
                        }),
                )
                .child(
                    self.render_field(Field::Size, board_size(size), theme.text, theme, cx)
                        .w(self.card_width().unwrap_or(px(104.0)))
                        .justify_center(),
                )
                .child(
                    icon_button(theme, "larger", "+", can_grow)
                        .tooltip(resize_tip(
                            can_grow,
                            "Larger board (↑ or =)",
                            format!("The largest board is {}", board_size(MAX_BOARD_SIZE)),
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
        let field = Field::Setting(setting);
        let enabled = field.disabled_reason(self).is_none();
        let id = setting as usize;
        let can_lower = enabled && setting.can_step(config, Direction::Down);
        let can_raise = enabled && setting.can_step(config, Direction::Up);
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
                    icon_button(theme, ("setting-down", id), "−", can_lower).when(
                        can_lower,
                        |button| {
                            button.on_click(cx.listener(move |this, _, _, cx| {
                                this.step_setting(setting, Direction::Down, cx);
                            }))
                        },
                    ),
                )
                .child(
                    self.render_field(field, setting.value(config), value_color, theme, cx)
                        .debug_selector(|| setting.label().to_owned())
                        // As wide as a stat card, as are the board size and seed.
                        .w(self.card_width().unwrap_or(px(72.0)))
                        .justify_center(),
                )
                .child(icon_button(theme, ("setting-up", id), "+", can_raise).when(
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
