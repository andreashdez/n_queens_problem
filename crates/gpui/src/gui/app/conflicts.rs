//! Best conflicts and the improvement up to the displayed epoch or pass.

use std::ops::RangeInclusive;

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px, rgb};
use n_queens_problem::Solver;

use super::{NQueensApp, toolbar::icons};
use crate::gui::{theme::Theme, widgets::group_digits};

impl NQueensApp {
    /// A preview's board may still be loading, or cached at an earlier iteration on
    /// the same plateau. The cursor knows both values already.
    pub(super) fn displayed_best(&self) -> Option<u32> {
        self.timeline
            .target
            .map(|sample| sample.best_conflicts)
            .or_else(|| {
                self.displayed()
                    .map(|progress| progress.board.get_conflicts_sum())
            })
    }

    pub(super) fn conflict_stat(&self, theme: &Theme, flash: f32) -> Div {
        let best = self.displayed_best();
        let color = match best {
            None => theme.disabled_text,
            Some(0) => theme.solved,
            Some(_) => theme.text,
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
        // Leave room for both numbers on unusually dense starting boards.
        let large = best.is_some_and(|count| count >= 10_000) && decrease.is_some();
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .h(px(26.0))
                    .rounded_md()
                    .when(flash > 0.0, |row| {
                        row.bg(rgb(theme.solved).alpha(0.22 * flash))
                    })
                    .when(best == Some(0), |row| {
                        row.child(icons::CHECK.paint(theme.solved))
                    })
                    .child(
                        div()
                            .text_size(px(if large { 14.0 } else { 21.0 }))
                            .line_height(px(26.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(color))
                            .child(best.map_or_else(|| "—".to_owned(), group_digits)),
                    )
                    .when_some(decrease, |row, decrease| {
                        row.child(
                            div()
                                .text_size(px(if large { 10.0 } else { 12.0 }))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme.solved))
                                .child(decrease),
                        )
                    }),
            )
            .child(
                div()
                    .line_height(px(16.0))
                    .text_size(px(if caption.len() > 20 { 10.0 } else { 11.0 }))
                    .text_color(rgb(theme.muted_text))
                    .child(caption),
            )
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
