//! Settings kept between launches, in a JSON file in the user's config directory.
//!
//! Every field has a default, so a file from an older version, or one edited by
//! hand, still loads: missing fields keep their defaults, and values the solver
//! would reject fall back to the defaults too.

use std::{
    fs::{self, File},
    io::{self, Write as _},
    ops::RangeInclusive,
    path::{Path, PathBuf},
};

use n_queens_problem::{
    Solver,
    ga::SelectionStrategy,
    run::{GaSettings, RunConfig},
};
use serde::{Deserialize, Serialize};

use super::presets::Preset;

/// The seed a first launch starts with.
pub const DEFAULT_SEED: u64 = 42;
const APP_DIRECTORY: &str = "n_queens_problem_gpui";
const FILE_NAME: &str = "settings.json";

/// What the settings file holds. Names are the ones used on the command line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub solver: String,
    pub size: u16,
    pub seed: u64,
    pub population: usize,
    pub max_epochs: u32,
    pub mutation_rate: f32,
    pub elite_ratio: f32,
    pub offspring_ratio: f32,
    pub min_diversity_ratio: f32,
    pub selection: String,
    pub tournament_size: usize,
    pub local_search_rate: f32,
    pub local_search_attempts: usize,
    pub max_passes: u32,
    pub speed: String,
    pub theme: String,
    pub log_scale: bool,
    /// The window's size in logical pixels, if it was ever recorded.
    pub window_width: Option<f32>,
    pub window_height: Option<f32>,
}

impl Default for Saved {
    fn default() -> Self {
        let mut saved = Self {
            solver: String::new(),
            size: 0,
            seed: 0,
            population: 0,
            max_epochs: 0,
            mutation_rate: 0.0,
            elite_ratio: 0.0,
            offspring_ratio: 0.0,
            min_diversity_ratio: 0.0,
            selection: String::new(),
            tournament_size: 0,
            local_search_rate: 0.0,
            local_search_attempts: 0,
            max_passes: 0,
            speed: "max".to_owned(),
            theme: "system".to_owned(),
            log_scale: true,
            window_width: None,
            window_height: None,
        };
        saved.set_config(&Preset::Recommended.config(DEFAULT_SEED));
        saved
    }
}

impl Saved {
    pub fn set_config(&mut self, config: &RunConfig) {
        let ga = &config.ga;
        config.solver.name().clone_into(&mut self.solver);
        self.size = config.size;
        self.seed = config.seed;
        self.population = ga.population;
        self.max_epochs = ga.max_epochs;
        self.mutation_rate = ga.mutation_rate;
        self.elite_ratio = ga.elite_ratio;
        self.offspring_ratio = ga.offspring_ratio;
        self.min_diversity_ratio = ga.min_diversity_ratio;
        self.selection = ga.selection_strategy.to_string();
        self.tournament_size = ga.tournament_size;
        self.local_search_rate = ga.local_search_rate;
        self.local_search_attempts = ga.local_search_attempts;
        self.max_passes = config.max_passes;
    }

    /// The saved run settings, with the size clamped to `sizes`. An unknown solver
    /// or selection, invalid GA settings, or a zero pass limit falls back to the
    /// defaults for that part.
    pub fn config(&self, sizes: RangeInclusive<u16>) -> RunConfig {
        let solver = self.solver.parse().unwrap_or(Solver::Ga);
        let size = self.size.clamp(*sizes.start(), *sizes.end());
        let mut config = RunConfig::new(solver, size, self.seed);
        let selection_strategy = match self.selection.as_str() {
            "roulette" => Some(SelectionStrategy::Roulette),
            "tournament" => Some(SelectionStrategy::Tournament),
            _ => None,
        };
        let ga = selection_strategy.map(|selection_strategy| GaSettings {
            population: self.population,
            max_epochs: self.max_epochs,
            mutation_rate: self.mutation_rate,
            elite_ratio: self.elite_ratio,
            offspring_ratio: self.offspring_ratio,
            min_diversity_ratio: self.min_diversity_ratio,
            selection_strategy,
            tournament_size: self.tournament_size,
            local_search_rate: self.local_search_rate,
            local_search_attempts: self.local_search_attempts,
        });
        if let Some(ga) = ga.filter(|ga| ga.to_config(size, self.seed).validate().is_ok()) {
            config.ga = ga;
        }
        if self.max_passes > 0 {
            config.max_passes = self.max_passes;
        }
        config
    }
}

/// Where the settings file lives.
pub struct Store {
    path: PathBuf,
}

