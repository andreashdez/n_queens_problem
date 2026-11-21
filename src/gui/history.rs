//! The session's finished runs, kept so they can be shown again, rerun, or compared.

use std::collections::VecDeque;

use n_queens_problem_gpui::{
    Solver,
    run::{Progress, RunConfig, Sample},
};

use super::chart;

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

    pub fn clear(&mut self) {
        self.entries.clear();
        self.picked = [None; 2];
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
}

/// Notes on what differs between two compared runs; the flag marks a warning.
pub fn comparison_notes([a, b]: [&Entry; 2]) -> Vec<(String, bool)> {
    let mut notes = Vec::new();
    if a.config.seed == b.config.seed {
        notes.push((format!("Same seed ({})", a.config.seed), false));
    } else {
        notes.push((
            format!("Different seeds: A {}, B {}", a.config.seed, b.config.seed),
            false,
        ));
    }
    if a.config.size != b.config.size {
        notes.push((
            format!(
                "Board sizes differ: A {0}×{0}, B {1}×{1}",
                a.config.size, b.config.size
            ),
            true,
        ));
    }
    if a.config.solver != b.config.solver {
        notes.push((
            "A GA epoch and a min-conflicts pass are different amounts of work.".to_owned(),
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

    use n_queens_problem_gpui::run::Run;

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
}
