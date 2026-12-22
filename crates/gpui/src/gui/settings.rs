//! The solver settings the side panel can change, and how `−` and `+` step them.
//!
//! Counts step through presets and rates step in multiples of 5 %, so values stay
//! round and always valid for the solver. A typed value may lie anywhere in the
//! range the buttons cover.

use std::fmt::Display;

use n_queens_problem::{Solver, ga::SelectionStrategy, run::RunConfig};

use super::widgets::group_digits;

const POPULATIONS: &[usize] = &[10, 20, 50, 100, 200, 500, 1_000, 2_000, 5_000, 10_000];
const MAX_EPOCHS: &[u32] = &[
    10, 50, 100, 500, 1_000, 5_000, 10_000, 50_000, 100_000, 500_000,
];
const MAX_PASSES: &[u32] = &[10, 50, 100, 500, 1_000, 5_000, 10_000, 50_000];
const TOURNAMENT_SIZES: &[usize] = &[1, 2, 3, 4, 5, 6, 8, 10, 16];
const LOCAL_SEARCH_ATTEMPTS: &[usize] = &[1, 2, 4, 8, 16, 32, 64];
/// Rates step in hundredths, by this many.
const RATE_STEP: i32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Down,
    Up,
}

/// Groups in the Settings tab, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    General,
    Algorithm,
    Advanced,
    LocalSearch,
}

impl Section {
    pub const fn for_solver(solver: Solver) -> &'static [Self] {
        match solver {
            Solver::Ga => &[
                Self::General,
                Self::Algorithm,
                Self::Advanced,
                Self::LocalSearch,
            ],
            Solver::MinConflicts => &[Self::General, Self::Algorithm],
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Algorithm => "Algorithm",
            Self::Advanced => "Advanced",
            Self::LocalSearch => "Local search",
        }
    }
}

/// A numeric setting with `−` and `+` buttons. The GA's selection strategy is a
/// two-way choice instead, so the panel shows it separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Population,
    MaxEpochs,
    TournamentSize,
    MutationRate,
    EliteRatio,
    OffspringRatio,
    MinDiversityRatio,
    LocalSearchRate,
    LocalSearchAttempts,
    MaxPasses,
}

impl Setting {
    const GA: &[Self] = &[
        Self::Population,
        Self::MaxEpochs,
        Self::TournamentSize,
        Self::MutationRate,
        Self::EliteRatio,
        Self::OffspringRatio,
        Self::MinDiversityRatio,
        Self::LocalSearchRate,
        Self::LocalSearchAttempts,
    ];
    const MIN_CONFLICTS: &[Self] = &[Self::MaxPasses];

    /// The settings shown for the configured solver, in panel order.
    pub fn visible(config: &RunConfig) -> impl Iterator<Item = Self> {
        let all = match config.solver {
            Solver::Ga => Self::GA,
            Solver::MinConflicts => Self::MIN_CONFLICTS,
        };
        let tournament = config.ga.selection_strategy == SelectionStrategy::Tournament;
        all.iter()
            .copied()
            .filter(move |setting| *setting != Self::TournamentSize || tournament)
    }

    pub const fn section(self) -> Section {
        match self {
            Self::Population | Self::MaxEpochs | Self::TournamentSize | Self::MaxPasses => {
                Section::Algorithm
            }
            Self::MutationRate
            | Self::EliteRatio
            | Self::OffspringRatio
            | Self::MinDiversityRatio => Section::Advanced,
            Self::LocalSearchRate | Self::LocalSearchAttempts => Section::LocalSearch,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Population => "Population",
            Self::MaxEpochs => "Max epochs",
            Self::TournamentSize => "Tournament size",
            Self::MutationRate => "Mutation rate",
            Self::EliteRatio => "Elite ratio",
            Self::OffspringRatio => "Offspring ratio",
            Self::MinDiversityRatio => "Min diversity",
            Self::LocalSearchRate => "Local search rate",
            Self::LocalSearchAttempts => "Local search tries",
            Self::MaxPasses => "Max passes",
        }
    }

    pub fn value(self, config: &RunConfig) -> String {
        let ga = &config.ga;
        match self {
            Self::Population => group_digits(ga.population),
            Self::MaxEpochs => group_digits(ga.max_epochs),
            Self::TournamentSize => ga.tournament_size.to_string(),
            Self::MutationRate => percent(ga.mutation_rate),
            Self::EliteRatio => percent(ga.elite_ratio),
            Self::OffspringRatio => percent(ga.offspring_ratio),
            Self::MinDiversityRatio => percent(ga.min_diversity_ratio),
            Self::LocalSearchRate => percent(ga.local_search_rate),
            Self::LocalSearchAttempts => ga.local_search_attempts.to_string(),
            Self::MaxPasses => group_digits(config.max_passes),
        }
    }