impl Store {
    pub const fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// The settings file in the platform's config directory: Application Support on
    /// macOS, `%APPDATA%` on Windows, and `$XDG_CONFIG_HOME` or `~/.config` elsewhere.
    pub fn default_location() -> Option<Self> {
        let base = if cfg!(target_os = "macos") {
            std::env::home_dir()?.join("Library/Application Support")
        } else if cfg!(windows) {
            PathBuf::from(std::env::var_os("APPDATA")?)
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| std::env::home_dir().map(|home| home.join(".config")))?
        };
        Some(Self::new(base.join(APP_DIRECTORY).join(FILE_NAME)))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The saved settings; the defaults if there is no file or it cannot be read.
    ///
    /// A file that is not valid settings is renamed to `settings.json.bad` first, so
    /// the next save does not overwrite what the user may want to repair.
    pub fn load(&self) -> Saved {
        match fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|error| {
                let kept = self.path.with_extension("json.bad");
                match fs::rename(&self.path, &kept) {
                    Ok(()) => log::warn!(
                        "ignoring unreadable settings in {}: {error}; kept them as {}",
                        self.path.display(),
                        kept.display()
                    ),
                    Err(rename_error) => log::warn!(
                        "ignoring unreadable settings in {}: {error}; could not keep them: {rename_error}",
                        self.path.display()
                    ),
                }
                Saved::default()
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Saved::default(),
            Err(error) => {
                log::warn!(
                    "could not read settings from {}: {error}",
                    self.path.display()
                );
                Saved::default()
            }
        }
    }

    /// Writes the settings through a temporary file that reaches the disk before it
    /// replaces the old one, so neither a crash nor a power cut leaves a half-written
    /// file behind.
    pub fn save(&self, saved: &Saved) -> io::Result<()> {
        if let Some(directory) = self.path.parent() {
            fs::create_dir_all(directory)?;
        }
        let text = serde_json::to_string_pretty(saved).map_err(io::Error::other)?;
        let temporary = self.path.with_extension("json.tmp");
        let mut file = File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: RangeInclusive<u16> = 4..=100;

    /// A store in a fresh temporary directory, removed when the guard drops.
    struct TempStore {
        directory: PathBuf,
        store: Store,
    }

    impl TempStore {
        fn new(name: &str) -> Self {
            let directory =
                std::env::temp_dir().join(format!("n_queens_store_{name}_{}", std::process::id()));
            let _ = fs::remove_dir_all(&directory);
            let store = Store::new(directory.join("nested").join(FILE_NAME));
            Self { directory, store }
        }
    }

    impl Drop for TempStore {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.directory);
        }
    }

    #[test]
    fn settings_round_trip_through_the_file() {
        let temp = TempStore::new("round_trip");
        assert_eq!(
            temp.store.load(),
            Saved::default(),
            "no file loads the defaults"
        );

        let mut saved = Saved::default();
        let mut config = Preset::Hybrid.config(1_234_567_890_123);
        config.ga.selection_strategy = SelectionStrategy::Roulette;
        config.max_passes = 50;
        saved.set_config(&config);
        saved.speed = "slow".to_owned();
        saved.theme = "light".to_owned();
        saved.log_scale = false;
        saved.window_width = Some(1_300.0);
        saved.window_height = Some(900.0);
        temp.store.save(&saved).unwrap();

        let loaded = temp.store.load();
        assert_eq!(loaded, saved);
        assert_eq!(loaded.config(SIZES), config);
    }

    #[test]
    fn missing_fields_keep_their_defaults() {
        let temp = TempStore::new("partial");
        fs::create_dir_all(temp.store.path().parent().unwrap()).unwrap();
        fs::write(temp.store.path(), r#"{ "size": 12, "theme": "dark" }"#).unwrap();
        let loaded = temp.store.load();
        assert_eq!(loaded.theme, "dark");
        assert!(loaded.log_scale);
        let config = loaded.config(SIZES);
        assert_eq!(config.size, 12);
        assert_eq!(config.ga, GaSettings::default());
    }

    #[test]
    fn an_unreadable_file_loads_the_defaults_and_is_kept() {
        let temp = TempStore::new("corrupt");
        fs::create_dir_all(temp.store.path().parent().unwrap()).unwrap();
        fs::write(temp.store.path(), "{ not json").unwrap();
        assert_eq!(temp.store.load(), Saved::default());

        temp.store.save(&Saved::default()).unwrap();
        let kept = temp.store.path().with_extension("json.bad");
        assert_eq!(fs::read_to_string(kept).unwrap(), "{ not json");
        assert_eq!(temp.store.load(), Saved::default());
    }

    #[test]
    fn out_of_range_values_fall_back() {
        let saved = Saved {
            solver: "simulated-annealing".to_owned(),
            size: 5_000,
            mutation_rate: 3.0,
            max_passes: 0,
            ..Saved::default()
        };
        let config = saved.config(SIZES);
        assert_eq!(config.solver, Solver::Ga);
        assert_eq!(config.size, 100);
        assert_eq!(config.ga, GaSettings::default());
        assert!(config.max_passes > 0);

        let tiny = Saved {
            size: 1,
            selection: "random".to_owned(),
            population: 77,
            ..Saved::default()
        };
        let config = tiny.config(SIZES);
        assert_eq!(config.size, 4);
        assert_eq!(config.ga.population, GaSettings::default().population);
    }
}
