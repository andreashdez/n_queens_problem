//! What the epoch or pass on screen did, in words and on the board.
//!
//! The board shows the best rows found so far. After a restart min-conflicts repairs
//! another board, which stays out of sight until it beats those, so only a pass that
//! led to the board on screen names its columns. The genetic algorithm breeds its best
//! boards instead of moving queens, so an epoch describes the population.

use gpui::{Div, Role, Stateful, div, prelude::*, rgb};
use n_queens_problem::run::Sample;

use super::NQueensApp;
use crate::gui::{theme::Theme, widgets::group_digits};

/// Where on the line under the board the text has to fit.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Room {
    Wide,
    Narrow,
    /// Beside the buttons that follow a run, on a phone.
    Tight,
}

impl NQueensApp {
    /// Describes the epoch or pass on screen. A playing run says nothing, as its text
    /// would change too often to read.
    pub(super) fn step_explanation(&self, room: Room) -> Option<String> {
        if self.is_playing() && !self.timeline.inspecting() {
            return None;
        }
        let iteration = self.displayed_iteration()?;
        // Saved runs keep only some samples, and a change needs two in a row.
        let index = self
            .history
            .binary_search_by_key(&iteration, |sample| sample.iteration)
            .ok()?;
        let before = index.checked_sub(1).map(|index| &self.history[index]);
        let before = before.filter(|before| before.iteration + 1 == iteration);
        let now = &self.history[index];
        now.diversity.map_or_else(
            || explain_pass(now, before, self.displayed_swaps(), room),
            |distinct| Some(explain_epoch(now, distinct, before, room)),
        )
    }

    /// The column swaps that led to the board on screen, if its pass made any.
    fn displayed_swaps(&self) -> &[(u16, u16)] {
        self.displayed()
            .filter(|progress| Some(progress.iteration) == self.displayed_iteration())
            .map_or(&[], |progress| &progress.swaps)
    }

    /// The squares that the pass on screen moved queens from and to, as `(column, row)`.
    pub(super) fn moved_squares(&self) -> Vec<(usize, usize)> {
        let swaps = self.displayed_swaps();
        if swaps.is_empty() || (self.is_playing() && !self.timeline.inspecting()) {
            return Vec::new();
        }
        let rows = self.positions();
        let mut before = rows.to_vec();
        for &(one, two) in swaps.iter().rev() {
            before.swap(one.into(), two.into());
        }
        // A queen can move away and back within a pass.
        before
            .iter()
            .zip(rows)
            .enumerate()
            .filter(|(_, (from, to))| from != to)
            .flat_map(|(column, (&from, &to))| [(column, from.into()), (column, to.into())])
            .collect()
    }
}

pub(super) fn line(text: String, theme: &Theme) -> Stateful<Div> {
    div()
        .id("step-explanation")
        .debug_selector(|| "step-explanation".to_owned())
        .role(Role::Label)
        .aria_label(text.clone())
        .min_w_0()
        .truncate()
        .text_color(rgb(theme.text))
        .child(text)
}

const fn conflicts(count: u32) -> &'static str {
    if count == 1 { "conflict" } else { "conflicts" }
}

/// Describes an epoch by the best board, the average and the share of distinct boards,
/// `distinct`. Without the epoch before, it cannot say what changed.
fn explain_epoch(now: &Sample, distinct: f32, before: Option<&Sample>, room: Room) -> String {
    let best = now.best_conflicts;
    let unit = conflicts(best);
    let average = format!("{:.1}", now.average_conflicts);
    let distinct = format!("{:.0}% distinct", distinct * 100.0);
    if now.iteration == 0 {
        return match room {
            Room::Wide => format!(
                "Random starting boards · best {best} {unit}, average {average} · {distinct}"
            ),
            Room::Narrow => format!("Random boards · best {best}, average {average} · {distinct}"),
            Room::Tight => format!("Start · best {best} {unit}"),
        };
    }
    let epoch = format!("Epoch {}", group_digits(now.iteration));
    let Some(before) = before else {
        return match room {
            Room::Wide => {
                format!("{epoch} · best {best} {unit}, average {average} · {distinct} boards")
            }
            Room::Narrow => format!("{epoch} · best {best}, average {average} · {distinct}"),
            Room::Tight => format!("Best {best} · {distinct}"),
        };
    };
    if best < before.best_conflicts {
        let change = format!("{} → {best} {unit}", before.best_conflicts);
        return match room {
            Room::Wide => {
                format!("{epoch}: new best, {change} · average {average} · {distinct} boards")
            }
            Room::Narrow => format!("{epoch}: new best, {change} · {distinct}"),
            Room::Tight => format!("New best · {change}"),
        };
    }
    let from = format!("{:.1}", before.average_conflicts);
    let change = if from == average {
        average.clone()
    } else {
        format!("{from} → {average}")
    };
    match (now.restarted, room) {
        (true, Room::Wide) => {
            format!("{epoch}: stuck, so added random boards · average {change} conflicts")
        }
        (true, Room::Narrow) => format!("{epoch}: stuck, added random boards · average {average}"),
        (true, Room::Tight) => format!("Restarted · average {average}"),
        (false, Room::Wide) => {
            format!("{epoch}: no new best · average {change} conflicts · {distinct} boards")
        }
        (false, Room::Narrow) => format!("{epoch}: no new best · average {average} · {distinct}"),
        (false, Room::Tight) => format!("No new best · {distinct}"),
    }
}

