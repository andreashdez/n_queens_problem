//! The Batch tab: runs the current settings over consecutive seeds on worker
//! threads, then summarises how often and how fast they solved.

mod controls;
mod results;
mod summary;
pub(super) mod table;

use std::{sync::Arc, time::Duration};

use gpui::{Context, PromptLevel, ScrollHandle, SharedString, Task, Window};
use n_queens_problem::run::{RunConfig, RunError};
use web_time::Instant;

use super::NQueensApp;
use crate::gui::{
    batch::{self, BatchRun, Shared, Summary},
    theme::Theme,
};
use results::Filter;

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
    filter: Filter,
    distribution_collapsed: bool,
    pub(super) scroll: ScrollHandle,
    clear_prompt: Option<Task<()>>,
}

struct Running {
    shared: Arc<Shared>,
    _driver: Task<()>,
    workers: usize,
    /// Epochs or passes taken so far, as last reported.
    steps: u64,
    /// Previous completed count and time of the most recent report.
    progress_from: Option<(usize, Instant)>,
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
            filter: Filter::All,
            distribution_collapsed: false,
            scroll: ScrollHandle::new(),
            clear_prompt: None,
        }
    }
}

impl Batch {
    fn reset_results(&mut self, shown: Option<(RunConfig, usize)>) {
        self.shown = shown;
        // Starting another batch invalidates any outstanding request to clear this one.
        self.clear_prompt = None;
        self.filter = Filter::All;
        self.scroll = ScrollHandle::new();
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
}

/// A number of a batch's runs, to draw it to scale.
fn run_count(runs: usize) -> f32 {
    f32::from(u16::try_from(runs).expect("a batch has at most 100 runs"))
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
                        executor.spawn(async move { shared.work().await })
                    })
                    .collect();
                loop {
                    executor.timer(BATCH_POLL).await;
                    // Read `done` first: every run finished before it is taken below.
                    let done = shared.is_done(workers);
                    let finished = shared.take_finished();
                    let failure = shared.take_failure();
                    let steps = shared.steps();
                    let open = this
                        .update(cx, |app, cx| {
                            app.report_batch_steps(steps, cx);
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
            workers,
            steps: 0,
            progress_from: None,
        });
        cx.notify();
    }

    /// Long runs can take minutes to finish, so their steps are reported as they go.
    fn report_batch_steps(&mut self, steps: u64, cx: &mut Context<Self>) {
        if let Some(running) = &mut self.batch.running
            && running.steps != steps
        {
            running.steps = steps;
            cx.notify();
        }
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
        if !done
            && !finished.is_empty()
            && !cx.reduce_motion()
            && let Some(running) = &mut batch.running
        {
            running.progress_from = Some((batch.results.len(), cx.background_executor().now()));
        }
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

    pub(super) fn confirm_clear_batch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let confirmation = window.prompt(
            PromptLevel::Warning,
            "Clear batch results?",
            Some("The board and run history will stay as they are. This cannot be undone."),
            &["Cancel", "Clear batch"],
            cx,
        );
        self.batch.clear_prompt = Some(cx.spawn(async move |this, cx| {
            if confirmation.await == Ok(1) {
                this.update(cx, |app, cx| {
                    app.batch.reset_results(None);
                    cx.notify();
                })
                .ok();
            }
        }));
    }

    /// Puts a batch run's settings and seed in place, to run it on the board.
    pub(super) fn load_batch_run(&mut self, seed: u64, cx: &mut Context<Self>) {
        if let Some((config, _)) = self.batch.shown {
            self.update_config(|current| *current = RunConfig { seed, ..config }, cx);
        }
    }
}
