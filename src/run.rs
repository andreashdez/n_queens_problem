//! One solver run behind a single interface, advanced in time-boxed slices.
//!
//! A GUI moves a [`Run`] to a worker thread, calls [`Run::step_for`] with a frame-sized
//! budget, and draws the [`Progress`] it gets back between slices.

use std::{
    error::Error,
    fmt,
    time::{Duration, Instant},
};

use crate::{
    Solver,
    ga::{
        self, DEFAULT_MAX_EPOCHS, DEFAULT_POPULATION_SIZE, GaConfig, GaConfigError, GaRun,
        GeneticAlgorithm, RunOptions, StopReason, chromosome::Chromosome,
    },
    min_conflicts::{MinConflictsConfig, MinConflictsConfigError, MinConflictsSearch},
};

/// Repair passes the min-conflicts baseline may spend across all restarts.
pub const DEFAULT_MAX_PASSES: u32 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunConfig {
    pub solver: Solver,
    pub size: u16,
    pub seed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunError {
    Ga(GaConfigError),
    MinConflicts(MinConflictsConfigError),
}

impl fmt::Display for RunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ga(error) => error.fmt(formatter),
            Self::MinConflicts(error) => error.fmt(formatter),
        }
    }
}

impl Error for RunError {}

/// What a run looks like between slices.
#[derive(Debug, Clone)]
pub struct Progress {
    pub solver: Solver,
    /// GA epochs or min-conflicts repair passes completed; zero is the starting board.
    pub iteration: u32,
    /// The most epochs or passes the run may take before it stops at its limit.
    pub iteration_limit: u32,
    /// GA soft restarts, or min-conflicts restarts from a new greedy board.
    pub restarts: u32,
    /// The best board found so far.
    pub board: Chromosome,
    /// `None` while the run can still make progress.
    pub stop_reason: Option<StopReason>,
    pub elapsed: Duration,
}

impl Progress {
    #[must_use]
    pub const fn is_finished(&self) -> bool {
        self.stop_reason.is_some()
    }
}

// Both variants are boxed so moving a run between threads copies only a pointer.
enum Search {
    Ga(Box<GaSearch>),
    MinConflicts(Box<MinConflictsSearch>),
}

struct GaSearch {
    algorithm: GeneticAlgorithm,
    run: GaRun,
}

/// A solver run in progress. It is `Send`, so it can be stepped on a worker thread.
pub struct Run {
    solver: Solver,
    search: Search,
    iteration_limit: u32,
    started_at: Instant,
}

impl Run {
    /// Builds the solver and its starting board, which counts as iteration zero.
    ///
    /// # Errors
    /// Returns [`RunError`] if the solver rejects the configuration, for example a zero board size.
    pub fn start(config: RunConfig) -> Result<Self, RunError> {
        let started_at = Instant::now();
        let iteration_limit = match config.solver {
            Solver::Ga => DEFAULT_MAX_EPOCHS,
            Solver::MinConflicts => DEFAULT_MAX_PASSES,
        };
        let search = match config.solver {
            Solver::Ga => {
                let ga_config = GaConfig::try_new(
                    config.size,
                    DEFAULT_POPULATION_SIZE,
                    iteration_limit,
                    config.seed,
                )
                .map_err(RunError::Ga)?;
                let mut algorithm = ga::build_genetic_algorithm(ga_config).map_err(RunError::Ga)?;
                let run = algorithm.start_run(RunOptions::default());
                Search::Ga(Box::new(GaSearch { algorithm, run }))
            }
            Solver::MinConflicts => Search::MinConflicts(Box::new(
                MinConflictsSearch::new(MinConflictsConfig::new(
                    config.size,
                    iteration_limit,
                    config.seed,
                ))
                .map_err(RunError::MinConflicts)?,
            )),
        };
        Ok(Self {
            solver: config.solver,
            search,
            iteration_limit,
            started_at,
        })
    }

    /// Runs one more epoch or pass and returns true, or returns false once the run has stopped.
    pub fn step(&mut self) -> bool {
        match &mut self.search {
            Search::Ga(state) => state.algorithm.step_run(&mut state.run),
            Search::MinConflicts(search) => search.step(),
        }
    }

    /// Steps until `budget` has elapsed or the run stops, and returns whether it can continue.
    ///
    /// Always takes at least one step, so a slow epoch cannot stall the run.
    pub fn step_for(&mut self, budget: Duration) -> bool {
        let deadline = Instant::now() + budget;
        while self.step() {
            if Instant::now() >= deadline {
                return true;
            }
        }
        false
    }

