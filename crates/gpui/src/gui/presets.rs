//! Named starting points that fill in the solver, board size, and every solver
//! setting at once, keeping the seed.

use super::widgets::board_size;
use n_queens_problem::{
    Solver,
    ga::{DEFAULT_BOARD_SIZE, SelectionStrategy},
    run::RunConfig,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Demo,
    Recommended,
    Hybrid,
    LargeBoard,
    MinConflicts,
    HugeBoard,
}

impl Preset {
    pub const ALL: [Self; 6] = [
        Self::Demo,
        Self::Recommended,
        Self::Hybrid,
        Self::LargeBoard,
        Self::MinConflicts,
        Self::HugeBoard,
    ];

    /// The preset's name, as its button shows it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Demo => "Quick demo",
            Self::Recommended => "Recommended",
            Self::Hybrid => "Local-search hybrid",
            Self::LargeBoard => "Large board",
            Self::MinConflicts | Self::HugeBoard => "Min-conflicts",
        }
    }

    /// The name and board size, as the list and the menu show it.
    pub fn label(self) -> String {
        format!("{} · {}", self.name(), board_size(self.config(0).size))
    }

    /// A short guide for choosing a starting point in the preset picker.
    pub const fn description(self) -> &'static str {
        match self {
            Self::Demo => "Try a small puzzle",
            Self::Recommended => "Explore the default algorithm",
            Self::Hybrid => "Help a stalled search finish",
            Self::LargeBoard => "Scale up the genetic algorithm",
            Self::MinConflicts => "Compare repair with genetic search",
            Self::HugeBoard => "Try the largest board",
        }
    }

    /// The preset's settings with `seed`.
    pub fn config(self, seed: u64) -> RunConfig {
        let mut config = RunConfig::new(Solver::Ga, DEFAULT_BOARD_SIZE, seed);
        let ga = &mut config.ga;
        match self {
            Self::Recommended => {}
            // Small and quick, so the first run finishes almost at once.
            Self::Demo => {
                config.size = 8;
                ga.population = 256;
                ga.max_epochs = 250;
                ga.mutation_rate = 0.12;
                ga.elite_ratio = 0.15;
                ga.offspring_ratio = 0.25;
                ga.selection_strategy = SelectionStrategy::Tournament;
                ga.tournament_size = 3;
                ga.local_search_rate = 0.05;
                ga.local_search_attempts = 8;
            }
            // Local search finishes boards that stall a few conflicts from a solution.
            Self::Hybrid => {
                ga.population = 4_000;
                ga.local_search_rate = 0.05;
            }
            // A small population with frequent local search beats the defaults on
            // large boards, where crossover dominates each epoch.
            Self::LargeBoard => {
                config.size = 100;
                ga.population = 100;
                ga.max_epochs = 50_000;
                ga.local_search_rate = 0.1;
                ga.local_search_attempts = 16;
            }
            Self::MinConflicts => {
                config.solver = Solver::MinConflicts;
                config.size = 100;
            }
            // The largest board. Min-conflicts solves it in milliseconds; the genetic
            // algorithm ran out of its 5,000 epochs on it with seed 1.
            Self::HugeBoard => {
                config.solver = Solver::MinConflicts;
                config.size = 5_000;
            }
        }
        config
    }

    /// The preset `config` matches exactly, if any.
    pub fn matching(config: &RunConfig) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|preset| preset.config(config.seed) == *config)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use n_queens_problem::{ga::StopReason, run::Run};

    use super::*;

    #[test]
    fn presets_keep_the_seed_and_are_recognized() {
        for preset in Preset::ALL {
            let config = preset.config(123);
            assert_eq!(config.seed, 123);
            assert_eq!(Preset::matching(&config), Some(preset), "{preset:?}");

            let mut custom = config;
            custom.size += 1;
            assert_eq!(Preset::matching(&custom), None, "{preset:?}");
        }
    }

    #[test]
    fn recommended_is_the_library_default() {
        assert_eq!(
            Preset::Recommended.config(7),
            RunConfig::new(Solver::Ga, DEFAULT_BOARD_SIZE, 7)
        );
    }

    #[test]
    fn every_preset_solves_its_board() {
        for preset in Preset::ALL {
            let mut run = Run::start(preset.config(42)).unwrap();
            while run.step_for(Duration::from_millis(50)) {}
            assert_eq!(
                run.progress().stop_reason,
                Some(StopReason::Solved),
                "{preset:?}"
            );
        }
    }
}
