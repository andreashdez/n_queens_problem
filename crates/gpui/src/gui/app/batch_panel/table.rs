//! Sort the actual results, not just their labels. Workers can add more rows
//! between clicks; ties use the seed so that arrival order never moves them.

use std::cmp::Ordering;

use gpui::{ClipboardItem, Context, Div, FontWeight, Role, div, prelude::*, px, relative, rgb};
use n_queens_problem::{Solver, ga::StopReason};

use super::{BatchRun, NQueensApp, RunConfig, Theme};
use crate::gui::{
    app::{
        Dropdown, LOCKED_TIP, Row, outcome,
        stats::status_badge,
        toolbar::{icons, tool_button},
    },
    export,
    hints::Hinted,
    link,
    widgets::{control, format_elapsed, group_digits, selection_bar},
};

const MORE_WIDTH: f32 = 28.0;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Column {
    #[default]
    Seed,
    Outcome,
    Step,
    Best,
    Elapsed,
}

impl Column {
    const ALL: [Self; 5] = [
        Self::Seed,
        Self::Outcome,
        Self::Step,
        Self::Best,
        Self::Elapsed,
    ];

    /// Share the same track widths between headers and rows. At the narrowest
    /// sidebar the four minimums leave 60 px for the seed, plus the More button.
    fn cell(self) -> Div {
        let cell = div().px(px(2.0));
        let (fraction, minimum) = match self {
            Self::Seed => return cell.flex_1().min_w(px(0.0)),
            Self::Outcome => (0.21, 72.0),
            Self::Step => (0.17, 57.0),
            Self::Best => (0.15, 48.0),
            Self::Elapsed => (0.19, 63.0),
        };
        cell.flex_shrink_0()
            .w(relative(fraction))
            .min_w(px(minimum))
    }

    fn number(self, value: String) -> Div {
        self.cell().text_right().truncate().child(value)
    }

    fn compare(self, a: &BatchRun, b: &BatchRun) -> Ordering {
        match self {
            Self::Seed => a.seed.cmp(&b.seed),
            Self::Outcome => rank(a.stop_reason).cmp(&rank(b.stop_reason)),
            Self::Step => a.iteration.cmp(&b.iteration),
            Self::Best => a.best_conflicts.cmp(&b.best_conflicts),
            Self::Elapsed => a.elapsed.cmp(&b.elapsed),
        }
    }
}

const fn rank(reason: StopReason) -> u8 {
    match reason {
        StopReason::Solved => 0,
        StopReason::EpochLimit => 1,
        StopReason::Cancelled => 2,
        StopReason::Unsolvable => 3,
    }
}

#[derive(Default)]
pub(super) struct Sort {
    column: Column,
    descending: bool,
}

impl Sort {
    fn select(&mut self, column: Column) {
        self.descending = self.column == column && !self.descending;
        self.column = column;
    }

    pub(super) fn apply(&self, results: &mut [BatchRun]) {
        results.sort_unstable_by(|a, b| {
            let order = self.column.compare(a, b);
            let order = if self.descending {
                order.reverse()
            } else {
                order
            };
            order.then_with(|| a.seed.cmp(&b.seed))
        });
    }
}

#[derive(Clone, Copy)]
pub(in crate::gui::app) enum BatchAction {
    Load,
    Run,
    Seed,
    Link,
    Command,
}

impl BatchAction {
    pub(in crate::gui::app) const ALL: [Self; 5] =
        [Self::Load, Self::Run, Self::Seed, Self::Link, Self::Command];

    fn row(self) -> Row {
        let label = match self {
            Self::Load => "Load settings and seed",
            Self::Run => "Run on board",
            Self::Seed => "Copy seed",
            Self::Link => "Copy link",
            Self::Command => "Copy CLI command",
        };
        Row {
            label: label.into(),
            shortcut: None,
        }
    }

    pub(in crate::gui::app) const fn enabled(self, app: &NQueensApp) -> bool {
        match self {
            Self::Load | Self::Run => app.is_idle(),
            Self::Seed | Self::Link | Self::Command => true,
        }
    }