fn explain_pass(
    now: &Sample,
    before: Option<&Sample>,
    swaps: &[(u16, u16)],
    room: Room,
) -> Option<String> {
    let tight = room == Room::Tight;
    // Min-conflicts has one board under repair, so its average is a whole count.
    let count = format!("{:.0}", now.average_conflicts);
    let unit = if count == "1" {
        "conflict"
    } else {
        "conflicts"
    };
    if now.iteration == 0 {
        let name = if tight { "Start" } else { "Starting board" };
        return Some(format!("{name} · {count} {unit}"));
    }
    let before = before?;
    let number = group_digits(now.iteration);
    let pass = if tight {
        String::new()
    } else {
        format!("Pass {number}: ")
    };
    let found_best = now.best_conflicts < before.best_conflicts;
    // The board on screen stays as it was, which needs saying.
    let shown = match room {
        _ if found_best => String::new(),
        Room::Wide => format!(" · showing the best ({})", now.best_conflicts),
        Room::Narrow => format!(", best {}", now.best_conflicts),
        Room::Tight => String::new(),
    };
    let from = before.average_conflicts;
    Some(if now.restarted {
        match room {
            Room::Wide => {
                format!("{pass}no swap helped, new board with {count} {unit}{shown}")
            }
            Room::Narrow => format!("{pass}no swap helped, new board · {count} {unit}{shown}"),
            Room::Tight => format!("New board · {count} {unit}"),
        }
    } else if !found_best {
        match room {
            Room::Wide => {
                format!("{pass}repaired the new board, {from:.0} → {count} {unit}{shown}")
            }
            Room::Narrow => format!("{pass}repaired the new board · {from:.0} → {count}{shown}"),
            Room::Tight => format!("New board · {from:.0} → {count}"),
        }
    } else {
        let change = if tight {
            format!("{from:.0} → {count}")
        } else {
            format!("{from:.0} → {count} {unit}")
        };
        match swapped(swaps, room) {
            Some(swapped) => format!("{pass}{swapped} · {change}"),
            None if tight => change,
            // A run from the history has no record of its swaps.
            None => format!("Pass {number} · {change}"),
        }
    })
}

