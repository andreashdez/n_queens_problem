//! Solver configuration: shipped defaults, validation, and the selection strategy.

use std::{error::Error, fmt};

// The defaults live in the library rather than in the apps so the GUI, the CLI, the
// parameter sweep, and library users share one set.
//
// They are a small population with high turnover. Measured on 2026-09-14 across board
// sizes 8 to 100: 50 of 50 seeds solved at every size, matching the previous
// 40,000/roulette defaults, while running 32x to 67x faster. See `benchmarks/README.md`
// at the workspace root for the sweeps behind each value.

/// The board size the apps start with.
pub const DEFAULT_BOARD_SIZE: u16 = 18;
/// Default for [`GaConfig::initial_population`].
pub const DEFAULT_POPULATION_SIZE: usize = 500;
/// Default for [`GaConfig::max_epoch_count`].
pub const DEFAULT_MAX_EPOCHS: u32 = 5_000;
/// Default for [`GaConfig::mutation_rate`].
///
/// Deliberately not the fastest value measured. The rate climbs while the search is
/// stuck, up to a ceiling of 0.6, and a higher base would hit that ceiling at once.
pub const DEFAULT_MUTATION_RATE: f32 = 0.16;
/// Default for [`GaConfig::elite_ratio`].
pub const DEFAULT_ELITE_RATIO: f32 = 0.10;
/// Default for [`GaConfig::offspring_ratio`].
pub const DEFAULT_OFFSPRING_RATIO: f32 = 0.50;
/// Default for [`GaConfig::min_diversity_ratio`].
pub const DEFAULT_MIN_DIVERSITY_RATIO: f32 = 0.10;
/// Default for [`GaConfig::selection_strategy`].
pub const DEFAULT_SELECTION_STRATEGY: SelectionStrategy = SelectionStrategy::Tournament;
/// Default for [`GaConfig::tournament_size`].
pub const DEFAULT_TOURNAMENT_SIZE: usize = 3;
/// Default for [`GaConfig::local_search_rate`], which turns local search off.
pub const DEFAULT_LOCAL_SEARCH_RATE: f32 = 0.0;
/// Default for [`GaConfig::local_search_attempts`].
pub const DEFAULT_LOCAL_SEARCH_ATTEMPTS: usize = 8;

/// How crossover picks each parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionStrategy {
    /// Any board ahead of the worst can win, with odds that grow with the cube of its lead.
    Roulette,
    /// The best of [`GaConfig::tournament_size`] boards drawn at random.
    Tournament,
}

impl SelectionStrategy {
    /// Every strategy.
    pub const ALL: [Self; 2] = [Self::Roulette, Self::Tournament];
}

impl fmt::Display for SelectionStrategy {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Roulette => formatter.write_str("roulette"),
            Self::Tournament => formatter.write_str("tournament"),
        }
    }
}

/// Settings for a genetic algorithm run.
///
/// Ratios and rates go from 0 to 1. [`Self::new`] fills in the defaults for everything
/// but the size, population, epoch limit and seed.
#[derive(Debug, Clone, Copy)]
pub struct GaConfig {
    /// Queens, rows and columns on the board. At least 1.
    pub size: u16,
    /// Boards in the starting population, and after every epoch. At least 1.
    pub initial_population: usize,
    /// Epochs to run before giving up. At least 1.
    ///
    /// Also sets how long the best board may go without improving before a soft
    /// restart: a twentieth of this, between 50 and 500 epochs.
    pub max_epoch_count: u32,
    /// Starts the random generator. The same settings and seed repeat a run.
    pub seed: u64,
    /// Chance that a board outside the elites has two random columns swapped each epoch.
    ///
    /// Rises to as much as four times this value while the search is stuck, but not
    /// above 0.6 unless this value is already higher.
    pub mutation_rate: f32,
    /// Share of the population protected as the best boards of an epoch.
    ///
    /// Elites skip mutation and always survive. The share falls to a quarter of this
    /// value while the search is stuck, but not below 0.01 unless this value is.
    pub elite_ratio: f32,
    /// Children bred each epoch, as a share of the population.
    ///
    /// Any value above zero breeds at least one; zero turns crossover off.
    pub offspring_ratio: f32,
    /// Share of the population that must be distinct boards.
    ///
    /// Below it, random boards replace the worst ones, but never the elites. Zero
    /// turns this off.
    pub min_diversity_ratio: f32,
    /// How crossover picks each parent.
    pub selection_strategy: SelectionStrategy,
    /// Boards drawn for each parent under [`SelectionStrategy::Tournament`]. At least 1.
    ///
    /// Larger values favor the best boards more. At the size of the population or
    /// above, the best board is always picked.
    pub tournament_size: usize,
    /// Share of the boards outside the elites that local search tries to improve each
    /// epoch. Zero turns it off.
    pub local_search_rate: f32,
    /// Random swaps that local search tries on each board, keeping those that remove
    /// conflicts. Zero turns it off.
    pub local_search_attempts: usize,
}

