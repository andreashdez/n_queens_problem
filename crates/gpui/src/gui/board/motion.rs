//! Short visual transitions between reports from the same run. Solver state,
//! inspection and history always use the latest complete board.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use n_queens_problem::{ga::StopReason, run::Progress};

// Finish a slide before the next report at 10 steps per second.
const SLIDE: Duration = Duration::from_millis(90);
const HIGHLIGHT: Duration = Duration::from_millis(320);
const PULSE: Duration = Duration::from_millis(600);

#[derive(Default)]
pub struct BoardMotion {
    slide: Option<(Instant, Rc<Progress>)>,
    /// Columns that just became safe. A fade can outlast several steps.
    resolved: Vec<(usize, Instant)>,
    solved: Option<Instant>,
}

#[derive(Default)]
pub struct BoardFrame {
    /// Previous board and fraction of the distance still to travel.
    pub slide: Option<(Rc<Progress>, f32)>,
    pub resolved: Vec<(usize, f32)>,
    pub pulse: Option<f32>,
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

    /// Retire each effect on its last redraw, including on paused boards.
    pub fn frame(&mut self, now: Instant) -> BoardFrame {
        let elapsed = |start, duration: Duration| {
            now.duration_since(start).as_secs_f32() / duration.as_secs_f32()
        };
        let mut frame = BoardFrame::default();
        if let Some((start, previous)) = &self.slide {
            let t = elapsed(*start, SLIDE);
            if t < 1.0 {
                frame.slide = Some((Rc::clone(previous), 1.0 - gpui::ease_in_out(t)));
            } else {
                self.slide = None;
            }
        }
        self.resolved.retain(|&(column, start)| {
            let t = elapsed(start, HIGHLIGHT);
            if t < 1.0 {
                frame.resolved.push((column, 1.0 - t));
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
        self.slide.is_some() || !self.resolved.is_empty() || self.pulse.is_some()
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
    }
}
