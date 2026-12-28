//! One solver run behind a single interface, advanced in time-boxed slices.
//!
//! A GUI moves a [`Run`] to a worker thread, calls [`Run::step_for`] or
//! [`Run::step_up_to`] with a frame-sized budget, and draws the [`Progress`] it gets
//! back between slices. A paused run is simply one nobody is stepping.

use std::{error::Error, fmt, time::Duration};

use web_time::Instant;

use crate::{
    Solver,
    ga::{
        self, DEFAULT_ELITE_RATIO, DEFAULT_LOCAL_SEARCH_ATTEMPTS, DEFAULT_LOCAL_SEARCH_RATE,
        DEFAULT_MAX_EPOCHS, DEFAULT_MIN_DIVERSITY_RATIO, DEFAULT_MUTATION_RATE,
        DEFAULT_OFFSPRING_RATIO, DEFAULT_POPULATION_SIZE, DEFAULT_SELECTION_STRATEGY,
        DEFAULT_TOURNAMENT_SIZE, GaConfig, GaConfigError, GaRun, GeneticAlgorithm, RunOptions,
        SelectionStrategy, StopReason, chromosome::Chromosome,
    },
    min_conflicts::{MinConflictsConfig, MinConflictsConfigError, MinConflictsSearch, PassMetrics},
};

/// Repair passes the min-conflicts baseline may spend across all restarts.
pub const DEFAULT_MAX_PASSES: u32 = 1_000;

/// Everything a run needs. Only the settings of the chosen solver are used.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunConfig {
    /// The search algorithm to run.
    pub solver: Solver,
    /// Queens, rows and columns on the board. At least 1.
    pub size: u16,
    /// Starts the random generator. The same settings and seed repeat a run.
    pub seed: u64,
    /// The genetic algorithm's tuning, unused by min-conflicts.
    pub ga: GaSettings,
    /// Repair passes the min-conflicts baseline may spend across all restarts.
    pub max_passes: u32,
}

impl RunConfig {
    /// The most epochs or passes a run of this configuration may take.
    #[must_use]
    pub const fn iteration_limit(&self) -> u32 {
        match self.solver {
            Solver::Ga => self.ga.max_epochs,
            Solver::MinConflicts => self.max_passes,
        }
    }

    /// A configuration with the library's default solver settings.
    #[must_use]
    pub fn new(solver: Solver, size: u16, seed: u64) -> Self {
        Self {
            solver,
            size,
            seed,
            ga: GaSettings::default(),
            max_passes: DEFAULT_MAX_PASSES,
        }
    }
}

/// The genetic algorithm's tuning, which is [`GaConfig`] without the board size and seed.
///
/// [`GaConfig`] describes each setting and its range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GaSettings {
    /// Boards in the population: [`GaConfig::initial_population`].
    pub population: usize,
    /// Epochs to run before giving up: [`GaConfig::max_epoch_count`].
    pub max_epochs: u32,
    /// See [`GaConfig::mutation_rate`].
    pub mutation_rate: f32,
    /// See [`GaConfig::elite_ratio`].
    pub elite_ratio: f32,
    /// See [`GaConfig::offspring_ratio`].
    pub offspring_ratio: f32,
    /// See [`GaConfig::min_diversity_ratio`].
    pub min_diversity_ratio: f32,
    /// See [`GaConfig::selection_strategy`].
    pub selection_strategy: SelectionStrategy,
    /// See [`GaConfig::tournament_size`].
    pub tournament_size: usize,
    /// See [`GaConfig::local_search_rate`].
    pub local_search_rate: f32,
    /// See [`GaConfig::local_search_attempts`].
    pub local_search_attempts: usize,
}

impl Default for GaSettings {
    fn default() -> Self {
        Self {
            population: DEFAULT_POPULATION_SIZE,
            max_epochs: DEFAULT_MAX_EPOCHS,
            mutation_rate: DEFAULT_MUTATION_RATE,
            elite_ratio: DEFAULT_ELITE_RATIO,
            offspring_ratio: DEFAULT_OFFSPRING_RATIO,
            min_diversity_ratio: DEFAULT_MIN_DIVERSITY_RATIO,
            selection_strategy: DEFAULT_SELECTION_STRATEGY,
            tournament_size: DEFAULT_TOURNAMENT_SIZE,
            local_search_rate: DEFAULT_LOCAL_SEARCH_RATE,
            local_search_attempts: DEFAULT_LOCAL_SEARCH_ATTEMPTS,
        }
    }
}