/// Why [`GaConfig::validate`] rejected a configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GaConfigError {
    /// [`GaConfig::size`] is zero.
    BoardSizeZero,
    /// [`GaConfig::initial_population`] is zero.
    InitialPopulationZero,
    /// [`GaConfig::max_epoch_count`] is zero.
    MaxEpochCountZero,
    /// [`GaConfig::mutation_rate`] is not between 0 and 1.
    InvalidMutationRate,
    /// [`GaConfig::elite_ratio`] is not between 0 and 1.
    InvalidEliteRatio,
    /// [`GaConfig::offspring_ratio`] is not between 0 and 1.
    InvalidOffspringRatio,
    /// [`GaConfig::min_diversity_ratio`] is not between 0 and 1.
    InvalidMinDiversityRatio,
    /// [`GaConfig::local_search_rate`] is not between 0 and 1.
    InvalidLocalSearchRate,
    /// [`GaConfig::tournament_size`] is zero.
    TournamentSizeZero,
}

impl fmt::Display for GaConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BoardSizeZero => formatter.write_str("board size must be greater than 0"),
            Self::InitialPopulationZero => {
                formatter.write_str("initial population must be greater than 0")
            }
            Self::MaxEpochCountZero => {
                formatter.write_str("max epoch count must be greater than 0")
            }
            Self::InvalidMutationRate => {
                formatter.write_str("mutation rate must be finite and between 0.0 and 1.0")
            }
            Self::InvalidEliteRatio => {
                formatter.write_str("elite ratio must be finite and between 0.0 and 1.0")
            }
            Self::InvalidOffspringRatio => {
                formatter.write_str("offspring ratio must be finite and between 0.0 and 1.0")
            }
            Self::InvalidMinDiversityRatio => formatter
                .write_str("minimum diversity ratio must be finite and between 0.0 and 1.0"),
            Self::InvalidLocalSearchRate => {
                formatter.write_str("local search rate must be finite and between 0.0 and 1.0")
            }
            Self::TournamentSizeZero => {
                formatter.write_str("tournament size must be greater than 0")
            }
        }
    }
}

impl Error for GaConfigError {}

impl GaConfig {
    /// Creates a configuration with default tuning, without validating it.
    #[must_use]
    pub const fn new(
        size: u16,
        initial_population: usize,
        max_epoch_count: u32,
        seed: u64,
    ) -> Self {
        Self {
            size,
            initial_population,
            max_epoch_count,
            seed,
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

    /// Creates a configuration and validates its defaults and dimensions.
    ///
    /// # Errors
    /// Returns [`GaConfigError`] if the board size, population, or epoch budget is zero.
    pub fn try_new(
        size: u16,
        initial_population: usize,
        max_epoch_count: u32,
        seed: u64,
    ) -> Result<Self, GaConfigError> {
        Self::new(size, initial_population, max_epoch_count, seed).validated()
    }

    /// Sets [`Self::mutation_rate`].
    #[must_use]
    pub const fn with_mutation_rate(mut self, mutation_rate: f32) -> Self {
        self.mutation_rate = mutation_rate;
        self
    }

    /// Sets [`Self::elite_ratio`].
    #[must_use]
    pub const fn with_elite_ratio(mut self, elite_ratio: f32) -> Self {
        self.elite_ratio = elite_ratio;
        self
    }

    /// Sets [`Self::offspring_ratio`].
    #[must_use]
    pub const fn with_offspring_ratio(mut self, offspring_ratio: f32) -> Self {
        self.offspring_ratio = offspring_ratio;
        self
    }

    /// Sets [`Self::min_diversity_ratio`].
    #[must_use]
    pub const fn with_min_diversity_ratio(mut self, min_diversity_ratio: f32) -> Self {
        self.min_diversity_ratio = min_diversity_ratio;
        self
    }

    /// Sets [`Self::selection_strategy`].
    #[must_use]
    pub const fn with_selection_strategy(mut self, selection_strategy: SelectionStrategy) -> Self {
        self.selection_strategy = selection_strategy;
        self
    }

    /// Sets [`Self::tournament_size`].
    #[must_use]
    pub const fn with_tournament_size(mut self, tournament_size: usize) -> Self {
        self.tournament_size = tournament_size;
        self
    }

    /// Sets [`Self::local_search_rate`].
    #[must_use]
    pub const fn with_local_search_rate(mut self, local_search_rate: f32) -> Self {
        self.local_search_rate = local_search_rate;
        self
    }

    /// Sets [`Self::local_search_attempts`].
    #[must_use]
    pub const fn with_local_search_attempts(mut self, local_search_attempts: usize) -> Self {
        self.local_search_attempts = local_search_attempts;
        self
    }

    /// Validates and returns this configuration.
    ///
    /// # Errors
    /// Returns the same validation errors as [`Self::validate`].
    pub fn validated(self) -> Result<Self, GaConfigError> {
        self.validate()?;
        Ok(self)
    }

    /// Checks dimensions, budgets, rates, and selection settings.
    ///
    /// # Errors
    /// Returns [`GaConfigError`] for zero dimensions or budgets, non-finite rates,
    /// rates outside `0..=1`, or a zero tournament size.
    pub fn validate(&self) -> Result<(), GaConfigError> {
        if self.size == 0 {
            return Err(GaConfigError::BoardSizeZero);
        }

        if self.initial_population == 0 {
            return Err(GaConfigError::InitialPopulationZero);
        }

        if self.max_epoch_count == 0 {
            return Err(GaConfigError::MaxEpochCountZero);
        }

        if !is_unit_interval(self.mutation_rate) {
            return Err(GaConfigError::InvalidMutationRate);
        }

        if !is_unit_interval(self.elite_ratio) {
            return Err(GaConfigError::InvalidEliteRatio);
        }

        if !is_unit_interval(self.offspring_ratio) {
            return Err(GaConfigError::InvalidOffspringRatio);
        }

        if !is_unit_interval(self.min_diversity_ratio) {
            return Err(GaConfigError::InvalidMinDiversityRatio);
        }

        if !is_unit_interval(self.local_search_rate) {
            return Err(GaConfigError::InvalidLocalSearchRate);
        }

        if self.tournament_size == 0 {
            return Err(GaConfigError::TournamentSizeZero);
        }

        Ok(())
    }
}

fn is_unit_interval(value: f32) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

#[cfg(test)]
#[allow(
    clippy::float_cmp,
    reason = "Tests assert exact copied rates, seeded results, and fitness endpoints; approximate metrics use tolerances."
)]
mod tests {
    use super::*;

