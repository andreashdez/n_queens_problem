//! The Batch tab: runs the current settings over consecutive seeds on worker
//! threads, then summarises how often and how fast they solved.

mod table;

use std::{fs, sync::Arc, time::Duration};

use gpui::{Context, Div, SharedString, Task, div, prelude::*, px, relative, rgb};
use n_queens_problem::{
    Solver,
    run::{RunConfig, RunError},
};

use super::{NQueensApp, side::setting_row, solver_label};
use crate::gui::{
    batch::{self, BatchRun, RUN_COUNTS, Shared, Summary},
    export,
    theme::Theme,
    widgets::{
        accent_button, board_size, button, compact, format_elapsed, group_digits, label,
        option_button, tip,
    },
};

/// How often a running batch reports the runs it has finished.
pub(super) const BATCH_POLL: Duration = Duration::from_millis(100);
const DEFAULT_COUNT: usize = 20;

/// The batch being run or last run.
pub(super) struct Batch {
    /// How many seeds the next batch runs.
    pub(super) count: usize,
    /// The settings and size of the batch shown; the settings hold its first seed.
    shown: Option<(RunConfig, usize)>,
    /// Finished runs, in the order shown and exported.
    pub(super) results: Vec<BatchRun>,
    sort: table::Sort,
    summary: Summary,
    error: Option<SharedString>,
    running: Option<Running>,
}

struct Running {
    shared: Arc<Shared>,
    _driver: Task<()>,
}

impl Default for Batch {
    fn default() -> Self {
        Self {
            count: DEFAULT_COUNT,
            shown: None,
            results: Vec::new(),
            sort: table::Sort::default(),
            summary: Summary::default(),
            error: None,
            running: None,
        }
    }
}

impl Batch {
    fn reset_results(&mut self, shown: Option<(RunConfig, usize)>) {
        self.shown = shown;
        self.results.clear();
        self.summary = Summary::default();
        self.error = None;
    }

    fn record(&mut self, finished: Vec<BatchRun>) {
        if !finished.is_empty() {
            self.results.extend(finished);
            self.sort.apply(&mut self.results);
            self.summary = Summary::of(&self.results);
        }
    }

    pub(super) const fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Whether a running batch can still be cancelled.
    pub(super) fn can_cancel(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|running| !running.shared.is_cancelled())
    }

    /// Whether there is a finished batch to clear.
    pub(super) const fn can_clear(&self) -> bool {
        self.running.is_none() && self.shown.is_some()
    }

    /// The tab's label, marked while a batch runs; the panel shows the progress.
    pub(super) const fn tab_label(&self) -> &'static str {
        if self.running.is_some() {
            "Batch …"
        } else {
            "Batch"
        }
    }
}