/// Names the swapped columns, counted from one, or just counts many swaps.
fn swapped(swaps: &[(u16, u16)], room: Room) -> Option<String> {
    let verb = if room == Room::Tight {
        "Swapped"
    } else {
        "swapped columns"
    };
    let pair = |(one, two): (u16, u16)| {
        let (one, two) = (u32::from(one.min(two)) + 1, u32::from(one.max(two)) + 1);
        format!("{one} and {two}")
    };
    match *swaps {
        [] => None,
        [only] => Some(format!("{verb} {}", pair(only))),
        [first, second] if room == Room::Wide => {
            Some(format!("{verb} {}, then {}", pair(first), pair(second)))
        }
        _ => Some(format!("{} swaps", swaps.len())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn sample(iteration: u32, current: f32, best: u32, restarted: bool) -> Sample {
        Sample {
            iteration,
            best_conflicts: best,
            average_conflicts: current,
            diversity: None,
            restarted,
        }
    }

    fn texts(now: Sample, before: Option<Sample>, swaps: &[(u16, u16)]) -> [String; 3] {
        [Room::Wide, Room::Narrow, Room::Tight]
            .map(|room| explain_pass(&now, before.as_ref(), swaps, room).unwrap())
    }

    fn epoch_texts(now: Sample, distinct: f32, before: Option<Sample>) -> [String; 3] {
        [Room::Wide, Room::Narrow, Room::Tight]
            .map(|room| explain_epoch(&now, distinct, before.as_ref(), room))
    }

    #[test]
    fn an_epoch_says_whether_the_best_board_improved() {
        assert_eq!(
            epoch_texts(sample(0, 11.71, 5, false), 1.0, None),
            [
                "Random starting boards · best 5 conflicts, average 11.7 · 100% distinct",
                "Random boards · best 5, average 11.7 · 100% distinct",
                "Start · best 5 conflicts"
            ]
        );
        let before = Some(sample(22, 7.36, 2, false));
        assert_eq!(
            epoch_texts(sample(23, 7.31, 1, false), 0.89, before),
            [
                "Epoch 23: new best, 2 → 1 conflict · average 7.3 · 89% distinct boards",
                "Epoch 23: new best, 2 → 1 conflict · 89% distinct",
                "New best · 2 → 1 conflict"
            ]
        );
        assert_eq!(
            epoch_texts(sample(23, 7.31, 2, false), 0.89, before),
            [
                "Epoch 23: no new best · average 7.4 → 7.3 conflicts · 89% distinct boards",
                "Epoch 23: no new best · average 7.3 · 89% distinct",
                "No new best · 89% distinct"
            ]
        );
        // An average that looks the same did not visibly change.
        assert_eq!(
            epoch_texts(sample(23, 7.38, 2, false), 0.89, before)[0],
            "Epoch 23: no new best · average 7.4 conflicts · 89% distinct boards"
        );
    }

    #[test]
    fn a_restart_of_the_population_says_so() {
        let stuck = Some(sample(1_398, 9.88, 1, false));
        assert_eq!(
            epoch_texts(sample(1_399, 64.09, 1, true), 0.998, stuck),
            [
                "Epoch 1\u{202f}399: stuck, so added random boards · average 9.9 → 64.1 conflicts",
                "Epoch 1\u{202f}399: stuck, added random boards · average 64.1",
                "Restarted · average 64.1"
            ]
        );
    }

    #[test]
    fn an_epoch_after_a_gap_claims_no_change() {
        assert_eq!(
            epoch_texts(sample(531, 4.77, 0, false), 0.77, None),
            [
                "Epoch 531 · best 0 conflicts, average 4.8 · 77% distinct boards",
                "Epoch 531 · best 0, average 4.8 · 77% distinct",
                "Best 0 · 77% distinct"
            ]
        );
    }

    #[test]
    fn a_pass_names_its_swaps_and_what_they_changed() {
        assert_eq!(
            texts(sample(0, 3.0, 3, false), None, &[]),
            [
                "Starting board · 3 conflicts",
                "Starting board · 3 conflicts",
                "Start · 3 conflicts"
            ]
        );
        let start = Some(sample(0, 3.0, 3, false));
        assert_eq!(
            texts(sample(1, 1.0, 1, false), start, &[(6, 1)]),
            [
                "Pass 1: swapped columns 2 and 7 · 3 → 1 conflict",
                "Pass 1: swapped columns 2 and 7 · 3 → 1 conflict",
                "Swapped 2 and 7 · 3 → 1"
            ]
        );
        assert_eq!(
            texts(sample(1, 0.0, 0, false), start, &[(1, 6), (7, 1)]),
            [
                "Pass 1: swapped columns 2 and 7, then 2 and 8 · 3 → 0 conflicts",
                "Pass 1: 2 swaps · 3 → 0 conflicts",
                "2 swaps · 3 → 0"
            ]
        );
        let many = [(0, 1), (2, 3), (4, 5)];
        assert_eq!(
            texts(sample(1, 0.0, 0, false), start, &many)[0],
            "Pass 1: 3 swaps · 3 → 0 conflicts"
        );
        assert_eq!(
            texts(sample(1, 0.0, 0, false), start, &[]),
            [
                "Pass 1 · 3 → 0 conflicts",
                "Pass 1 · 3 → 0 conflicts",
                "3 → 0"
            ]
        );
    }

    #[test]
    fn a_restart_and_the_repair_of_a_hidden_board_say_so() {
        let stuck = Some(sample(5, 1.0, 1, false));
        assert_eq!(
            texts(sample(6, 4.0, 1, true), stuck, &[]),
            [
                "Pass 6: no swap helped, new board with 4 conflicts · showing the best (1)",
                "Pass 6: no swap helped, new board · 4 conflicts, best 1",
                "New board · 4 conflicts"
            ]
        );
        let restarted = Some(sample(6, 4.0, 1, true));
        assert_eq!(
            texts(sample(7, 2.0, 1, false), restarted, &[]),
            [
                "Pass 7: repaired the new board, 4 → 2 conflicts · showing the best (1)",
                "Pass 7: repaired the new board · 4 → 2, best 1",
                "New board · 4 → 2"
            ]
        );
        // The greedy board that replaces a stuck one can be the best yet.
        assert_eq!(
            texts(sample(6, 0.0, 0, true), stuck, &[])[0],
            "Pass 6: no swap helped, new board with 0 conflicts"
        );
    }

    #[test]
    fn a_pass_after_a_gap_explains_nothing() {
        assert_eq!(
            explain_pass(&sample(9, 1.0, 1, false), None, &[], Room::Wide),
            None
        );
    }
}