    /// Whether the setting differs from the library default.
    pub fn is_changed(self, config: &RunConfig) -> bool {
        let mut restored = *config;
        self.restore(&mut restored);
        restored != *config
    }

    /// Restore just this field, including the exact default for fractional rates.
    pub fn restore(self, config: &mut RunConfig) {
        let defaults = RunConfig::new(config.solver, config.size, config.seed);
        let ga = &mut config.ga;
        match self {
            Self::Population => ga.population = defaults.ga.population,
            Self::MaxEpochs => ga.max_epochs = defaults.ga.max_epochs,
            Self::TournamentSize => ga.tournament_size = defaults.ga.tournament_size,
            Self::MutationRate => ga.mutation_rate = defaults.ga.mutation_rate,
            Self::EliteRatio => ga.elite_ratio = defaults.ga.elite_ratio,
            Self::OffspringRatio => ga.offspring_ratio = defaults.ga.offspring_ratio,
            Self::MinDiversityRatio => ga.min_diversity_ratio = defaults.ga.min_diversity_ratio,
            Self::LocalSearchRate => ga.local_search_rate = defaults.ga.local_search_rate,
            Self::LocalSearchAttempts => {
                ga.local_search_attempts = defaults.ga.local_search_attempts;
            }
            Self::MaxPasses => config.max_passes = defaults.max_passes,
        }
    }

    /// Moves the setting one notch and returns whether it changed.
    pub fn step(self, config: &mut RunConfig, direction: Direction) -> bool {
        let ga = &mut config.ga;
        match self {
            Self::Population => step_preset(&mut ga.population, POPULATIONS, direction),
            Self::MaxEpochs => step_preset(&mut ga.max_epochs, MAX_EPOCHS, direction),
            Self::TournamentSize => {
                step_preset(&mut ga.tournament_size, TOURNAMENT_SIZES, direction)
            }
            Self::MutationRate => step_rate(&mut ga.mutation_rate, direction),
            Self::EliteRatio => step_rate(&mut ga.elite_ratio, direction),
            Self::OffspringRatio => step_rate(&mut ga.offspring_ratio, direction),
            Self::MinDiversityRatio => step_rate(&mut ga.min_diversity_ratio, direction),
            Self::LocalSearchRate => step_rate(&mut ga.local_search_rate, direction),
            Self::LocalSearchAttempts => step_preset(
                &mut ga.local_search_attempts,
                LOCAL_SEARCH_ATTEMPTS,
                direction,
            ),
            Self::MaxPasses => step_preset(&mut config.max_passes, MAX_PASSES, direction),
        }
    }

    /// Whether [`Self::step`] would change the setting.
    pub fn can_step(self, config: &RunConfig, direction: Direction) -> bool {
        let mut copy = *config;
        self.step(&mut copy, direction)
    }

    /// The value as its field starts editing it: digits only, rates in whole percent.
    pub fn digits(self, config: &RunConfig) -> String {
        let ga = &config.ga;
        match self {
            Self::Population => ga.population.to_string(),
            Self::MaxEpochs => ga.max_epochs.to_string(),
            Self::TournamentSize => ga.tournament_size.to_string(),
            Self::MutationRate => to_hundredths(ga.mutation_rate).to_string(),
            Self::EliteRatio => to_hundredths(ga.elite_ratio).to_string(),
            Self::OffspringRatio => to_hundredths(ga.offspring_ratio).to_string(),
            Self::MinDiversityRatio => to_hundredths(ga.min_diversity_ratio).to_string(),
            Self::LocalSearchRate => to_hundredths(ga.local_search_rate).to_string(),
            Self::LocalSearchAttempts => ga.local_search_attempts.to_string(),
            Self::MaxPasses => config.max_passes.to_string(),
        }
    }