    pub(in crate::gui::app) fn pick(
        self,
        seed: u64,
        app: &mut NQueensApp,
        cx: &mut Context<NQueensApp>,
    ) {
        let Some((config, _)) = app.batch.shown else {
            return;
        };
        match self {
            Self::Load => app.load_batch_run(seed, cx),
            Self::Run => {
                app.load_batch_run(seed, cx);
                app.run(cx);
            }
            Self::Seed => cx.write_to_clipboard(ClipboardItem::new_string(seed.to_string())),
            Self::Link => {
                let link = link::to_run(&RunConfig { seed, ..config });
                cx.write_to_clipboard(ClipboardItem::new_string(link));
            }
            Self::Command => {
                cx.write_to_clipboard(ClipboardItem::new_string(export::cli_command(&RunConfig {
                    seed,
                    ..config
                })));
            }
        }
    }
}

fn cells() -> Div {
    div()
        .flex()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .items_center()
        .text_xs()
        .whitespace_nowrap()
}

impl NQueensApp {
    fn batch_step_name(&self) -> &'static str {
        let solver = self
            .batch
            .shown
            .as_ref()
            .map_or(self.config.solver, |(config, _)| config.solver);
        match solver {
            Solver::Ga => "Epoch",
            Solver::MinConflicts => "Pass",
        }
    }

    pub(super) fn batch_headings(
        &self,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let sort = &self.batch.sort;
        let step = self.batch_step_name();
        let compact = width < 420.0;
        let headers = Column::ALL.map(|column| {
            let (id, name, key) = match column {
                Column::Seed => ("batch-sort-seed", "Seed", "seed"),
                Column::Outcome => (
                    "batch-sort-outcome",
                    if compact { "Result" } else { "Outcome" },
                    "outcome",
                ),
                Column::Step => ("batch-sort-step", step, step),
                Column::Best => ("batch-sort-best", "Best", "best conflicts"),
                Column::Elapsed => (
                    "batch-sort-elapsed",
                    if compact { "Time" } else { "Elapsed" },
                    "solver time",
                ),
            };
            let selected = sort.column == column;
            let direction = if selected && !sort.descending {
                "descending"
            } else {
                "ascending"
            };
            let hint = format!("Sort by {key}, {direction}");
            let cell = column.cell().id(id);
            control(cell, theme, Role::Button, hint.clone(), true)
                .debug_selector(move || id.to_owned())
                .flex()
                .h_full()
                .items_center()
                .map(|cell| match column {
                    Column::Outcome => cell.justify_center(),
                    _ => cell.justify_end(),
                })
                .cursor_pointer()
                .hover(|style| style.bg(rgb(theme.button_hover)))
                .visual_hint(theme, hint)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let batch = &mut this.batch;
                    batch.sort.select(column);
                    batch.sort.apply(&mut batch.results);
                    cx.notify();
                }))
                .when(selected, |cell| {
                    let arrow = if sort.descending {
                        icons::DOWN
                    } else {
                        icons::UP
                    };
                    cell.text_color(rgb(theme.changed_text))
                        .child(arrow.paint(theme.changed_text))
                })
                .child(name)
        });
        div()
            .flex()
            .flex_shrink_0()
            .h(px(24.0))
            .pr(px(MORE_WIDTH))
            .bg(rgb(theme.background))
            .text_color(rgb(theme.muted_text))
            .font_weight(FontWeight::SEMIBOLD)
            .child(cells().children(headers))
    }

    pub(super) fn batch_row(
        &self,
        run: &BatchRun,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let seed = run.seed;
        let loaded = self.config.seed == seed
            && self
                .batch
                .shown
                .is_some_and(|(config, _)| self.config == RunConfig { seed, ..config });
        let (status, color) = outcome(run.stop_reason, theme);
        let label = match run.stop_reason {
            StopReason::EpochLimit => "Limit",
            StopReason::Unsolvable if width < 480.0 => "None",
            _ => status,
        };
        let marker = if run.solved() {
            div().child(icons::CHECK.paint(theme.solved))
        } else {
            div().size(px(6.0)).rounded_full().bg(color)
        };
        let badge = status_badge(label, color, marker)
            .h(px(20.0))
            .px_1()
            .gap(px(2.0))
            .text_size(px(11.0));
        let elapsed = if run.elapsed.as_millis() == 0 {
            format!("{} µs", run.elapsed.as_micros())
        } else {
            format_elapsed(run.elapsed)
        };
        let idle = self.is_idle();
        let action = if idle {
            "Click to load settings and seed"
        } else {
            LOCKED_TIP
        };
        let step = self.batch_step_name();
        let iteration = group_digits(run.iteration);
        let best = group_digits(run.best_conflicts);
        let summary =
            format!("Seed {seed} · {status}\n{step} {iteration} · Best {best} · {elapsed}");
        let hint = format!("{summary}\n{action}");
        // Keep the menu outside the load target, including its deferred list.
        let values = cells()
            .id("batch-values")
            .hint(theme, hint)
            .when(idle, |row| {
                row.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.load_batch_run(seed, cx)))
            })
            .child(Column::Seed.number(group_digits(seed)))
            .child(Column::Outcome.cell().flex().justify_center().child(badge))
            .child(Column::Step.number(iteration))
            .child(
                Column::Best
                    .number(best)
                    .when(run.best_conflicts != 0, |cell| {
                        cell.text_color(rgb(theme.warning))
                    }),
            )
            .child(Column::Elapsed.number(elapsed));
        let menu = Dropdown::Batch(seed);
        let name = format!("More actions for seed {seed}");
        let open = self.is_open(menu);
        let toggle = tool_button(theme, "batch-more", name, icons::MORE, true, open)
            .debug_selector(move || format!("batch-more-{seed}"))
            .size(px(MORE_WIDTH))
            .px_0();
        div()
            .id(("batch-run", seed))
            .role(Role::ListItem)
            .aria_label(summary)
            .aria_selected(loaded)
            .debug_selector(move || format!("batch-row-{seed}"))
            .relative()
            .flex()
            .flex_shrink_0()
            .h(px(32.0))
            .items_center()
            .border_b_1()
            .border_color(rgb(theme.chart_grid))
            .when(loaded, |row| {
                row.bg(rgb(theme.accent).alpha(0.11))
                    .child(selection_bar(theme))
            })
            .when(idle, |row| {
                row.hover(move |style| {
                    style.bg(if loaded {
                        rgb(theme.accent).alpha(0.18)
                    } else {
                        rgb(theme.button)
                    })
                })
            })
            .child(values)
            .child(self.dropdown(
                menu,
                toggle,
                "More actions for this seed",
                BatchAction::ALL.into_iter().map(BatchAction::row),
                theme,
                cx,
            ))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::gui::app::batch_panel::Batch;

    const fn run(seed: u64, step: u32, conflicts: u32, micros: u64) -> BatchRun {
        BatchRun {
            seed,
            stop_reason: if conflicts == 0 {
                StopReason::Solved
            } else {
                StopReason::EpochLimit
            },
            iteration: step,
            best_conflicts: conflicts,
            elapsed: Duration::from_micros(micros),
        }
    }

    #[test]
    fn sorting_uses_numbers_and_full_precision_not_formatted_text() {
        let mut runs = [run(10, 100, 4, 22), run(2, 100, 12, 8), run(9, 3, 0, 98)];
        let mut sort = Sort::default();
        for (column, expected) in [
            (Column::Seed, [10, 9, 2]),
            (Column::Step, [9, 2, 10]),
            (Column::Outcome, [9, 2, 10]),
            (Column::Best, [9, 10, 2]),
            (Column::Elapsed, [2, 10, 9]),
            (Column::Elapsed, [9, 10, 2]),
            (Column::Seed, [2, 9, 10]),
        ] {
            sort.select(column);
            sort.apply(&mut runs);
            assert_eq!(runs.map(|run| run.seed), expected);
        }
    }

    #[test]
    fn later_workers_keep_the_chosen_order_and_ties_are_deterministic() {
        let mut batch = Batch::default();
        batch.sort.select(Column::Step);
        batch.sort.select(Column::Step);
        batch.record(vec![run(u64::MAX, 80, 0, 2), run(2, 10, 0, 4)]);
        batch.record(vec![run(1, 80, 0, 1), run(0, 90, 4, 3)]);
        assert_eq!(
            batch.results.iter().map(|run| run.seed).collect::<Vec<_>>(),
            [0, 1, u64::MAX, 2]
        );
        assert_eq!(batch.summary.solved, 3);
        batch.reset_results(None);
        assert_eq!(batch.summary.solved_distribution, []);
    }
}
