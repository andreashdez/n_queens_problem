//! The finished runs, kept so they can be shown again, rerun, or compared, and
//! saved between launches.

use std::{collections::VecDeque, ops::RangeInclusive, time::Duration};

use n_queens_problem::{
    Solver,
    ga::{StopReason, chromosome::Chromosome},
    run::{Progress, RunConfig, Sample},
};
use serde::{Deserialize, Serialize};

use super::{
    chart,
    store::SavedConfig,
    widgets::{board_size, group_digits},
};

/// How many finished runs the history keeps; older ones are dropped.
pub const CAPACITY: usize = 10;
/// The most samples kept per run, enough for a chart several times wider than the panel.
pub const MAX_SAMPLES: usize = 1_024;

/// A finished run: its settings, its final progress, and its thinned history.
pub struct Entry {
    pub id: u32,
    pub config: RunConfig,
    pub progress: Progress,
    pub samples: Vec<Sample>,
}

/// One of the two runs being compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    A,
    B,
}

impl Slot {
    pub const BOTH: [Self; 2] = [Self::A, Self::B];

    pub const fn label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::A => 0,
            Self::B => 1,
        }
    }
}

#[derive(Default)]
pub struct RunHistory {
    /// Newest first.
    entries: VecDeque<Entry>,
    next_id: u32,
    /// The ids of the runs picked as A and B.
    picked: [Option<u32>; 2],
}

impl RunHistory {
    /// Adds a finished run, dropping the oldest beyond [`CAPACITY`], and returns its id.
    pub fn record(&mut self, config: RunConfig, progress: Progress, samples: &[Sample]) -> u32 {
        self.next_id += 1;
        let id = self.next_id;
        self.entries.push_front(Entry {
            id,
            config,
            progress,
            samples: chart::downsample(samples, MAX_SAMPLES),
        });
        if self.entries.len() > CAPACITY
            && let Some(dropped) = self.entries.pop_back()
        {
            self.unpick(dropped.id);
        }
        id
    }

    pub fn get(&self, id: u32) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// Newest first.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Delete only the runs named by the confirmation, not runs completed since.
    pub fn remove(&mut self, ids: &[u32]) {
        self.entries.retain(|entry| !ids.contains(&entry.id));
        for &id in ids {
            self.unpick(id);
        }
    }

    pub const fn reset_comparison(&mut self) {
        self.picked = [None; 2];
    }

    pub const fn swap_comparison(&mut self) {
        self.picked.swap(0, 1);
    }

    pub const fn picked(&self, slot: Slot) -> Option<u32> {
        self.picked[slot.index()]
    }

    /// Picks a run for a slot, or unpicks it if it already holds that run. A run can
    /// fill only one slot, so picking it for the other slot moves it there.
    pub fn pick(&mut self, slot: Slot, id: u32) {
        if self.get(id).is_none() {
            return;
        }
        let picked = &mut self.picked[slot.index()];
        if *picked == Some(id) {
            *picked = None;
            return;
        }
        *picked = Some(id);
        let other = &mut self.picked[1 - slot.index()];
        if *other == Some(id) {
            *other = None;
        }
    }

    fn unpick(&mut self, id: u32) {
        for picked in &mut self.picked {
            if *picked == Some(id) {
                *picked = None;
            }
        }
    }

    /// Runs A and B, once both are picked.
    pub fn pair(&self) -> Option<[&Entry; 2]> {
        let [Some(a), Some(b)] = self.picked else {
            return None;
        };
        Some([self.get(a)?, self.get(b)?])
    }

    /// The history as saved between launches, newest first.
    pub fn to_saved(&self) -> SavedHistory {
        SavedHistory {
            runs: self.entries.iter().map(SavedRun::from).collect(),
        }
    }

    /// The history from a saved file, with board sizes clamped to `sizes`. A run
    /// whose board does not match its settings is skipped.
    pub fn from_saved(saved: SavedHistory, sizes: RangeInclusive<u16>) -> Self {
        let entries: VecDeque<Entry> = saved
            .runs
            .into_iter()
            .filter_map(|run| run.into_entry(sizes.clone()))
            .take(CAPACITY)
            .collect();
        let next_id = entries.iter().map(|entry| entry.id).max().unwrap_or(0);
        Self {
            entries,
            next_id,
            picked: [None; 2],
        }
    }
}

/// The run history as saved between launches.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedHistory {
    /// Newest first.
    pub runs: Vec<SavedRun>,
}

