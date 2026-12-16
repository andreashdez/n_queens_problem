//! Best conflicts and the improvement up to the displayed epoch or pass.

use std::ops::RangeInclusive;

use gpui::{FontWeight, SharedString, div, prelude::*, px, rgb};
use n_queens_problem::Solver;

use super::NQueensApp;
use crate::gui::{
    theme::Theme,
    widgets::{group_digits, stat_card, tip},
};

pub(super) const CAPTION_HEIGHT: f32 = 16.0;

impl NQueensApp {
    pub(super) fn conflict_stat(&self, theme: &'static Theme) -> impl IntoElement {
        // A preview's board may still be loading, or cached at an earlier
        // iteration on the same plateau. The cursor knows both values already.
        let best = self
            .timeline
            .target
            .map(|sample| sample.best_conflicts)
            .or_else(|| {
                self.displayed()
                    .map(|progress| progress.board.get_conflicts_sum())
            });
        let color = if best == Some(0) {
            theme.solved
        } else {
            theme.text
        };
        let decrease = self.history.first().zip(best).and_then(|(start, best)| {
            // Old saved runs may start after iteration zero.
            let bound = if start.iteration == 0 { "" } else { "≥" };
            (start.best_conflicts > best)
                .then(|| format!("↓ {bound}{}", group_digits(start.best_conflicts - best)))
        });
        let caption = match self.displayed_iteration().zip(best) {
            None => SharedString::from(""),
            Some((0, _)) => "Starting board".into(),
            // Both solvers stop immediately at zero, even if the previous
            // saved sample was many iterations ago.
            Some((_, 0)) => "New best".into(),
            Some((iteration, best)) => self
                .history
                .unchanged_at(iteration, best)
                .map_or_else(|| "—".into(), |age| plateau_text(self.config.solver, age)),
        };
        stat_card(theme, "Best conflicts")
            .bg(rgb(theme.panel))
            .whitespace_nowrap()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .h(px(24.0))
                    .child(
                        div()
                            .text_xl()
                            .line_height(px(24.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(color))
                            .child(best.map_or_else(|| "—".to_owned(), group_digits)),
                    )
                    .when_some(decrease, |row, decrease| {
                        row.child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme.solved))
                                .child(decrease),
                        )
                    }),
            )
            .child(
                div()
                    .h(px(CAPTION_HEIGHT))
                    .line_height(px(CAPTION_HEIGHT))
                    .text_size(px(11.0))
                    .text_color(rgb(theme.muted_text))
                    .child(caption),
            )
            .id("conflict-stat")
            .tooltip(tip(
                theme,
                "↓ shows the decrease from the starting board. Flat counts epochs or passes \
                 without a new best. ≥ and ≤ mark bounds when history skips steps.",
            ))
    }
}

fn plateau_text(solver: Solver, age: RangeInclusive<u32>) -> SharedString {
    let (min, max) = age.into_inner();
    let (bound, count) = match (min, max) {
        (0, 0) => return "New best".into(),
        (0, _) => ("≤", max),
        _ if min == max => ("", min),
        _ => ("≥", min),
    };
    let unit = match (solver, count) {
        (Solver::Ga, 1) => "epoch",
        (Solver::Ga, _) => "epochs",
        (Solver::MinConflicts, 1) => "pass",
        (Solver::MinConflicts, _) => "passes",
    };
    format!("Flat: {bound}{} {unit}", group_digits(count)).into()
}