    /// Stops the run as [`StopReason::Cancelled`]; a stopped run keeps its stop reason.
    pub fn cancel(&mut self) {
        match &mut self.search {
            Search::Ga(state) => state.run.cancel(),
            Search::MinConflicts(search) => search.cancel(),
        }
    }

    #[must_use]
    pub fn progress(&self) -> Progress {
        let (iteration, restarts, board, stop_reason) = match &self.search {
            Search::Ga(state) => {
                let latest = state.run.metrics().epochs().last();
                (
                    latest.map_or(0, ga::EpochMetrics::epoch),
                    latest.map_or(0, ga::EpochMetrics::restart_count),
                    state.algorithm.get_best_chromosome().clone(),
                    state
                        .run
                        .is_finished()
                        .then(|| state.run.metrics().stop_reason()),
                )
            }
            Search::MinConflicts(search) => {
                let metrics = search.metrics();
                (
                    metrics.pass(),
                    metrics.restarts(),
                    Chromosome::new_unchecked(search.best_rows().to_vec()),
                    search.stop_reason(),
                )
            }
        };
        Progress {
            solver: self.solver,
            iteration,
            iteration_limit: self.iteration_limit,
            restarts,
            board,
            stop_reason,
            elapsed: self.started_at.elapsed(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn config(solver: Solver, size: u16) -> RunConfig {
        RunConfig {
            solver,
            size,
            seed: 42,
        }
    }

    fn run_to_end(config: RunConfig) -> Progress {
        let mut run = Run::start(config).unwrap();
        while run.step_for(Duration::from_millis(5)) {}
        run.progress()
    }

    #[test]
    fn run_can_move_to_a_worker_thread() {
        const fn assert_send<T: Send + 'static>() {}
        assert_send::<Run>();
        assert_send::<Progress>();
    }

    #[test]
    fn both_solvers_solve_an_eight_queens_board() {
        for solver in Solver::ALL {
            let progress = run_to_end(config(solver, 8));
            assert_eq!(progress.solver, solver);
            assert_eq!(progress.stop_reason, Some(StopReason::Solved), "{solver}");
            assert_eq!(progress.board.get_conflicts_sum(), 0, "{solver}");
            assert_eq!(progress.board.get_positions().len(), 8);
            assert!(progress.iteration <= progress.iteration_limit);
        }
    }

    #[test]
    fn slicing_does_not_change_the_result() {
        for solver in Solver::ALL {
            let sliced = run_to_end(config(solver, 16));
            let mut stepped = Run::start(config(solver, 16)).unwrap();
            while stepped.step() {}
            let stepped = stepped.progress();
            assert_eq!(sliced.iteration, stepped.iteration, "{solver}");
            assert_eq!(
                sliced.board.get_positions(),
                stepped.board.get_positions(),
                "{solver}"
            );
        }
    }

    #[test]
    fn cancel_stops_a_run_that_has_not_finished() {
        for solver in Solver::ALL {
            let mut run = Run::start(config(solver, 32)).unwrap();
            if run.progress().is_finished() {
                continue;
            }
            run.cancel();
            assert!(!run.step());
            assert_eq!(run.progress().stop_reason, Some(StopReason::Cancelled));
        }
    }

    #[test]
    fn unsolvable_sizes_stop_on_the_first_step() {
        for solver in Solver::ALL {
            let progress = run_to_end(config(solver, 3));
            assert_eq!(
                progress.stop_reason,
                Some(StopReason::Unsolvable),
                "{solver}"
            );
        }
    }

    #[test]
    fn progress_reports_each_solvers_iteration_limit() {
        let limit = |solver| {
            Run::start(config(solver, 8))
                .unwrap()
                .progress()
                .iteration_limit
        };
        assert_eq!(limit(Solver::Ga), DEFAULT_MAX_EPOCHS);
        assert_eq!(limit(Solver::MinConflicts), DEFAULT_MAX_PASSES);
    }

    #[test]
    fn invalid_configs_are_rejected() {
        assert!(matches!(
            Run::start(config(Solver::Ga, 0)),
            Err(RunError::Ga(GaConfigError::BoardSizeZero))
        ));
        assert!(matches!(
            Run::start(config(Solver::MinConflicts, 0)),
            Err(RunError::MinConflicts(
                MinConflictsConfigError::BoardSizeZero
            ))
        ));
    }
}