/// A finished run as saved: its settings, its final progress, and its thinned history.
#[derive(Debug, Serialize, Deserialize)]
pub struct SavedRun {
    id: u32,
    config: SavedConfig,
    iteration: u32,
    iteration_limit: u32,
    restarts: u32,
    /// As the command line names it, such as `solved`.
    stop_reason: Option<String>,
    elapsed_seconds: f64,
    /// The best board's queen rows, by column.
    positions: Vec<u16>,
    /// Compact rows of iteration, best conflicts, average conflicts, diversity, and
    /// whether the search restarted.
    samples: Vec<(u32, u32, f32, Option<f32>, bool)>,
}

impl From<&Entry> for SavedRun {
    fn from(entry: &Entry) -> Self {
        let progress = &entry.progress;
        Self {
            id: entry.id,
            config: SavedConfig::from(&entry.config),
            iteration: progress.iteration,
            iteration_limit: progress.iteration_limit,
            restarts: progress.restarts,
            stop_reason: progress.stop_reason.map(|reason| reason.to_string()),
            elapsed_seconds: progress.elapsed.as_secs_f64(),
            positions: progress.board.get_positions().to_vec(),
            samples: entry
                .samples
                .iter()
                .map(|sample| {
                    (
                        sample.iteration,
                        sample.best_conflicts,
                        sample.average_conflicts,
                        sample.diversity,
                        sample.restarted,
                    )
                })
                .collect(),
        }
    }
}

impl SavedRun {
    fn into_entry(self, sizes: RangeInclusive<u16>) -> Option<Entry> {
        let config = self.config.config(sizes);
        if self.positions.len() != usize::from(config.size) {
            return None;
        }
        let board = Chromosome::try_new(self.positions).ok()?;
        let stop_reason = match self.stop_reason.as_deref() {
            Some("solved") => Some(StopReason::Solved),
            Some("epoch_limit") => Some(StopReason::EpochLimit),
            Some("cancelled") => Some(StopReason::Cancelled),
            Some("unsolvable") => Some(StopReason::Unsolvable),
            _ => None,
        };
        let progress = Progress {
            solver: config.solver,
            iteration: self.iteration,
            iteration_limit: self.iteration_limit,
            restarts: self.restarts,
            board,
            swaps: Vec::new(),
            stop_reason,
            elapsed: Duration::try_from_secs_f64(self.elapsed_seconds).unwrap_or_default(),
        };
        let samples = self
            .samples
            .into_iter()
            .map(
                |(iteration, best_conflicts, average_conflicts, diversity, restarted)| Sample {
                    iteration,
                    best_conflicts,
                    average_conflicts,
                    diversity,
                    restarted,
                },
            )
            .collect();
        Some(Entry {
            id: self.id,
            config,
            progress,
            samples,
        })
    }
}

/// Notes on what differs between two compared runs; the flag marks a warning.
pub fn comparison_notes([a, b]: [&Entry; 2]) -> Vec<(String, bool)> {
    let mut notes = Vec::new();
    if a.config.seed == b.config.seed {
        notes.push((
            format!("Same seed ({})", group_digits(a.config.seed)),
            false,
        ));
    } else {
        notes.push((
            format!(
                "Different seeds: A {}, B {}",
                group_digits(a.config.seed),
                group_digits(b.config.seed)
            ),
            false,
        ));
    }
    if a.config.size != b.config.size {
        notes.push((
            format!(
                "Board sizes differ: A {}, B {}",
                board_size(a.config.size),
                board_size(b.config.size)
            ),
            true,
        ));
    }
    if a.config.solver != b.config.solver {
        notes.push((
            "Epochs and passes measure different amounts of work.".to_owned(),
            true,
        ));
    }
    notes
}