impl GaSettings {
    /// Adds the board size and seed, without validating the result.
    #[must_use]
    pub const fn to_config(self, size: u16, seed: u64) -> GaConfig {
        GaConfig::new(size, self.population, self.max_epochs, seed)
            .with_mutation_rate(self.mutation_rate)
            .with_elite_ratio(self.elite_ratio)
            .with_offspring_ratio(self.offspring_ratio)
            .with_min_diversity_ratio(self.min_diversity_ratio)
            .with_selection_strategy(self.selection_strategy)
            .with_tournament_size(self.tournament_size)
            .with_local_search_rate(self.local_search_rate)
            .with_local_search_attempts(self.local_search_attempts)
    }
}

/// Why [`Run::start`] rejected a configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunError {
    /// The genetic algorithm rejected its settings.
    Ga(GaConfigError),
    /// Min-conflicts rejected its settings.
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
    /// The algorithm behind the run.
    pub solver: Solver,
    /// GA epochs or min-conflicts repair passes completed; zero is the starting board.
    pub iteration: u32,
    /// The most epochs or passes the run may take before it stops at its limit.
    pub iteration_limit: u32,
    /// GA soft restarts, or min-conflicts restarts from a new greedy board.
    pub restarts: u32,
    /// The best board found so far.
    pub board: Chromosome,
    /// The pairs of columns whose rows the latest min-conflicts pass swapped to reach
    /// `board`, in order.
    ///
    /// Empty if `board` came from an earlier pass or is a greedy start board, and for
    /// the genetic algorithm, whose best boards are bred rather than repaired.
    pub swaps: Vec<(u16, u16)>,
    /// `None` while the run can still make progress.
    pub stop_reason: Option<StopReason>,
    /// Time spent building and stepping the solver. Time while nobody steps it,
    /// such as while paused, is not counted.
    pub elapsed: Duration,
}

impl Progress {
    /// Whether the run has stopped, for any reason.
    #[must_use]
    pub const fn is_finished(&self) -> bool {
        self.stop_reason.is_some()
    }
}

/// One epoch or pass in a run's history, for charting how the search went.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// The epoch or pass; zero is the starting board.
    pub iteration: u32,
    /// Conflicts on the best board found so far.
    pub best_conflicts: u32,
    /// The average conflicts over the boards being searched: the GA's whole
    /// population, or min-conflicts' single board under repair.
    pub average_conflicts: f32,
    /// The share of distinct boards in the GA population; `None` for min-conflicts.
    pub diversity: Option<f32>,
    /// Whether the search restarted at this iteration.
    pub restarted: bool,
}

impl Sample {
    fn from_epoch(epoch: &ga::EpochMetrics) -> Self {
        Self {
            iteration: epoch.epoch(),
            best_conflicts: epoch.best_conflicts_sum(),
            average_conflicts: epoch.average_conflicts_sum(),
            diversity: Some(epoch.diversity_ratio()),
            restarted: epoch.last_restart_epoch() == Some(epoch.epoch()),
        }
    }

    #[allow(
        clippy::cast_precision_loss,
        reason = "Conflict counts are far below f32's exact-integer range."
    )]
    fn from_pass(pass: &PassMetrics) -> Self {
        Self {
            iteration: pass.pass(),
            best_conflicts: pass.best_conflicts_sum(),
            average_conflicts: pass.current_conflicts_sum() as f32,
            diversity: None,
            restarted: pass.pass() > 0 && pass.last_restart_pass() == Some(pass.pass()),
        }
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
    elapsed: Duration,
    /// Min-conflicts' history, which its search does not keep. The GA's history is
    /// read from its run metrics instead.
    passes: Vec<Sample>,
}

