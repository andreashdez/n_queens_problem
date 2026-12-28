//! What the pass on screen did, in words and on the board.
//!
//! The board shows the best rows found so far. After a restart the solver repairs
//! another board, which stays out of sight until it beats those, so only a pass that
//! led to the board on screen names its columns.

use gpui::{Div, Role, Stateful, div, prelude::*, rgb};
use n_queens_problem::{Solver, run::Sample};

use super::NQueensApp;
use crate::gui::theme::Theme;

/// Where on the line under the board the text has to fit.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Room {
    Wide,
    Narrow,
    /// Beside the buttons that follow a run, on a phone.
    Tight,
}

impl NQueensApp {
    /// Describes the min-conflicts pass on screen. A playing run says nothing, as its
    /// text would change too often to read.
    pub(super) fn step_explanation(&self, room: Room) -> Option<String> {
        if self.config.solver != Solver::MinConflicts
            || (self.is_playing() && !self.timeline.inspecting())
        {
            return None;
        }
        let iteration = self.displayed_iteration()?;
        // Saved runs keep only some samples, and an explanation needs two in a row.
        let index = self
            .history
            .binary_search_by_key(&iteration, |sample| sample.iteration)
            .ok()?;
        let before = index.checked_sub(1).map(|index| &self.history[index]);
        let before = before.filter(|before| before.iteration + 1 == iteration);
        explain(&self.history[index], before, self.displayed_swaps(), room)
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

fn explain(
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
    let pass = if tight {
        String::new()
    } else {
        format!("Pass {}: ", now.iteration)
    };
    let found_best = now.best_conflicts < before.best_conflicts;
    // The board on screen stays as it was, which needs saying.
    let shown = match room {
        _ if found_best => String::new(),
        Room::Wide => format!(" · showing the best, with {}", now.best_conflicts),
        Room::Narrow => format!(", best {}", now.best_conflicts),
        Room::Tight => String::new(),
    };
    let from = before.average_conflicts;
    Some(if now.restarted {
        match room {
            Room::Wide => {
                format!("{pass}no swap helped, so a new board with {count} {unit}{shown}")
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
            None => format!("Pass {} · {change}", now.iteration),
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
            .map(|room| explain(&now, before.as_ref(), swaps, room).unwrap())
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
                "Pass 6: no swap helped, so a new board with 4 conflicts · showing the best, with 1",
                "Pass 6: no swap helped, new board · 4 conflicts, best 1",
                "New board · 4 conflicts"
            ]
        );
        let restarted = Some(sample(6, 4.0, 1, true));
        assert_eq!(
            texts(sample(7, 2.0, 1, false), restarted, &[]),
            [
                "Pass 7: repaired the new board, 4 → 2 conflicts · showing the best, with 1",
                "Pass 7: repaired the new board · 4 → 2, best 1",
                "New board · 4 → 2"
            ]
        );
        // The greedy board that replaces a stuck one can be the best yet.
        assert_eq!(
            texts(sample(6, 0.0, 0, true), stuck, &[])[0],
            "Pass 6: no swap helped, so a new board with 0 conflicts"
        );
    }

    #[test]
    fn a_gap_in_the_samples_explains_nothing() {
        assert_eq!(
            explain(&sample(9, 1.0, 1, false), None, &[], Room::Wide),
            None
        );
    }
}