/// Stops a batch's workers when its driver is dropped, as when the window closes.
struct CancelOnDrop(Arc<Shared>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

impl NQueensApp {
    /// Runs the current settings over the next seeds, one run per core at a time.
    pub(super) fn start_batch(&mut self, cx: &mut Context<Self>) {
        if self.batch.is_running() {
            return;
        }
        let config = self.config;
        let count = self.batch.count;
        let workers = batch::workers(count);
        let shared = Arc::new(Shared::new(config, count));
        let driver = cx.spawn({
            let shared = Arc::clone(&shared);
            async move |this, cx| {
                let _cancel = CancelOnDrop(Arc::clone(&shared));
                let executor = cx.background_executor().clone();
                let _workers: Vec<Task<()>> = (0..workers)
                    .map(|_| {
                        let shared = Arc::clone(&shared);
                        executor.spawn(async move { shared.work() })
                    })
                    .collect();
                loop {
                    executor.timer(BATCH_POLL).await;
                    // Read `done` first: every run finished before it is taken below.
                    let done = shared.is_done(workers);
                    let finished = shared.take_finished();
                    let failure = shared.take_failure();
                    let open = this
                        .update(cx, |app, cx| {
                            app.add_batch_runs(finished, failure, done, cx);
                        })
                        .is_ok();
                    if done || !open {
                        break;
                    }
                }
            }
        });
        self.batch.reset_results(Some((config, count)));
        self.batch.running = Some(Running {
            shared,
            _driver: driver,
        });
        cx.notify();
    }

    fn add_batch_runs(
        &mut self,
        finished: Vec<BatchRun>,
        failure: Option<RunError>,
        done: bool,
        cx: &mut Context<Self>,
    ) {
        if finished.is_empty() && failure.is_none() && !done {
            return;
        }
        let batch = &mut self.batch;
        batch.record(finished);
        if let Some(error) = failure {
            batch.error = Some(format!("The batch stopped: {error}").into());
        }
        if done {
            batch.running = None;
        }
        cx.notify();
    }

    /// Stops a running batch, keeping the runs it has finished.
    pub(super) fn cancel_batch(&self, cx: &mut Context<Self>) {
        if let Some(running) = &self.batch.running {
            running.shared.cancel();
            cx.notify();
        }
    }

    pub(super) fn clear_batch(&mut self, cx: &mut Context<Self>) {
        if self.batch.can_clear() {
            self.batch.reset_results(None);
            cx.notify();
        }
    }

    fn select_batch_count(&mut self, count: usize, cx: &mut Context<Self>) {
        if !self.batch.is_running() {
            self.batch.count = count;
            cx.notify();
        }
    }

    /// Puts a batch run's settings and seed in place, to run it on the board.
    pub(super) fn load_batch_run(&mut self, seed: u64, cx: &mut Context<Self>) {
        if let Some((config, _)) = self.batch.shown {
            self.update_config(|current| *current = RunConfig { seed, ..config }, cx);
        }
    }

    pub(super) fn render_batch<E: ParentElement>(
        &self,
        panel: E,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> E {
        let batch = &self.batch;
        let running = batch.is_running();
        let first = group_digits(self.config.seed);
        let last = group_digits(batch::seed_at(self.config.seed, batch.count - 1));
        let counts = RUN_COUNTS.map(|count| {
            compact(option_button(
                theme,
                ("batch-count", count),
                count.to_string(),
                count == batch.count,
                !running,
            ))
            .tooltip(tip(
                theme,
                if running {
                    "Wait for the batch to finish, or cancel it".to_owned()
                } else {
                    format!("Run {count} seeds")
                },
            ))
            .when(!running, |button| {
                button
                    .on_click(cx.listener(move |this, _, _, cx| this.select_batch_count(count, cx)))
            })
        });
        panel
            .child(
                setting_row(theme, "Runs")
                    .pt_1()
                    .child(div().flex().gap_1().children(counts)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.muted_text))
                    .child(format!(
                        "Seeds {first} – {last} with the current settings, {} at a time.",
                        batch::workers(batch.count)
                    )),
            )
            .child(self.batch_actions(&first, &last, theme, cx))
            .children(
                batch
                    .error
                    .clone()
                    .map(|error| div().text_sm().text_color(rgb(theme.error)).child(error)),
            )
            .children(
                batch
                    .shown
                    .map(|(config, total)| self.render_batch_results(config, total, theme, cx)),
            )
    }

    fn batch_actions(
        &self,
        first: &str,
        last: &str,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let batch = &self.batch;
        let running = batch.is_running();
        let action = if running {
            let can_cancel = batch.can_cancel();
            compact(button(
                theme,
                "batch-cancel",
                if can_cancel {
                    "Cancel"
                } else {
                    "Cancelling…"
                },
                can_cancel,
            ))
            .debug_selector(|| "batch-cancel".to_owned())
            .tooltip(tip(
                theme,
                "Stop the batch, keeping the runs it has finished",
            ))
            .when(can_cancel, |button| {
                button.on_click(cx.listener(|this, _, _, cx| this.cancel_batch(cx)))
            })
        } else {
            compact(accent_button(theme, "batch-run", "Run batch", true))
                .debug_selector(|| "batch-run".to_owned())
                .tooltip(tip(
                    theme,
                    format!("Run the current settings with seeds {first}–{last}"),
                ))
                .on_click(cx.listener(|this, _, _, cx| this.start_batch(cx)))
        };
        let progress = batch.shown.map(|(_, total)| {
            let done = batch.results.len();
            if !running && done < total && batch.error.is_none() {
                label(theme, format!("Cancelled · {done} of {total}")).text_xs()
            } else {
                label(theme, format!("{done} of {total} done")).text_xs()
            }
        });
        let save = batch
            .shown
            .filter(|_| !running && !batch.results.is_empty())
            .map(|(config, _)| {
                compact(button(theme, "batch-export", "Export CSV", true))
                    .debug_selector(|| "batch-export".to_owned())
                    .tooltip(tip(
                        theme,
                        "Save the finished runs in table order, one row per seed",
                    ))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let name = format!("batch-{}", export::file_name(&config));
                        let runs = this.batch.results.clone();
                        Self::save_csv(&name, window, cx, move |path| {
                            fs::write(path, export::batch_csv(&config, &runs))
                        });
                    }))
            });

        div()
            .pt_1()
            .flex()
            .items_center()
            .gap_2()
            .child(action)
            .children(save)
            .children(progress)
    }

    /// The batch's summary, then its runs, each clickable to load its seed.
    fn render_batch_results(
        &self,
        config: RunConfig,
        total: usize,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let summary = &self.batch.summary;
        let (median_label, chart_title, step) = match config.solver {
            Solver::Ga => ("Median epochs to solve", "Epochs to solve", "Epoch"),
            Solver::MinConflicts => ("Median passes to solve", "Passes to solve", "Pass"),
        };
        let percent = (summary.solved * 100)
            .checked_div(summary.runs)
            .unwrap_or(0);
        let best_conflicts = match (summary.median_best_conflicts, summary.fewest_best_conflicts) {
            (Some(median), Some(fewest)) => format!(
                "median {} · fewest {}",
                group_digits(median),
                group_digits(fewest)
            ),
            _ => "—".to_owned(),
        };
        // The smaller text of the side panel's values.
        let value = |name: &'static str, text: String| {
            setting_row(theme, name).child(div().text_sm().child(text))
        };

        div()
            .pt_2()
            .flex()
            .flex_col()
            .gap_1()
            .child(label(
                theme,
                format!(
                    "{} · {} · seeds {} – {}",
                    solver_label(config.solver),
                    board_size(config.size),
                    group_digits(config.seed),
                    group_digits(batch::seed_at(config.seed, total - 1))
                ),
            ))
            .child(value(
                "Solved",
                format!(
                    "{} of {} ({percent} %)",
                    group_digits(summary.solved),
                    group_digits(summary.runs)
                ),
            ))
            .child(value(
                "Median time",
                summary
                    .median_elapsed
                    .map_or_else(|| "—".to_owned(), format_elapsed),
            ))
            .child(value(
                median_label,
                summary
                    .median_solved_iteration
                    .map_or_else(|| "—".to_owned(), group_digits),
            ))
            .child(value("Best conflicts", best_conflicts))
            .when(summary.runs > 0, |panel| {
                panel
                    .child(distribution(summary, chart_title, theme))
                    .child(self.batch_table(step, theme, cx))
            })
    }
}

