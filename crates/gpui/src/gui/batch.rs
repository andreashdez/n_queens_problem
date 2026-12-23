//! Batch runs: the current settings over consecutive seeds, each run to its end on
//! a worker thread, summarised the way the command line's parameter sweep does.

use std::{
    future::poll_fn,
    num::NonZeroUsize,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    task::Poll,
    thread,
    time::Duration,
};

use n_queens_problem::{
    ga::StopReason,
    run::{Run, RunConfig, RunError},
};

/// The batch sizes to pick from.
pub const RUN_COUNTS: [usize; 5] = [5, 10, 20, 50, 100];
/// Solver time before a worker checks for cancellation and gives up its thread, which
/// in a browser is the one that draws the window.
const SLICE: Duration = Duration::from_millis(if cfg!(target_family = "wasm") { 8 } else { 20 });

/// How one run of a batch ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchRun {
    pub seed: u64,
    pub stop_reason: StopReason,
    /// The epoch or pass the run ended at.
    pub iteration: u32,
    pub best_conflicts: u32,
    pub elapsed: Duration,
}

impl BatchRun {
    pub const fn solved(&self) -> bool {
        matches!(self.stop_reason, StopReason::Solved)
    }
}

/// The seed of the run at `index` in a batch starting at `first`.
pub const fn seed_at(first: u64, index: usize) -> u64 {
    first.wrapping_add(index as u64)
}

/// How many runs of a batch of `count` go at once: one per core.
pub fn workers(count: usize) -> usize {
    thread::available_parallelism()
        .map_or(1, NonZeroUsize::get)
        .min(count)
}

/// The work of one batch, shared by its worker threads and the app that shows it.
pub struct Shared {
    config: RunConfig,
    count: usize,
    next: AtomicUsize,
    cancelled: AtomicBool,
    finished_workers: AtomicUsize,
    /// Epochs or passes taken so far, by finished and unfinished runs alike.
    steps: AtomicU64,
    finished: Mutex<Vec<BatchRun>>,
    failure: Mutex<Option<RunError>>,
}

impl Shared {
    /// A batch of `count` runs of `config`, from its seed on.
    pub const fn new(config: RunConfig, count: usize) -> Self {
        Self {
            config,
            count,
            next: AtomicUsize::new(0),
            cancelled: AtomicBool::new(false),
            finished_workers: AtomicUsize::new(0),
            steps: AtomicU64::new(0),
            finished: Mutex::new(Vec::new()),
            failure: Mutex::new(None),
        }
    }

    /// Runs the batch's runs one after another until none are left or it is
    /// cancelled. Several tasks can work on the same batch. Each gives up its thread
    /// after every slice, so a batch on every core does not hold up the live run.
    pub async fn work(&self) {
        loop {
            let index = self.next.fetch_add(1, Ordering::Relaxed);
            if index >= self.count || self.is_cancelled() {
                break;
            }
            let config = RunConfig {
                seed: seed_at(self.config.seed, index),
                ..self.config
            };
            match self.run_to_end(config).await {
                Ok(Some(run)) => lock(&self.finished).push(run),
                Ok(None) => break,
                Err(error) => {
                    *lock(&self.failure) = Some(error);
                    self.cancel();
                    break;
                }
            }
        }
        self.finished_workers.fetch_add(1, Ordering::Release);
    }

    /// Runs `config` to its end, or returns `None` once the batch is cancelled.
    async fn run_to_end(&self, config: RunConfig) -> Result<Option<BatchRun>, RunError> {
        let mut run = Run::start(config)?;
        loop {
            let before = run.sample_count();
            let running = run.step_for(SLICE);
            let taken = run.sample_count() - before;
            self.steps.fetch_add(taken as u64, Ordering::Relaxed);
            yield_now().await;
            if !running {
                break;
            }
            if self.is_cancelled() {
                return Ok(None);
            }
        }
        let progress = run.progress();
        Ok(progress.stop_reason.map(|stop_reason| BatchRun {
            seed: config.seed,
            stop_reason,
            iteration: progress.iteration,
            best_conflicts: progress.board.get_conflicts_sum(),
            elapsed: progress.elapsed,
        }))
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    /// Epochs or passes taken so far, which shows a long run is moving.
    pub fn steps(&self) -> u64 {
        self.steps.load(Ordering::Relaxed)
    }

    /// Whether `workers` threads have all stopped working.
    pub fn is_done(&self, workers: usize) -> bool {
        self.finished_workers.load(Ordering::Acquire) >= workers
    }

    /// The runs finished since the last call.
    pub fn take_finished(&self) -> Vec<BatchRun> {
        std::mem::take(&mut *lock(&self.finished))
    }

    /// The error that stopped the batch, if a run could not start.
    pub fn take_failure(&self) -> Option<RunError> {
        lock(&self.failure).take()
    }
}

/// Puts the current task back in its executor's queue, behind the work waiting there.
async fn yield_now() {
    let mut yielded = false;
    poll_fn(|cx| {
        if yielded {
            return Poll::Ready(());
        }
        yielded = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    })
    .await;
}

/// The lock's value; a worker that panicked while holding it left it consistent,
/// since each critical section is a single push or swap.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An inclusive range of epochs or passes and how many runs solved in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bin {
    pub first: u32,
    pub last: u32,
    pub count: u16,
}