/// The x-axis's name for two compared runs.
pub const fn iteration_name([a, b]: [&Entry; 2]) -> &'static str {
    match (a.config.solver, b.config.solver) {
        (Solver::Ga, Solver::Ga) => "Epoch",
        (Solver::MinConflicts, Solver::MinConflicts) => "Pass",
        _ => "Epoch / pass",
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use n_queens_problem::run::Run;

    use super::*;

    fn finished(solver: Solver, size: u16, seed: u64) -> (RunConfig, Progress, Vec<Sample>) {
        let config = RunConfig::new(solver, size, seed);
        let mut run = Run::start(config).unwrap();
        while run.step_for(Duration::from_millis(5)) {}
        (config, run.progress(), run.samples_since(0))
    }

    fn record(history: &mut RunHistory, seed: u64) -> u32 {
        let (config, progress, samples) = finished(Solver::MinConflicts, 8, seed);
        history.record(config, progress, &samples)
    }

    #[test]
    fn history_keeps_the_newest_runs() {
        let mut history = RunHistory::default();
        let ids: Vec<u32> = (0..12).map(|seed| record(&mut history, seed)).collect();
        assert_eq!(history.len(), CAPACITY);
        let kept: Vec<u32> = history.entries().map(|entry| entry.id).collect();
        let expected: Vec<u32> = ids.iter().rev().take(CAPACITY).copied().collect();
        assert_eq!(kept, expected);
        assert!(history.get(ids[0]).is_none());
        assert_eq!(history.get(ids[11]).unwrap().config.seed, 11);
    }

    #[test]
    fn picks_toggle_move_between_slots_and_drop_with_their_run() {
        let mut history = RunHistory::default();
        let first = record(&mut history, 1);
        let second = record(&mut history, 2);

        history.pick(Slot::A, first);
        assert!(history.pair().is_none());
        history.pick(Slot::B, second);
        let [a, b] = history.pair().unwrap();
        assert_eq!((a.id, b.id), (first, second));

        // Picking A's run for B moves it there.
        history.pick(Slot::B, first);
        assert_eq!(history.picked(Slot::A), None);
        assert_eq!(history.picked(Slot::B), Some(first));
        history.pick(Slot::B, first);
        assert_eq!(history.picked(Slot::B), None);

        history.pick(Slot::A, first);
        for seed in 3..=CAPACITY as u64 + 1 {
            record(&mut history, seed);
        }
        assert!(history.get(first).is_none());
        assert_eq!(history.picked(Slot::A), None, "a dropped run is unpicked");
    }

    #[test]
    fn long_histories_are_thinned() {
        let samples: Vec<Sample> = (0..5_000)
            .map(|iteration| Sample {
                iteration,
                best_conflicts: 5_000 - iteration,
                average_conflicts: 1.0,
                diversity: None,
                restarted: false,
            })
            .collect();
        let (config, progress, _) = finished(Solver::MinConflicts, 8, 1);
        let mut history = RunHistory::default();
        let id = history.record(config, progress, &samples);
        let kept = &history.get(id).unwrap().samples;
        assert!(kept.len() <= MAX_SAMPLES);
        assert_eq!(kept.last().unwrap().iteration, 4_999);
        assert_eq!(kept.last().unwrap().best_conflicts, 1);
    }

    #[test]
    fn notes_flag_different_sizes_and_solvers() {
        let mut history = RunHistory::default();
        let (config, progress, samples) = finished(Solver::Ga, 8, 3);
        let ga = history.record(config, progress, &samples);
        let (config, progress, samples) = finished(Solver::MinConflicts, 10, 3);
        let min_conflicts = history.record(config, progress, &samples);
        let pair = [
            history.get(ga).unwrap(),
            history.get(min_conflicts).unwrap(),
        ];

        let notes = comparison_notes(pair);
        assert_eq!(notes[0], ("Same seed (3)".to_owned(), false));
        assert!(notes[1].0.starts_with("Board sizes differ") && notes[1].1);
        assert!(notes[2].0.contains("different amounts of work") && notes[2].1);
        assert_eq!(iteration_name(pair), "Epoch / pass");
    }

    #[test]
    fn the_saved_history_restores_every_run() {
        let mut history = RunHistory::default();
        let ids: Vec<u32> = (1..=3).map(|seed| record(&mut history, seed)).collect();
        let text = serde_json::to_string(&history.to_saved()).unwrap();
        let mut restored = RunHistory::from_saved(serde_json::from_str(&text).unwrap(), 4..=100);
        assert_eq!(restored.len(), 3);
        for (before, after) in history.entries().zip(restored.entries()) {
            assert_eq!(after.id, before.id);
            assert_eq!(after.config, before.config);
            assert_eq!(
                after.progress.board.get_positions(),
                before.progress.board.get_positions()
            );
            assert_eq!(after.progress.stop_reason, before.progress.stop_reason);
            assert_eq!(after.progress.iteration, before.progress.iteration);
            assert_eq!(after.samples, before.samples);
        }
        assert_eq!(
            record(&mut restored, 9),
            ids[2] + 1,
            "new runs continue the ids"
        );
    }

    #[test]
    fn a_saved_run_with_a_broken_board_is_skipped() {
        let mut history = RunHistory::default();
        record(&mut history, 1);
        let mut saved = history.to_saved();
        saved.runs[0].positions[0] = saved.runs[0].positions[1];
        assert!(RunHistory::from_saved(saved, 4..=100).is_empty());
    }
}
