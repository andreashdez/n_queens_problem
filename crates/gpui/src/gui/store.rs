//! Settings and run history kept between launches, as JSON files in the user's
//! config directory, or in a browser's storage under the same names.
//!
//! Every field has a default, so a file from an older version, or one edited by
//! hand, still loads: missing fields keep their defaults, and values the solver
//! would reject fall back to the defaults too.

use std::{
    io,
    ops::RangeInclusive,
    path::{Path, PathBuf},
};

use n_queens_problem::{
    Solver,
    ga::SelectionStrategy,
    run::{GaSettings, RunConfig},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use super::{history::SavedHistory, presets::Preset, theme::BoardOptions};
#[cfg(target_family = "wasm")]
use crate::web::storage as files;

/// The seed a first launch starts with.
pub const DEFAULT_SEED: u64 = 42;
const APP_DIRECTORY: &str = "n_queens_problem_gpui";
const FILE_NAME: &str = "settings.json";
const HISTORY_FILE_NAME: &str = "history.json";

/// What the settings file holds. Names are the ones used on the command line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    #[serde(flatten)]
    pub run: SavedConfig,
    pub speed: String,
    pub theme: String,
    pub board_theme: String,
    pub board_options: BoardOptions,
    pub log_scale: bool,
    /// The window's size in logical pixels, if it was ever recorded.
    pub window_width: Option<f32>,
    pub window_height: Option<f32>,
    pub panels: PanelPreferences,
    pub custom_presets: Vec<SavedPreset>,
}

/// A named snapshot of the solver settings. Applying it keeps the live seed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedPreset {
    pub name: String,
    pub config: SavedConfig,
}

/// Both panels start visible, including when loading a saved layout from before
/// the panels could be hidden independently.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelPreferences {
    pub sidebar_width: Option<f32>,
    pub controls_hidden: bool,
    pub charts_hidden: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            run: SavedConfig::default(),
            speed: "slow".to_owned(),
            theme: "system".to_owned(),
            board_theme: "walnut".to_owned(),
            board_options: BoardOptions::default(),
            log_scale: true,
            window_width: None,
            window_height: None,
            panels: PanelPreferences::default(),
            custom_presets: Vec::new(),
        }
    }
}

/// A run's settings as saved, named as on the command line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedConfig {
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
}

impl Default for SavedConfig {
    fn default() -> Self {
        Self::from(&Preset::Recommended.config(DEFAULT_SEED))
    }
}

impl From<&RunConfig> for SavedConfig {
    fn from(config: &RunConfig) -> Self {
        let ga = &config.ga;
        Self {
            solver: config.solver.name().to_owned(),
            size: config.size,
            seed: config.seed,
            population: ga.population,
            max_epochs: ga.max_epochs,
            mutation_rate: ga.mutation_rate,
            elite_ratio: ga.elite_ratio,
            offspring_ratio: ga.offspring_ratio,
            min_diversity_ratio: ga.min_diversity_ratio,
            selection: ga.selection_strategy.to_string(),
            tournament_size: ga.tournament_size,
            local_search_rate: ga.local_search_rate,
            local_search_attempts: ga.local_search_attempts,
            max_passes: config.max_passes,
        }
    }
}