    /// Sets a typed `value`, in whole percent for rates, if it lies in [`Self::range`].
    /// Returns whether it was accepted.
    pub fn set(self, config: &mut RunConfig, value: u64) -> bool {
        let ga = &mut config.ga;
        match self {
            Self::Population => set_count(&mut ga.population, POPULATIONS, value),
            Self::MaxEpochs => set_count(&mut ga.max_epochs, MAX_EPOCHS, value),
            Self::TournamentSize => set_count(&mut ga.tournament_size, TOURNAMENT_SIZES, value),
            Self::MutationRate => set_rate(&mut ga.mutation_rate, value),
            Self::EliteRatio => set_rate(&mut ga.elite_ratio, value),
            Self::OffspringRatio => set_rate(&mut ga.offspring_ratio, value),
            Self::MinDiversityRatio => set_rate(&mut ga.min_diversity_ratio, value),
            Self::LocalSearchRate => set_rate(&mut ga.local_search_rate, value),
            Self::LocalSearchAttempts => {
                set_count(&mut ga.local_search_attempts, LOCAL_SEARCH_ATTEMPTS, value)
            }
            Self::MaxPasses => set_count(&mut config.max_passes, MAX_PASSES, value),
        }
    }

    /// The values the setting takes, which are the range its `−` and `+` buttons cover.
    pub fn range(self) -> String {
        match self {
            Self::Population => preset_range(POPULATIONS),
            Self::MaxEpochs => preset_range(MAX_EPOCHS),
            Self::TournamentSize => preset_range(TOURNAMENT_SIZES),
            Self::MutationRate
            | Self::EliteRatio
            | Self::OffspringRatio
            | Self::MinDiversityRatio
            | Self::LocalSearchRate => "0–100 %".to_owned(),
            Self::LocalSearchAttempts => preset_range(LOCAL_SEARCH_ATTEMPTS),
            Self::MaxPasses => preset_range(MAX_PASSES),
        }
    }
}

/// Moves to the nearest preset below or above the current value, which need not be a preset.
fn step_preset<T: Copy + PartialOrd>(value: &mut T, presets: &[T], direction: Direction) -> bool {
    let next = match direction {
        Direction::Down => presets.iter().rev().find(|preset| **preset < *value),
        Direction::Up => presets.iter().find(|preset| **preset > *value),
    };
    next.is_some_and(|next| {
        *value = *next;
        true
    })
}

/// Moves a rate to the next multiple of 5 % below or above it, within 0–100 %.
fn step_rate(rate: &mut f32, direction: Direction) -> bool {
    let hundredths = to_hundredths(*rate);
    let next = match direction {
        Direction::Down => (hundredths + RATE_STEP - 1) / RATE_STEP * RATE_STEP - RATE_STEP,
        Direction::Up => hundredths / RATE_STEP * RATE_STEP + RATE_STEP,
    }
    .clamp(0, 100);
    if next == hundredths {
        return false;
    }
    // Exact: next is an integer in 0..=100.
    #[allow(clippy::cast_precision_loss)]
    let next = next as f32 / 100.0;
    *rate = next;
    true
}

/// Sets a count to `value` if it lies between the lowest and highest preset.
fn set_count<T: Copy + PartialOrd + TryFrom<u64>>(
    count: &mut T,
    presets: &[T],
    value: u64,
) -> bool {
    let Ok(value) = T::try_from(value) else {
        return false;
    };
    let in_range = presets.first().is_some_and(|lowest| *lowest <= value)
        && presets.last().is_some_and(|highest| value <= *highest);
    if in_range {
        *count = value;
    }
    in_range
}

/// Sets a rate to `percent` hundredths, if that is at most 100 %.
fn set_rate(rate: &mut f32, percent: u64) -> bool {
    match u8::try_from(percent) {
        Ok(percent) if percent <= 100 => {
            *rate = f32::from(percent) / 100.0;
            true
        }
        _ => false,
    }
}

fn preset_range<T: Display>(presets: &[T]) -> String {
    match (presets.first(), presets.last()) {
        (Some(lowest), Some(highest)) => {
            format!("{}–{}", group_digits(lowest), group_digits(highest))
        }
        _ => String::new(),
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Rates are validated to 0.0..=1.0, so hundredths fit easily."
)]
fn to_hundredths(rate: f32) -> i32 {
    (rate * 100.0).round() as i32
}