/// All bars use the same denominator, including runs that never solved.
fn distribution(summary: &Summary, title: &'static str, theme: &'static Theme) -> Div {
    let total = u16::try_from(summary.runs).expect("a batch has at most 100 runs");
    let bar = |range: String, count: u16, color| {
        div()
            .flex()
            .gap_2()
            .items_center()
            .child(div().w(px(100.0)).child(range))
            .child(
                div()
                    .flex_1()
                    .h(px(8.0))
                    .rounded_sm()
                    .bg(rgb(theme.chart_grid))
                    .child(
                        div()
                            .h_full()
                            .w(relative(f32::from(count) / f32::from(total)))
                            .rounded_sm()
                            .bg(rgb(color)),
                    ),
            )
            .child(div().w(px(28.0)).text_right().child(count.to_string()))
    };
    let bins = summary.solved_distribution.iter().map(|bin| {
        let range = if bin.first == bin.last {
            group_digits(bin.first)
        } else {
            format!("{}–{}", group_digits(bin.first), group_digits(bin.last))
        };
        bar(range, bin.count, theme.series_best)
    });
    div()
        .debug_selector(|| "batch-distribution".to_owned())
        .mt_1()
        .text_xs()
        .child(setting_row(theme, title).child(label(theme, "Runs")))
        .children(bins)
        .when(summary.runs != summary.solved, |chart| {
            let unsolved = total - u16::try_from(summary.solved).expect("a subset of the runs");
            chart.child(bar("Unsolved".to_owned(), unsolved, theme.warning))
        })
}
