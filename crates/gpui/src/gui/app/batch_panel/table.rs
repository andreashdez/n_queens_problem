//! Sort the actual results, not just their labels. Workers can add more rows
//! between clicks; ties use the seed so that arrival order never moves them.

use std::cmp::Ordering;

use gpui::{Context, Div, FontWeight, div, prelude::*, px, relative, rgb, rgba};
use n_queens_problem::ga::StopReason;

use super::{BatchRun, NQueensApp, Theme};
use crate::gui::{
    app::{LOCKED_TIP, outcome},
    widgets::{format_elapsed, group_digits, tip},
};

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

    fn cell(self) -> Div {
        let width = match self {
            Self::Seed => 0.23,
            Self::Outcome => 0.22,
            Self::Step => 0.17,
            Self::Best => 0.18,
            Self::Elapsed => 0.20,
        };
        div()
            .w(relative(width))
            .min_w(px(0.0))
            .px(px(2.0))
            .map(|cell| match self {
                Self::Outcome => cell.text_center(),
                _ => cell.text_right(),
            })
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

impl NQueensApp {
    pub(super) fn batch_table(
        &self,
        step: &'static str,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let sort = &self.batch.sort;
        let headers = Column::ALL.map(|column| {
            let (id, name, key) = match column {
                Column::Seed => ("batch-sort-seed", "Seed", "seed"),
                Column::Outcome => ("batch-sort-outcome", "Outcome", "outcome"),
                Column::Step => ("batch-sort-step", step, step),
                Column::Best => ("batch-sort-best", "Best", "best conflicts"),
                Column::Elapsed => ("batch-sort-elapsed", "Elapsed", "solver time"),
            };
            let selected = sort.column == column;
            let direction = if selected && !sort.descending {
                "descending"
            } else {
                "ascending"
            };
            column
                .cell()
                .id(id)
                .debug_selector(move || id.to_owned())
                .py_1()
                .cursor_pointer()
                .hover(|style| style.bg(rgb(theme.button_hover)))
                .tooltip(tip(theme, format!("Sort by {key}, {direction}")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let batch = &mut this.batch;
                    batch.sort.select(column);
                    batch.sort.apply(&mut batch.results);
                    cx.notify();
                }))
                .map(|cell| {
                    if selected {
                        let arrow = if sort.descending { '↓' } else { '↑' };
                        cell.text_color(rgb(theme.changed_text))
                            .child(format!("{name} {arrow}"))
                    } else {
                        cell.child(name)
                    }
                })
        });
        div()
            .flex()
            .flex_col()
            .text_xs()
            .child(
                div()
                    .flex()
                    .bg(rgb(theme.background))
                    .font_weight(FontWeight::SEMIBOLD)
                    .children(headers),
            )
            .children(
                self.batch
                    .results
                    .iter()
                    .map(|run| self.batch_row(run, theme, cx)),
            )
    }

    fn batch_row(
        &self,
        run: &BatchRun,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let seed = run.seed;
        let (status, color) = outcome(run.stop_reason, theme);
        let idle = self.is_idle();
        let action = if idle {
            "Click to load this seed and settings, then press Run to watch it on the board"
        } else {
            LOCKED_TIP
        };
        // Allow long seeds to break only between groups of digits.
        let digits = group_digits(seed);
        let seed_text = if seed > 999_999_999 {
            digits.replace('\u{202f}', " ")
        } else {
            digits
        };
        let elapsed = if run.elapsed.as_millis() == 0 {
            format!("{} µs", run.elapsed.as_micros())
        } else {
            format_elapsed(run.elapsed)
        };
        div()
            .id(("batch-run", seed))
            .debug_selector(move || format!("batch-row-{seed}"))
            .flex()
            .flex_shrink_0()
            .items_center()
            .py_1()
            .border_b_1()
            .border_color(rgb(theme.chart_grid))
            .when(!run.solved(), |row| {
                row.bg(rgba((theme.warning << 8) | 0x20))
            })
            .tooltip(tip(theme, format!("Seed {seed} · {status}\n{action}")))
            .when(idle, |row| {
                row.cursor_pointer()
                    .hover(|style| style.bg(rgb(theme.button)))
                    .on_click(cx.listener(move |this, _, _, cx| this.load_batch_run(seed, cx)))
            })
            .child(Column::Seed.cell().child(seed_text))
            .child(Column::Outcome.cell().text_color(color).child(
                if run.stop_reason == StopReason::EpochLimit {
                    "Limit"
                } else {
                    status
                },
            ))
            .child(Column::Step.cell().child(group_digits(run.iteration)))
            .child(Column::Best.cell().child(group_digits(run.best_conflicts)))
            .child(Column::Elapsed.cell().child(elapsed))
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