/// A batch's results, as the command-line sweep summarises them.
#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub runs: usize,
    pub solved: usize,
    /// Over all runs.
    pub median_elapsed: Option<Duration>,
    /// Over the solved runs.
    pub median_solved_iteration: Option<f64>,
    pub solved_distribution: Vec<Bin>,
    /// Over all runs; zero for solved ones.
    pub median_best_conflicts: Option<f64>,
    pub fewest_best_conflicts: Option<u32>,
}

impl Summary {
    pub fn of(runs: &[BatchRun]) -> Self {
        let mut solved: Vec<_> = runs
            .iter()
            .filter(|run| run.solved())
            .map(|run| run.iteration)
            .collect();
        solved.sort_unstable();
        Self {
            runs: runs.len(),
            solved: solved.len(),
            median_elapsed: median(runs.iter().map(|run| run.elapsed.as_secs_f64()))
                .map(Duration::from_secs_f64),
            median_solved_iteration: middle(&solved),
            solved_distribution: distribution(&solved),
            median_best_conflicts: median(runs.iter().map(|run| f64::from(run.best_conflicts))),
            fewest_best_conflicts: runs.iter().map(|run| run.best_conflicts).min(),
        }
    }
}

/// At most five equal-width bins spanning the observed solve steps. Keep empty
/// intervals visible, and clip the last interval to the largest observation.
fn distribution(sorted: &[u32]) -> Vec<Bin> {
    let (Some(&first), Some(&last)) = (sorted.first(), sorted.last()) else {
        return Vec::new();
    };
    let width = (last - first) / 5 + 1;
    let mut bins: Vec<_> = (first..=last)
        .step_by(width as usize)
        .map(|start| Bin {
            first: start,
            last: start.saturating_add(width - 1).min(last),
            count: 0,
        })
        .collect();
    for &step in sorted {
        bins[((step - first) / width) as usize].count += 1;
    }
    bins
}

fn median(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut values: Vec<f64> = values.collect();
    values.sort_unstable_by(f64::total_cmp);
    middle(&values)
}

