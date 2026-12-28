//! Short visual transitions between reports from the same run. Solver state,
//! inspection and history always use the latest complete board.

use std::{rc::Rc, time::Duration};

use n_queens_problem::{ga::StopReason, run::Progress};
use web_time::Instant;

// Finish a slide before the next report at 10 steps per second.
const SLIDE: Duration = Duration::from_millis(90);
const HIGHLIGHT: Duration = Duration::from_millis(320);
const PULSE: Duration = Duration::from_millis(600);
const FOCUS: Duration = Duration::from_millis(120);

/// Zero velocity at both ends, including when a slide is played one step at a time.
fn ease(t: f32) -> f32 {
    t * t * 2.0_f32.mul_add(-t, 3.0)
}

struct Focus {
    column: usize,
    start: Instant,
    leaving: bool,
}

#[derive(Default)]
pub struct BoardMotion {
    slide: Option<(Instant, Rc<Progress>)>,
    /// Columns that just became safe. A fade can outlast several steps.
    resolved: Vec<(usize, Instant)>,
    solved: Option<Instant>,
    focus: Option<Focus>,
}

#[derive(Default)]
pub struct BoardFrame {
    /// Previous board and fraction of the distance still to travel.
    pub slide: Option<(Rc<Progress>, f32)>,
    pub resolved: Vec<(usize, f32)>,
    pub pulse: Option<f32>,
    pub focus_alpha: f32,
    changing_focus: bool,
}

impl BoardMotion {
    pub fn stop_pieces(&mut self) {
        self.slide = None;
        self.resolved.clear();
    }

    pub fn advance(
        &mut self,
        previous: Option<&Rc<Progress>>,
        next: &Progress,
        animate_pieces: bool,
        now: Instant,
    ) {
        if next.stop_reason == Some(StopReason::Solved) {
            self.solved = Some(now);
        }
        let Some(previous) = previous.filter(|_| animate_pieces) else {
            self.stop_pieces();
            return;
        };
        if previous.board.get_positions() == next.board.get_positions() {
            return;
        }
        self.slide = Some((now, Rc::clone(previous)));
        let conflicts = next.board.get_conflicts();
        self.resolved.retain(|&(column, start)| {
            conflicts.get(column) == Some(&0) && now.duration_since(start) < HIGHLIGHT
        });
        for (column, (&before, &after)) in previous
            .board
            .get_conflicts()
            .iter()
            .zip(conflicts)
            .enumerate()
        {
            if before > 0 && after == 0 {
                self.resolved.push((column, now));
            }
        }
    }

    /// Keep a dismissed outline only while it fades. Interaction and the
    /// inspector always use the current selection, not this visual column.
    pub fn focus(&mut self, selected: Option<usize>, now: Instant, animate: bool) -> Option<usize> {
        if !animate {
            self.focus = None;
            return selected;
        }
        let current = self.focus.as_ref().filter(|f| !f.leaving).map(|f| f.column);
        if current != selected {
            self.focus = selected.or(current).map(|column| Focus {
                column,
                start: now,
                leaving: selected.is_none(),
            });
        }
        if self
            .focus
            .as_ref()
            .is_some_and(|f| f.leaving && now.duration_since(f.start) >= FOCUS)
        {
            self.focus = None;
        }
        self.focus.as_ref().map(|f| f.column)
    }

    /// Retire each effect on its last redraw, including on paused boards.
    pub fn frame(&mut self, now: Instant) -> BoardFrame {
        let elapsed = |start, duration: Duration| {
            now.duration_since(start).as_secs_f32() / duration.as_secs_f32()
        };
        let mut frame = BoardFrame {
            focus_alpha: 1.0,
            ..BoardFrame::default()
        };
        if let Some(focus) = &self.focus {
            let t = elapsed(focus.start, FOCUS).min(1.0);
            frame.changing_focus = t < 1.0;
            frame.focus_alpha = if focus.leaving {
                1.0 - ease(t)
            } else {
                ease(t)
            };
        }
        if let Some((start, previous)) = &self.slide {
            let t = elapsed(*start, SLIDE);
            if t < 1.0 {
                frame.slide = Some((Rc::clone(previous), 1.0 - ease(t)));
            } else {
                self.slide = None;
            }
        }
        self.resolved.retain(|&(column, start)| {
            let t = elapsed(start, HIGHLIGHT);
            if t < 1.0 {
                frame.resolved.push((column, 1.0 - ease(t)));
            }
            t < 1.0
        });
        if let Some(start) = self.solved {
            let t = elapsed(start, PULSE);
            if t < 1.0 {
                frame.pulse = Some((t * std::f32::consts::PI).sin().powi(2));
            } else {
                self.solved = None;
            }
        }
        frame
    }
}

