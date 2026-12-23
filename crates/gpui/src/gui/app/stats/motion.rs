//! Only live reports start transitions. The numbers always show the exact step.

use std::time::Duration;

use n_queens_problem::run::Progress;
use web_time::Instant;

use super::{NQueensApp, fraction};
use crate::gui::app::driver::Speed;

const FILL: Duration = Duration::from_millis(90);
const FLASH: Duration = Duration::from_millis(360);

#[derive(Default)]
pub(in crate::gui::app) struct Motion {
    improvement: Option<Instant>,
    fill: Option<(Instant, f32, f32)>,
}

#[derive(Default)]
pub(super) struct Frame {
    pub(super) flash: f32,
    pub(super) budget: Option<f32>,
}

impl Frame {
    pub(super) fn active(&self) -> bool {
        self.flash > 0.0 || self.budget.is_some()
    }
}

impl Motion {
    pub(super) fn frame(&mut self, now: Instant) -> Frame {
        let mut frame = Frame::default();
        if let Some(start) = self.improvement {
            let elapsed = now.duration_since(start);
            if elapsed < FLASH {
                frame.flash = 1.0 - elapsed.div_duration_f32(FLASH);
            } else {
                self.improvement = None;
            }
        }
        if let Some((start, from, to)) = self.fill {
            let elapsed = now.duration_since(start);
            if elapsed < FILL {
                let t = gpui::ease_in_out(elapsed.div_duration_f32(FILL));
                frame.budget = Some((to - from).mul_add(t, from));
            } else {
                self.fill = None;
            }
        }
        frame
    }
}

impl NQueensApp {
    pub(in crate::gui::app) fn animate_stats(&mut self, next: &Progress, now: Instant) {
        let speed = self.playback_speed();
        if speed == Speed::Max {
            self.stat_motion = Motion::default();
            return;
        }
        let previous = self.progress.as_deref();
        let before = previous
            .map(|p| p.board.get_conflicts_sum())
            .or_else(|| self.history.first().map(|sample| sample.best_conflicts));
        if before.is_some_and(|best| next.board.get_conflicts_sum() < best) {
            self.stat_motion.improvement = Some(now);
        }
        let start = previous.map_or(0, |p| p.iteration);
        if speed == Speed::Slow && next.iteration > start {
            let from = self
                .stat_motion
                .frame(now)
                .budget
                .unwrap_or_else(|| fraction(start, next.iteration_limit));
            self.stat_motion.fill =
                Some((now, from, fraction(next.iteration, next.iteration_limit)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext, TestAppContext};
    use n_queens_problem::ga::chromosome::Chromosome;

    #[gpui::test]
    fn only_live_improvements_flash_and_slow_playback_eases_the_budget(cx: &mut TestAppContext) {
        let app = cx.new(NQueensApp::new);
        app.update(cx, NQueensApp::step);
        cx.run_until_parked();
        app.update(cx, |app, cx| {
            let now = cx.background_executor().now();
            let mut next = app.progress.as_deref().unwrap().clone();
            assert!(next.board.get_conflicts_sum() > 0);
            next.board = Chromosome::new(vec![1, 3, 0, 2]);
            next.iteration = 5;
            next.iteration_limit = 10;
            app.animate_report(&next, cx);
            let half = app.stat_motion.frame(now + FILL / 2);
            assert!((half.budget.unwrap() - 0.25).abs() < 0.001);
            assert!(half.flash > 0.0 && half.flash < 1.0);
            let landed = app.stat_motion.frame(now + FILL);
            assert!(landed.budget.is_none() && landed.flash > 0.0);
            assert!(!app.stat_motion.frame(now + FLASH).active());
            app.animate_report(&next, cx);
            app.inspect_sample(Some(app.history[0]), cx);
            assert!(!app.stat_motion.frame(now).active());
            app.return_to_latest();
            app.select_speed(Speed::Medium, cx);
            app.animate_report(&next, cx);
            let fast = app.stat_motion.frame(now);
            assert!(fast.budget.is_none() && fast.flash > 0.0);
            app.select_speed(Speed::Max, cx);
            app.animate_report(&next, cx);
            assert!(!app.stat_motion.frame(now).active());
        });
        cx.update(|cx| cx.set_reduce_motion(true));
        app.update(cx, |app, cx| {
            app.select_speed(Speed::Slow, cx);
            let mut next = app.progress.as_deref().unwrap().clone();
            next.iteration += 1;
            app.animate_report(&next, cx);
            assert!(
                !app.stat_motion
                    .frame(cx.background_executor().now())
                    .active()
            );
        });
    }
}