/// The middle value, or the mean of the two middle values; `None` for no values.
fn middle<T: Copy + Into<f64>>(sorted: &[T]) -> Option<f64> {
    let mid = sorted.len() / 2;
    match sorted.len() {
        0 => None,
        length if length % 2 == 1 => Some(sorted[mid].into()),
        _ => Some(f64::midpoint(sorted[mid - 1].into(), sorted[mid].into())),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        pin::pin,
        task::{Context, Waker},
    };

    use n_queens_problem::Solver;

    use super::*;

    /// Works on the batch to its end, and returns how often the worker yielded.
    fn work(shared: &Shared) -> usize {
        let mut worker = pin!(shared.work());
        let mut cx = Context::from_waker(Waker::noop());
        let mut yields = 0;
        while worker.as_mut().poll(&mut cx).is_pending() {
            yields += 1;
        }
        yields
    }

    fn run(seed: u64, stop_reason: StopReason, iteration: u32, best_conflicts: u32) -> BatchRun {
        BatchRun {
            seed,
            stop_reason,
            iteration,
            best_conflicts,
            elapsed: Duration::from_millis(u64::from(iteration)),
        }
    }

    #[test]
    fn median_takes_the_middle_or_the_mean_of_the_two_middles() {
        assert_eq!(median([].into_iter()), None);
        assert_eq!(median([3.0, 1.0, 2.0].into_iter()), Some(2.0));
        assert_eq!(median([4.0, 1.0, 3.0, 2.0].into_iter()), Some(2.5));
    }

    #[test]
    fn the_summary_counts_solved_runs_and_takes_medians_like_the_sweep() {
        let runs = [
            run(1, StopReason::Solved, 10, 0),
            run(2, StopReason::Solved, 30, 0),
            run(3, StopReason::EpochLimit, 100, 4),
        ];
        let summary = Summary::of(&runs);
        assert_eq!(summary.runs, 3);
        assert_eq!(summary.solved, 2);
        assert_eq!(summary.median_elapsed, Some(Duration::from_millis(30)));
        assert_eq!(summary.median_solved_iteration, Some(20.0));
        assert_eq!(summary.median_best_conflicts, Some(0.0));
        assert_eq!(summary.fewest_best_conflicts, Some(0));

        let empty = Summary::of(&[]);
        assert_eq!(empty.solved, 0);
        assert_eq!(empty.median_elapsed, None);
    }

    #[test]
    fn solve_bins_include_edges_and_gaps_but_not_unsuccessful_runs() {
        let runs = [
            run(1, StopReason::Solved, 9, 0),
            run(2, StopReason::Solved, 1, 0),
            run(3, StopReason::Solved, 2, 0),
            run(4, StopReason::Solved, 0, 0),
            run(5, StopReason::EpochLimit, 100, 4),
        ];
        let summary = Summary::of(&runs);
        assert_eq!(summary.median_solved_iteration, Some(1.5));
        assert_eq!(
            summary
                .solved_distribution
                .iter()
                .map(|bin| (bin.first, bin.last, bin.count))
                .collect::<Vec<_>>(),
            [(0, 1, 2), (2, 3, 1), (4, 5, 0), (6, 7, 0), (8, 9, 1)]
        );
        assert_eq!(Summary::of(&runs[4..]).solved_distribution, []);
    }

    #[test]
    fn a_single_solve_step_gets_one_bin_even_at_the_limit() {
        assert_eq!(
            distribution(&[u32::MAX, u32::MAX]),
            [Bin {
                first: u32::MAX,
                last: u32::MAX,
                count: 2,
            }]
        );
        let bins = distribution(&[0, u32::MAX]);
        assert_eq!(bins.last().unwrap().last, u32::MAX);
        assert_eq!(bins.last().unwrap().count, 1);
    }

    #[test]
    fn a_batch_runs_consecutive_seeds_each_as_a_single_run_would() {
        let config = RunConfig::new(Solver::MinConflicts, 16, 40);
        let shared = Shared::new(config, 4);
        assert!(work(&shared) >= 4, "even short runs give up their thread");
        assert!(shared.is_done(1));
        let mut runs = shared.take_finished();
        let steps: u64 = runs.iter().map(|run| u64::from(run.iteration)).sum();
        assert_eq!(shared.steps(), steps);
        runs.sort_by_key(|run| run.seed);
        assert_eq!(
            runs.iter().map(|run| run.seed).collect::<Vec<_>>(),
            [40, 41, 42, 43]
        );

        let single = Shared::new(RunConfig { seed: 42, ..config }, 1);
        work(&single);
        let alone = single.take_finished()[0];
        let in_batch = runs[2];
        assert_eq!(
            (alone.stop_reason, alone.iteration, alone.best_conflicts),
            (
                in_batch.stop_reason,
                in_batch.iteration,
                in_batch.best_conflicts
            ),
            "the same seed, the same run"
        );
    }

    #[test]
    fn a_cancelled_batch_starts_no_more_runs() {
        let shared = Shared::new(RunConfig::new(Solver::MinConflicts, 16, 1), 10);
        shared.cancel();
        work(&shared);
        assert_eq!(shared.take_finished(), Vec::new());
        assert!(shared.is_done(1));
    }

    #[test]
    fn a_run_that_cannot_start_stops_the_batch_with_its_error() {
        let mut config = RunConfig::new(Solver::Ga, 16, 1);
        config.ga.population = 0;
        let shared = Shared::new(config, 3);
        work(&shared);
        assert!(shared.take_failure().is_some());
        assert!(shared.is_cancelled());
        assert_eq!(shared.take_finished(), Vec::new());
    }
}
