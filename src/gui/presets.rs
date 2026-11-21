//! Named starting points that fill in the solver, board size, and every solver
//! setting at once, keeping the seed.

use n_queens_problem_gpui::{
    Solver,
    ga::{DEFAULT_BOARD_SIZE, SelectionStrategy},
    run::RunConfig,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Demo,
    Recommended,
    Hybrid,
    Classic,
    LargeBoard,
    MinConflicts,
}

impl Preset {
    pub const ALL: [Self; 6] = [
        Self::Demo,
        Self::Recommended,
        Self::Hybrid,
        Self::Classic,
        Self::LargeBoard,
        Self::MinConflicts,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Demo => "Quick demo · 8×8",
            Self::Recommended => "Recommended · 18×18",
            Self::Hybrid => "Local-search hybrid · 18×18",
            Self::Classic => "Classic GA · 18×18",
            Self::LargeBoard => "Large board · 100×100",
            Self::MinConflicts => "Min-conflicts · 100×100",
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
            // A large population with roulette selection and no local search, spelled
            // out so it stays the classic algorithm as the defaults move.
            Self::Classic => {
                ga.population = 40_000;
                ga.mutation_rate = 0.08;
                ga.offspring_ratio = 0.10;
                ga.selection_strategy = SelectionStrategy::Roulette;
                ga.local_search_rate = 0.0;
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

    use n_queens_problem_gpui::{ga::StopReason, run::Run};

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