impl SavedConfig {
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

/// Where the settings file lives; the history file sits beside it.
pub struct Store {
    path: PathBuf,
}

impl Store {
    pub const fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// The settings file in the platform's config directory: Application Support on
    /// macOS, `%APPDATA%` on Windows, and `$XDG_CONFIG_HOME` or `~/.config` elsewhere.
    /// A browser keeps a site's storage apart from the others, so there is no base.
    pub fn default_location() -> Option<Self> {
        let base = if cfg!(target_family = "wasm") {
            PathBuf::new()
        } else if cfg!(target_os = "macos") {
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

    /// The run history file, beside the settings file.
    fn history_path(&self) -> PathBuf {
        self.path.with_file_name(HISTORY_FILE_NAME)
    }

    /// The saved settings; the defaults if there is no file or it cannot be read.
    pub fn load(&self) -> Saved {
        read_json(&self.path)
    }

    pub fn save(&self, saved: &Saved) -> io::Result<()> {
        let text = serde_json::to_string_pretty(saved).map_err(io::Error::other)?;
        files::write(&self.path, &text)
    }

    /// The saved run history; empty if there is no file or it cannot be read.
    pub fn load_history(&self) -> SavedHistory {
        read_json(&self.history_path())
    }

    pub fn save_history(&self, history: &SavedHistory) -> io::Result<()> {
        // Compact: the history holds thousands of chart samples.
        let text = serde_json::to_string(history).map_err(io::Error::other)?;
        files::write(&self.history_path(), &text)
    }
}

/// The JSON in the file at `path`; the default if there is no file or it cannot be read.
///
/// A file that does not parse is renamed with a `.bad` extension first, so the next
/// save does not overwrite what the user may want to repair.
fn read_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    match files::read(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|error| {
            let kept = path.with_extension("json.bad");
            match files::rename(path, &kept) {
                Ok(()) => log::warn!(
                    "ignoring unreadable {}: {error}; kept it as {}",
                    path.display(),
                    kept.display()
                ),
                Err(rename_error) => log::warn!(
                    "ignoring unreadable {}: {error}; could not keep it: {rename_error}",
                    path.display()
                ),
            }
            T::default()
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => T::default(),
        Err(error) => {
            log::warn!("could not read {}: {error}", path.display());
            T::default()
        }
    }
}

#[cfg(not(target_family = "wasm"))]
mod files {
    pub use std::fs::{read_to_string as read, rename};
    use std::{
        fs::{self, File},
        io::{self, Write as _},
        path::Path,
    };

    /// Writes `text` through a temporary file that reaches the disk before it replaces
    /// the old one, so neither a crash nor a power cut leaves a half-written file behind.
    pub fn write(path: &Path, text: &str) -> io::Result<()> {
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)?;
        }
        let temporary = path.with_extension("json.tmp");
        let mut file = File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use n_queens_problem::run::Run;

    use super::*;
    use crate::gui::history::RunHistory;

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
        saved.run = SavedConfig::from(&config);
        saved.speed = "slow".to_owned();
        saved.theme = "light".to_owned();
        saved.log_scale = false;
        saved.window_width = Some(1_300.0);
        saved.window_height = Some(900.0);
        saved.panels.sidebar_width = Some(480.0);
        saved.panels.controls_hidden = true;
        saved.panels.charts_hidden = true;
        saved.custom_presets.push(SavedPreset {
            name: "Fast search".to_owned(),
            config: SavedConfig::from(&Preset::Demo.config(77)),
        });
        temp.store.save(&saved).unwrap();

        let loaded = temp.store.load();
        assert_eq!(loaded, saved);
        assert_eq!(loaded.run.config(SIZES), config);
    }

    #[test]
    fn old_split_layout_keeps_the_width_and_shows_both_panels() {
        let saved: Saved =
            serde_json::from_str(r#"{"panels":{"sidebar_width":460,"settings_height":325}}"#)
                .unwrap();
        assert_eq!(saved.panels.sidebar_width, Some(460.0));
        assert!(!saved.panels.controls_hidden);
        assert!(!saved.panels.charts_hidden);
    }

    #[test]
    fn missing_fields_keep_their_defaults() {
        let temp = TempStore::new("partial");
        fs::create_dir_all(temp.store.path().parent().unwrap()).unwrap();
        fs::write(temp.store.path(), r#"{ "size": 12, "theme": "dark" }"#).unwrap();
        let loaded = temp.store.load();
        assert_eq!(loaded.theme, "dark");
        assert_eq!(loaded.board_theme, "walnut");
        assert!(loaded.log_scale);
        let config = loaded.run.config(SIZES);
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
        let saved = SavedConfig {
            solver: "simulated-annealing".to_owned(),
            size: 5_000,
            mutation_rate: 3.0,
            max_passes: 0,
            ..SavedConfig::default()
        };
        let config = saved.config(SIZES);
        assert_eq!(config.solver, Solver::Ga);
        assert_eq!(config.size, 100);
        assert_eq!(config.ga, GaSettings::default());
        assert!(config.max_passes > 0);

        let tiny = SavedConfig {
            size: 1,
            selection: "random".to_owned(),
            population: 77,
            ..SavedConfig::default()
        };
        let config = tiny.config(SIZES);
        assert_eq!(config.size, 4);
        assert_eq!(config.ga.population, GaSettings::default().population);
    }

    #[test]
    fn the_history_file_sits_beside_the_settings_and_round_trips() {
        let temp = TempStore::new("history");
        assert!(
            temp.store.load_history().runs.is_empty(),
            "no file, no runs"
        );

        let config = Preset::MinConflicts.config(7);
        let mut history = RunHistory::default();
        let progress = Run::start(config).unwrap().progress();
        history.record(config, progress, &[]);
        temp.store.save_history(&history.to_saved()).unwrap();
        assert!(temp.store.path().with_file_name(HISTORY_FILE_NAME).exists());

        let loaded = RunHistory::from_saved(temp.store.load_history(), SIZES);
        let entry = loaded.entries().next().unwrap();
        assert_eq!(entry.config, config);
        assert_eq!(
            temp.store.load(),
            Saved::default(),
            "the settings are untouched"
        );
    }
}