    #[test]
    fn test_config_validation_accepts_valid_config() {
        let config = GaConfig::try_new(8, 32, 100, 42)
            .expect("valid default config should pass validation")
            .with_mutation_rate(0.25)
            .with_elite_ratio(0.20)
            .with_offspring_ratio(0.50)
            .with_min_diversity_ratio(0.15)
            .with_selection_strategy(SelectionStrategy::Tournament)
            .with_tournament_size(5)
            .with_local_search_rate(0.25)
            .with_local_search_attempts(12)
            .validated()
            .expect("valid customized config should pass validation");

        assert_eq!(config.size, 8);
        assert_eq!(config.initial_population, 32);
        assert_eq!(config.max_epoch_count, 100);
        assert_eq!(config.min_diversity_ratio, 0.15);
        assert_eq!(config.selection_strategy, SelectionStrategy::Tournament);
        assert_eq!(config.tournament_size, 5);
        assert_eq!(config.local_search_rate, 0.25);
        assert_eq!(config.local_search_attempts, 12);
    }

    #[test]
    fn test_config_validation_rejects_invalid_config() {
        assert_eq!(
            GaConfig::new(0, 32, 100, 42).validate(),
            Err(GaConfigError::BoardSizeZero)
        );
        assert_eq!(
            GaConfig::new(8, 0, 100, 42).validate(),
            Err(GaConfigError::InitialPopulationZero)
        );
        assert_eq!(
            GaConfig::new(8, 32, 0, 42).validate(),
            Err(GaConfigError::MaxEpochCountZero)
        );
        assert_eq!(
            GaConfig::new(8, 32, 100, 42)
                .with_mutation_rate(f32::NAN)
                .validate(),
            Err(GaConfigError::InvalidMutationRate)
        );
        assert_eq!(
            GaConfig::new(8, 32, 100, 42)
                .with_elite_ratio(1.1)
                .validate(),
            Err(GaConfigError::InvalidEliteRatio)
        );
        assert_eq!(
            GaConfig::new(8, 32, 100, 42)
                .with_offspring_ratio(-0.1)
                .validate(),
            Err(GaConfigError::InvalidOffspringRatio)
        );
        assert_eq!(
            GaConfig::new(8, 32, 100, 42)
                .with_min_diversity_ratio(1.1)
                .validate(),
            Err(GaConfigError::InvalidMinDiversityRatio)
        );
        assert_eq!(
            GaConfig::new(8, 32, 100, 42)
                .with_local_search_rate(f32::INFINITY)
                .validate(),
            Err(GaConfigError::InvalidLocalSearchRate)
        );
        assert_eq!(
            GaConfig::new(8, 32, 100, 42)
                .with_tournament_size(0)
                .validate(),
            Err(GaConfigError::TournamentSizeZero)
        );
    }
}
