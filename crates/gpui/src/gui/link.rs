//! Links that open the browser app with a run's settings.
//!
//! Their parameters are the command line's options, so
//! `?solver=min-conflicts&size=8&seed=138` is what
//! `--solver min-conflicts --size 8 --seed 138` runs.

use n_queens_problem::run::RunConfig;

use super::export;

/// Where links from the desktop app lead.
const WEB_APP: &str = "https://andreashdez.com/n_queens_problem/";

/// A link that opens `config`. It spells out every setting, so it still means the same
/// run if a default changes.
pub fn to_run(config: &RunConfig) -> String {
    #[cfg(target_family = "wasm")]
    let address = crate::web::address();
    #[cfg(not(target_family = "wasm"))]
    let address: Option<String> = None;
    // A copy of the app on another host links to itself.
    let page = address
        .as_deref()
        .and_then(|address| address.split(['?', '#']).next())
        .unwrap_or(WEB_APP);
    let query: Vec<String> = export::options(config)
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    format!("{page}?{}", query.join("&"))
}

/// Only a browser opens links.
#[cfg(any(test, target_family = "wasm"))]
pub use reading::parse;

#[cfg(any(test, target_family = "wasm"))]
mod reading {
    use std::ops::RangeInclusive;

    use n_queens_problem::{ga::SelectionStrategy, run::RunConfig};

    use crate::gui::{presets::Preset, settings::Setting, store::DEFAULT_SEED};

    /// The run that `address` links to, if its query names one.
    ///
    /// What it leaves out takes the default, not the reader's own setting, so a link
    /// means the same run to everyone. Anyone can write a link, so a value that the
    /// app's own fields would refuse is ignored.
    pub fn parse(address: &str, sizes: &RangeInclusive<u16>) -> Option<RunConfig> {
        let (_, query) = address.split('#').next()?.split_once('?')?;
        let options = || query.split('&').filter_map(|option| option.split_once('='));

        let mut config = Preset::Recommended.config(DEFAULT_SEED);
        // First, because `epochs` limits the passes of min-conflicts.
        let solver = options()
            .filter(|(name, _)| *name == "solver")
            .find_map(|(_, value)| value.parse().ok());
        if let Some(solver) = solver {
            config.solver = solver;
        }
        let mut found = solver.is_some();
        for (name, value) in options() {
            found |= apply(&mut config, name, value, sizes);
        }
        found.then_some(config)
    }

    /// Sets one option, and returns whether it was a known one with a valid value.
    fn apply(config: &mut RunConfig, name: &str, value: &str, sizes: &RangeInclusive<u16>) -> bool {
        let ga = &mut config.ga;
        let count = match name {
            "size" => {
                let size = value.parse().ok().filter(|size| sizes.contains(size));
                return replace(&mut config.size, size);
            }
            "seed" => return replace(&mut config.seed, value.parse().ok()),
            "selection" => {
                let named = |strategy: &SelectionStrategy| strategy.to_string() == value;
                let strategy = SelectionStrategy::ALL.into_iter().find(named);
                return replace(&mut ga.selection_strategy, strategy);
            }
            "mutation-rate" => return replace(&mut ga.mutation_rate, rate(value)),
            "elite-ratio" => return replace(&mut ga.elite_ratio, rate(value)),
            "offspring-ratio" => return replace(&mut ga.offspring_ratio, rate(value)),
            "min-diversity-ratio" => return replace(&mut ga.min_diversity_ratio, rate(value)),
            "local-search-rate" => return replace(&mut ga.local_search_rate, rate(value)),
            "local-search-attempts" => Setting::LocalSearchAttempts,
            "tournament-size" => Setting::TournamentSize,
            "population" => Setting::Population,
            "epochs" => match config.solver {
                n_queens_problem::Solver::Ga => Setting::MaxEpochs,
                n_queens_problem::Solver::MinConflicts => Setting::MaxPasses,
            },
            _ => return false,
        };
        value.parse().is_ok_and(|value| count.set(config, value))
    }

    fn replace<T>(setting: &mut T, value: Option<T>) -> bool {
        value.map(|value| *setting = value).is_some()
    }

    fn rate(value: &str) -> Option<f32> {
        value.parse().ok().filter(|rate| (0.0..=1.0).contains(rate))
    }
}

#[cfg(test)]
mod tests {
    use n_queens_problem::{Solver, ga::SelectionStrategy};

    use super::*;
    use crate::gui::{presets::Preset, store::DEFAULT_SEED};

    fn open(query: &str) -> Option<RunConfig> {
        parse(&format!("https://example.com/app/{query}"), &(4..=5_000))
    }

    #[test]
    fn a_copied_link_opens_the_same_run() {
        for preset in Preset::ALL {
            let config = preset.config(u64::MAX);
            let link = to_run(&config);
            assert!(link.starts_with(WEB_APP), "{link}");
            assert_eq!(parse(&link, &(4..=5_000)), Some(config), "{link}");
        }

        let mut config = Preset::Hybrid.config(7);
        config.ga.selection_strategy = SelectionStrategy::Roulette;
        config.ga.tournament_size = 5;
        config.ga.mutation_rate = 0.125;
        config.ga.max_epochs = 777;
        assert_eq!(parse(&to_run(&config), &(4..=5_000)), Some(config));

        let mut config = Preset::MinConflicts.config(7);
        config.max_passes = 50;
        assert_eq!(parse(&to_run(&config), &(4..=5_000)), Some(config));
    }

    #[test]
    fn a_short_link_takes_the_defaults_for_the_rest() {
        let config = open("?epochs=50&seed=138&size=8&solver=min-conflicts#top").unwrap();
        let mut expected = RunConfig::new(Solver::MinConflicts, 8, 138);
        expected.max_passes = 50;
        assert_eq!(config, expected);
        assert_eq!(
            open("?size=100"),
            Some(RunConfig::new(Solver::Ga, 100, DEFAULT_SEED))
        );
    }

    #[test]
    fn values_the_fields_would_refuse_are_ignored() {
        let default = RunConfig::new(Solver::Ga, 18, 9);
        for bad in [
            "size=3",
            "size=5001",
            "size=70000",
            "size=-8",
            "size=",
            "seed=x",
            "seed=18446744073709551616",
            "solver=magic",
            "selection=best",
            "population=0",
            "population=1000000000000",
            "epochs=4000000000",
            "tournament-size=0",
            "local-search-attempts=9999",
            "mutation-rate=1.5",
            "elite-ratio=-0.1",
            "offspring-ratio=NaN",
            "min-diversity-ratio=inf",
            "local-search-rate=lots",
            "size",
            "&&==",
        ] {
            assert_eq!(open(&format!("?{bad}")), None, "{bad}");
            assert_eq!(open(&format!("?{bad}&seed=9")), Some(default), "{bad}");
        }
    }

    #[test]
    fn an_address_without_a_run_is_not_a_link() {
        for query in ["", "?", "#size=8", "?utm_source=news&fbclid=1"] {
            assert_eq!(open(query), None, "{query}");
        }
    }
}
