//! Non-modal actions for a newly finished run, on the line under the board. That
//! line is always there, so a finished run never resizes or moves its board. Replay
//! stays in the playback controls, including after this strip has been dismissed.

use gpui::{Context, Div, FontWeight, ScrollHandle, div, prelude::*, rgb};
use n_queens_problem::{Solver, ga::StopReason, run::RunConfig};

use super::{
    Direction, NQueensApp, Setting, SideTab, Slot, Theme, compact_button, format_elapsed,
    group_digits, outcome, tip,
};

/// Use the same steps and upper bounds as the settings panel, including for
/// limits typed between two of the steps.
fn higher_limit(mut config: RunConfig) -> Option<RunConfig> {
    let setting = match config.solver {
        Solver::Ga => Setting::MaxEpochs,
        Solver::MinConflicts => Setting::MaxPasses,
    };
    setting.step(&mut config, Direction::Up).then_some(config)
}

impl NQueensApp {
    fn comparison_pair(&self) -> Option<[u32; 2]> {
        let current = self.shown_entry?;
        let previous = self
            .runs
            .entries()
            .filter(|entry| entry.id != current)
            .min_by_key(|entry| {
                (
                    entry.config.size != self.config.size,
                    entry.config.solver != self.config.solver,
                )
            })?;
        Some([previous.id, current])
    }

    fn compare_result(&mut self, pair: [u32; 2], cx: &mut Context<Self>) {
        self.focus_mode = false;
        if self.panels.controls_hidden || self.panels.charts_hidden {
            self.panels.controls_hidden = false;
            self.panels.charts_hidden = false;
            self.panels_changed(cx);
        }
        self.show_result = false;
        self.side_scroll = ScrollHandle::new();
        self.show_side_tab(SideTab::History, cx);
        for (slot, id) in Slot::BOTH.into_iter().zip(pair) {
            // pick toggles a slot already holding its target.
            if self.runs.picked(slot) != Some(id) {
                self.runs.pick(slot, id);
            }
        }
        self.show_comparison(cx);
    }

    /// The outcome and what to do next. `hovered` describes the square under the
    /// pointer, in place of the run's length, so the buttons stay where they are.
    pub(super) fn completion_strip(
        &self,
        hovered: Option<String>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Option<Div> {
        if !self.show_result {
            return None;
        }
        let progress = self.progress.as_deref()?;
        let reason = progress.stop_reason?;
        let (status, color) = outcome(reason, theme);
        let unit = match self.config.solver {
            Solver::Ga => "epoch",
            Solver::MinConflicts => "pass",
        };
        let pair = self.comparison_pair();
        let compare_tip = pair.map_or_else(
            || "Finish another run to compare results".to_owned(),
            |[a, b]| format!("Compare run #{a} (A) with this result, #{b} (B)"),
        );
        let retry = if reason == StopReason::EpochLimit {
            higher_limit(self.config)
        } else {
            None
        };
        let next = retry.map_or_else(
            || {
                compact_button(theme, "run-new-seed", "Run new seed", true)
                    .debug_selector(|| "run-new-seed".to_owned())
                    .tooltip(tip(
                        theme,
                        "Start a fresh run with a random seed and the same settings",
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.new_seed(cx);
                        this.run(cx);
                    }))
            },
            |config| {
                let limit = group_digits(config.iteration_limit());
                compact_button(theme, "retry-limit", format!("Retry: {limit}"), true)
                    .debug_selector(|| "retry-limit".to_owned())
                    .tooltip(tip(
                        theme,
                        format!("Raise the {unit} limit to {limit} and rerun from the same seed"),
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.update_config(|current| *current = config, cx);
                        this.run(cx);
                    }))
            },
        );
        Some(
            div()
                .debug_selector(|| "run-result".to_owned())
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .flex_shrink_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color)
                        .child(status),
                )
                .child(div().flex_1().min_w_0().truncate().map(|detail| {
                    if let Some(square) = hovered {
                        detail
                            .debug_selector(|| "hover-readout".to_owned())
                            .text_color(rgb(theme.text))
                            .child(format!("· {square}"))
                    } else {
                        detail.child(format!(
                            "· {unit} {} · {}",
                            group_digits(progress.iteration),
                            format_elapsed(progress.elapsed)
                        ))
                    }
                }))
                .child(next.text_xs())
                .child(
                    compact_button(theme, "compare-result", "Compare", pair.is_some())
                        .text_xs()
                        .debug_selector(|| "compare-result".to_owned())
                        .tooltip(tip(theme, compare_tip))
                        .when_some(pair, |button, pair| {
                            button.on_click(
                                cx.listener(move |this, _, _, cx| this.compare_result(pair, cx)),
                            )
                        }),
                )
                .child(
                    compact_button(theme, "dismiss-result", "×", true)
                        .text_xs()
                        .debug_selector(|| "dismiss-result".to_owned())
                        .tooltip(tip(theme, "Dismiss this summary and keep the result"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_result = false;
                            cx.notify();
                        })),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_uses_the_next_supported_limit_for_the_active_solver_only() {
        for solver in Solver::ALL {
            let mut config = RunConfig::new(solver, 32, 99);
            config.ga.max_epochs = 51;
            config.max_passes = 11;
            let retry = higher_limit(config).unwrap();
            match solver {
                Solver::Ga => config.ga.max_epochs = 100,
                Solver::MinConflicts => config.max_passes = 50,
            }
            assert_eq!(retry, config);
            config.ga.max_epochs = 500_000;
            config.max_passes = 50_000;
            assert_eq!(higher_limit(config), None);
        }
    }
}