impl Run {
    /// Builds the solver and its starting board, which counts as iteration zero.
    ///
    /// # Errors
    /// Returns [`RunError`] if the solver rejects the configuration, for example a zero board size.
    pub fn start(config: RunConfig) -> Result<Self, RunError> {
        let started_at = Instant::now();
        let iteration_limit = config.iteration_limit();
        let search = match config.solver {
            Solver::Ga => {
                let ga_config = config
                    .ga
                    .to_config(config.size, config.seed)
                    .validated()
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
        let passes = match &search {
            Search::Ga(_) => Vec::new(),
            Search::MinConflicts(search) => vec![Sample::from_pass(&search.metrics())],
        };
        Ok(Self {
            solver: config.solver,
            search,
            iteration_limit,
            elapsed: started_at.elapsed(),
            passes,
        })
    }

    /// Runs one more epoch or pass and returns true, or returns false once the run has stopped.
    pub fn step(&mut self) -> bool {
        match &mut self.search {
            Search::Ga(state) => state.algorithm.step_run(&mut state.run),
            Search::MinConflicts(search) => {
                let stepped = search.step();
                if stepped {
                    self.passes.push(Sample::from_pass(&search.metrics()));
                }
                stepped
            }
        }
    }

    /// Steps until `budget` has elapsed or the run stops, and returns whether it can continue.
    ///
    /// Always takes at least one step, so a slow epoch cannot stall the run.
    pub fn step_for(&mut self, budget: Duration) -> bool {
        self.step_up_to(u32::MAX, budget);
        !self.is_finished()
    }

    /// Takes up to `max_steps` steps, stopping early once `budget` has elapsed or the
    /// run stops, and returns how many steps it took.
    ///
    /// Takes at least one step when `max_steps` allows, so a slow epoch cannot stall the run.
    pub fn step_up_to(&mut self, max_steps: u32, budget: Duration) -> u32 {
        self.step_with_improvements(max_steps, budget, |_| {})
    }

    /// Like [`Self::step_up_to`], reporting each new best board even when a
    /// single time slice spans many steps. The caller can read the starting
    /// board with [`Self::progress`] before the first step.
    pub fn step_with_improvements(
        &mut self,
        max_steps: u32,
        budget: Duration,
        mut improved: impl FnMut(&Self),
    ) -> u32 {
        let started_at = Instant::now();
        let mut taken = 0;
        let mut best = self.best_conflicts();
        while taken < max_steps && self.step() {
            taken += 1;
            let conflicts = self.best_conflicts();
            if conflicts < best {
                best = conflicts;
                improved(self);
            }
            if started_at.elapsed() >= budget {
                break;
            }
        }
        self.elapsed += started_at.elapsed();
        taken
    }

    fn best_conflicts(&self) -> u32 {
        match &self.search {
            Search::Ga(state) => state.algorithm.get_best_chromosome().get_conflicts_sum(),
            Search::MinConflicts(_) => self.passes.last().map_or(u32::MAX, |p| p.best_conflicts),
        }
    }

    /// Whether the run has stopped, for any reason.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        match &self.search {
            Search::Ga(state) => state.run.is_finished(),
            Search::MinConflicts(search) => search.stop_reason().is_some(),
        }
    }

    /// Stops the run as [`StopReason::Cancelled`]; a stopped run keeps its stop reason.
    pub fn cancel(&mut self) {
        match &mut self.search {
            Search::Ga(state) => state.run.cancel(),
            Search::MinConflicts(search) => search.cancel(),
        }
    }

    /// How many samples the run's history holds: one per epoch or pass, starting at zero.
    #[must_use]
    pub fn sample_count(&self) -> usize {
        match &self.search {
            Search::Ga(state) => state.run.metrics().epochs().len(),
            Search::MinConflicts(_) => self.passes.len(),
        }
    }

    /// The history from sample `start` on, so a caller can fetch only what is new.
    #[must_use]
    pub fn samples_since(&self, start: usize) -> Vec<Sample> {
        match &self.search {
            Search::Ga(state) => state
                .run
                .metrics()
                .epochs()
                .get(start..)
                .unwrap_or_default()
                .iter()
                .map(Sample::from_epoch)
                .collect(),
            Search::MinConflicts(_) => self.passes.get(start..).unwrap_or_default().to_vec(),
        }
    }