impl BoardFrame {
    pub const fn active(&self) -> bool {
        self.changing_focus
            || self.slide.is_some()
            || !self.resolved.is_empty()
            || self.pulse.is_some()
    }

    /// The badge count and how much of the attacked color to paint. When
    /// resolving a conflict, keep the old number just until it fades out.
    pub fn attack(&self, column: usize, count: u32) -> (u32, f32) {
        if let Some((previous, remaining)) = &self.slide {
            let before = previous.board.get_conflicts()[column];
            if before == 0 && count > 0 {
                return (count, 1.0 - remaining);
            }
            if before > 0 && count == 0 {
                return (before, *remaining);
            }
        }
        (count, if count > 0 { 1.0 } else { 0.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use n_queens_problem::{Solver, ga::chromosome::Chromosome};

    fn progress(rows: [u16; 4]) -> Rc<Progress> {
        let board = Chromosome::new(rows.to_vec());
        Rc::new(Progress {
            solver: Solver::Ga,
            iteration: 1,
            iteration_limit: 10,
            restarts: 0,
            stop_reason: (board.get_conflicts_sum() == 0).then_some(StopReason::Solved),
            board,
            swaps: Vec::new(),
            elapsed: Duration::ZERO,
        })
    }

    #[test]
    fn slide_fade_and_success_pulse_expire_independently() {
        let mut motion = BoardMotion::default();
        let now = Instant::now();
        let previous = progress([0, 1, 2, 3]);
        let solved = progress([1, 3, 0, 2]);
        motion.advance(Some(&previous), &solved, true, now);
        let half = motion.frame(now + SLIDE / 2);
        let (origin, remaining) = half.slide.unwrap();
        assert!(Rc::ptr_eq(&origin, &previous));
        assert!((remaining - 0.5).abs() < 0.001);
        assert_eq!(motion.frame(now + SLIDE / 2).attack(0, 0), (3, 0.5));
        let landed = motion.frame(now + SLIDE);
        assert!(landed.slide.is_none());
        assert_eq!(landed.resolved.len(), 4);
        assert!(landed.resolved.iter().all(|(_, a)| *a > 0.0 && *a < 1.0));
        assert!(motion.frame(now + PULSE / 2).pulse.unwrap() > 0.99);
        assert_eq!(motion.frame(now + HIGHLIGHT).resolved, []);
        assert!(!motion.frame(now + PULSE).active());
    }

    #[test]
    fn a_repeated_board_does_not_restart_a_slide_and_new_attacks_cancel_fades() {
        let mut motion = BoardMotion::default();
        let now = Instant::now();
        let all_attacked = progress([0, 1, 2, 3]);
        let some_safe = progress([1, 3, 2, 0]);
        motion.advance(Some(&all_attacked), &some_safe, true, now);
        motion.advance(Some(&some_safe), &some_safe, true, now + SLIDE / 2);
        let frame = motion.frame(now + SLIDE);
        assert!(frame.slide.is_none());
        assert_eq!(
            frame.resolved.iter().map(|(x, _)| *x).collect::<Vec<_>>(),
            [0, 3]
        );
        motion.advance(Some(&some_safe), &all_attacked, true, now + SLIDE);
        assert_eq!(motion.frame(now + SLIDE).resolved, []);
        assert_eq!(motion.frame(now + SLIDE + SLIDE / 2).attack(0, 3), (3, 0.5));
    }

    #[test]
    fn selection_fades_in_and_out_without_delaying_reduced_motion() {
        let mut motion = BoardMotion::default();
        let now = Instant::now();
        assert_eq!(motion.focus(Some(4), now, true), Some(4));
        assert_eq!(motion.frame(now + FOCUS / 2).focus_alpha, 0.5);
        assert_eq!(motion.focus(None, now + FOCUS, true), Some(4));
        assert_eq!(motion.frame(now + FOCUS + FOCUS / 2).focus_alpha, 0.5);
        assert_eq!(motion.focus(None, now + FOCUS * 2, true), None);
        assert_eq!(motion.focus(Some(2), now, false), Some(2));
        assert!(!motion.frame(now).active());
        assert_eq!(motion.focus(None, now, false), None);
    }
}