fn percent(rate: f32) -> String {
    format!("{} %", to_hundredths(rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> RunConfig {
        RunConfig::new(Solver::Ga, 8, 1)
    }

    #[test]
    fn rates_step_to_multiples_of_five_percent() {
        let mut config = config();
        assert_eq!(Setting::MutationRate.value(&config), "16 %");

        assert!(Setting::MutationRate.step(&mut config, Direction::Up));
        assert_eq!(Setting::MutationRate.value(&config), "20 %");
        assert!(Setting::MutationRate.step(&mut config, Direction::Up));
        assert_eq!(Setting::MutationRate.value(&config), "25 %");

        let mut config = self::config();
        assert!(Setting::MutationRate.step(&mut config, Direction::Down));
        assert_eq!(Setting::MutationRate.value(&config), "15 %");
        assert!(Setting::MutationRate.step(&mut config, Direction::Down));
        assert_eq!(Setting::MutationRate.value(&config), "10 %");
    }

    #[test]
    fn rates_stop_at_zero_and_one_hundred_percent() {
        let mut config = config();
        config.ga.local_search_rate = 0.0;
        assert!(!Setting::LocalSearchRate.can_step(&config, Direction::Down));
        assert!(!Setting::LocalSearchRate.step(&mut config, Direction::Down));

        config.ga.local_search_rate = 0.97;
        assert!(Setting::LocalSearchRate.step(&mut config, Direction::Up));
        assert!((config.ga.local_search_rate - 1.0).abs() < f32::EPSILON);
        assert!(!Setting::LocalSearchRate.can_step(&config, Direction::Up));
    }

    #[test]
    fn counts_step_through_presets_from_any_value() {
        let mut config = config();
        assert!(Setting::Population.step(&mut config, Direction::Up));
        assert_eq!(config.ga.population, 1_000);

        config.ga.population = 750;
        assert!(Setting::Population.step(&mut config, Direction::Down));
        assert_eq!(config.ga.population, 500);

        config.ga.population = 10;
        assert!(!Setting::Population.can_step(&config, Direction::Down));
        config.ga.population = 10_000;
        assert!(!Setting::Population.can_step(&config, Direction::Up));
    }

    #[test]
    fn every_step_keeps_the_config_valid() {
        for direction in [Direction::Down, Direction::Up] {
            for setting in Setting::GA.iter().chain(Setting::MIN_CONFLICTS) {
                let mut config = config();
                while setting.step(&mut config, direction) {}
                config
                    .ga
                    .to_config(config.size, config.seed)
                    .validate()
                    .unwrap_or_else(|error| panic!("{setting:?} {direction:?}: {error}"));
                assert!(config.max_passes > 0);
            }
        }
    }

    #[test]
    fn only_the_selected_solvers_settings_are_visible() {
        let mut config = config();
        let ga: Vec<_> = Setting::visible(&config).collect();
        assert!(ga.contains(&Setting::TournamentSize));
        assert!(!ga.contains(&Setting::MaxPasses));

        config.ga.selection_strategy = SelectionStrategy::Roulette;
        assert!(!Setting::visible(&config).any(|setting| setting == Setting::TournamentSize));

        config.solver = Solver::MinConflicts;
        assert_eq!(
            Setting::visible(&config).collect::<Vec<_>>(),
            [Setting::MaxPasses]
        );
    }

    #[test]
    fn changed_settings_are_flagged() {
        let mut config = config();
        assert!(!Setting::Population.is_changed(&config));
        Setting::Population.step(&mut config, Direction::Up);
        assert!(Setting::Population.is_changed(&config));
    }

    #[test]
    fn typed_values_are_taken_within_the_buttons_range() {
        let mut config = config();
        assert!(Setting::Population.set(&mut config, 750));
        assert_eq!(config.ga.population, 750);
        assert!(!Setting::Population.set(&mut config, 9));
        assert!(!Setting::Population.set(&mut config, 10_001));
        assert_eq!(
            config.ga.population, 750,
            "a rejected value changes nothing"
        );
        assert_eq!(Setting::Population.range(), "10–10\u{202f}000");

        assert!(Setting::MutationRate.set(&mut config, 37));
        assert_eq!(Setting::MutationRate.value(&config), "37 %");
        assert_eq!(Setting::MutationRate.digits(&config), "37");
        assert!(!Setting::MutationRate.set(&mut config, 101));
        assert!(Setting::MutationRate.set(&mut config, 100));
    }

    #[test]
    fn every_typed_value_in_range_keeps_the_config_valid() {
        for setting in Setting::GA.iter().chain(Setting::MIN_CONFLICTS) {
            for value in [0, 1, 100, 10_000, 500_000] {
                let mut config = config();
                if setting.set(&mut config, value) {
                    config
                        .ga
                        .to_config(config.size, config.seed)
                        .validate()
                        .unwrap_or_else(|error| panic!("{setting:?} {value}: {error}"));
                    assert!(config.max_passes > 0);
                    assert_eq!(setting.digits(&config), value.to_string());
                }
            }
        }
    }
}