    /// Where the run stands now, with a copy of the best board.
    #[must_use]
    pub fn progress(&self) -> Progress {
        let (iteration, restarts, board, swaps, stop_reason) = match &self.search {
            Search::Ga(state) => {
                let latest = state.run.metrics().epochs().last();
                (
                    latest.map_or(0, ga::EpochMetrics::epoch),
                    latest.map_or(0, ga::EpochMetrics::restart_count),
                    state.algorithm.get_best_chromosome().clone(),
                    Vec::new(),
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
                    search.best_swaps().to_vec(),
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
            swaps,
            stop_reason,
            elapsed: self.elapsed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(solver: Solver, size: u16) -> RunConfig {
        RunConfig::new(solver, size, 42)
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
    fn step_up_to_respects_its_step_limit() {
        for solver in Solver::ALL {
            let mut run = Run::start(config(solver, 32)).unwrap();
            let before = run.progress().iteration;
            let taken = run.step_up_to(1, Duration::from_secs(1));
            let after = run.progress();
            assert!(taken <= 1, "{solver}");
            assert_eq!(after.iteration, before + taken, "{solver}");
            assert_eq!(run.step_up_to(0, Duration::from_secs(1)), 0, "{solver}");
        }
    }

    #[test]
    fn settings_reach_the_solver() {
        let mut ga = config(Solver::Ga, 32);
        ga.ga.max_epochs = 3;
        ga.ga.population = 10;
        let progress = run_to_end(ga);
        assert_eq!(progress.iteration_limit, 3);
        assert!(progress.iteration <= 3);

        let mut min_conflicts = config(Solver::MinConflicts, 32);
        min_conflicts.max_passes = 7;
        assert_eq!(run_to_end(min_conflicts).iteration_limit, 7);
    }

    #[test]
    fn default_ga_settings_match_the_library_defaults() {
        let expected = GaConfig::new(12, DEFAULT_POPULATION_SIZE, DEFAULT_MAX_EPOCHS, 7);
        let actual = GaSettings::default().to_config(12, 7);
        assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
    }

    #[test]
    fn history_has_one_sample_per_iteration() {
        for solver in Solver::ALL {
            let mut run = Run::start(config(solver, 24)).unwrap();
            assert_eq!(run.sample_count(), 1, "{solver}");
            while run.step_for(Duration::from_millis(5)) {}

            let progress = run.progress();
            let samples = run.samples_since(0);
            assert_eq!(samples.len(), run.sample_count(), "{solver}");
            assert_eq!(samples.len(), progress.iteration as usize + 1, "{solver}");
            for (index, sample) in samples.iter().enumerate() {
                assert_eq!(sample.iteration as usize, index, "{solver}");
                assert!(sample.average_conflicts >= 0.0, "{solver}");
                assert_eq!(sample.diversity.is_some(), solver == Solver::Ga, "{solver}");
            }
            let last = samples.last().unwrap();
            assert_eq!(last.best_conflicts, 0, "{solver}");
            assert_eq!(
                samples.iter().filter(|sample| sample.restarted).count(),
                progress.restarts as usize,
                "{solver}"
            );
            assert!(
                samples
                    .windows(2)
                    .all(|pair| pair[1].best_conflicts <= pair[0].best_conflicts),
                "{solver}: best conflicts never rise"
            );
        }
    }

    #[test]
    fn samples_since_returns_only_new_samples() {
        for solver in Solver::ALL {
            let mut run = Run::start(config(solver, 32)).unwrap();
            let mut fetched = run.samples_since(0);
            for _ in 0..5 {
                run.step_up_to(1, Duration::from_secs(1));
                fetched.extend(run.samples_since(fetched.len()));
            }
            assert_eq!(fetched, run.samples_since(0), "{solver}");
            assert!(run.samples_since(fetched.len() + 10).is_empty(), "{solver}");
        }
    }

    #[test]
    fn invalid_settings_are_rejected() {
        let mut ga = config(Solver::Ga, 8);
        ga.ga.mutation_rate = 1.5;
        assert!(matches!(
            Run::start(ga),
            Err(RunError::Ga(GaConfigError::InvalidMutationRate))
        ));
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
