//! Non-modal actions for a newly finished run, at the end of the line under the board.
//! That line is always there, so a finished run never resizes or moves its board. The
//! statistics say how the run ended, and Replay stays in the playback controls.

use gpui::{Context, Div, ScrollHandle, div, prelude::*};
use n_queens_problem::{Solver, ga::StopReason, run::RunConfig};

use super::{
    Direction, Hinted, NQueensApp, Panel, Setting, SideTab, Slot, Theme, compact_button,
    group_digits, toolbar::close_button,
};

/// The height these buttons' text gives them.
const BUTTON_HEIGHT: f32 = 21.5;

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
        // The comparison opens the charts, which a drawer shows alone.
        if !self.is_compact() {
            self.reveal_panel(Panel::Controls, cx);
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

    /// What to do next with the run that just ended.
    pub(super) fn result_actions(&self, theme: &'static Theme, cx: &Context<Self>) -> Option<Div> {
        if !self.show_result {
            return None;
        }
        let reason = self.progress.as_deref()?.stop_reason?;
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
                    .hint(
                        theme,
                        "Start a fresh run with a random seed and the same settings",
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.new_seed(cx);
                        this.run(cx);
                    }))
            },
            |config| {
                let limit = group_digits(config.iteration_limit());
                compact_button(theme, "retry-limit", format!("Retry: {limit}"), true)
                    .debug_selector(|| "retry-limit".to_owned())
                    .hint(
                        theme,
                        format!("Raise the {unit} limit to {limit} and rerun from the same seed"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.update_config(|current| *current = config, cx);
                        this.run(cx);
                    }))
            },
        );
        Some(
            div()
                .debug_selector(|| "run-result".to_owned())
                .ml_auto()
                .flex()
                .flex_shrink_0()
                .items_stretch()
                .gap_1()
                .child(next.text_xs())
                .child(
                    compact_button(theme, "compare-result", "Compare", pair.is_some())
                        .text_xs()
                        .debug_selector(|| "compare-result".to_owned())
                        .hint(theme, compare_tip)
                        .when_some(pair, |button, pair| {
                            button.on_click(
                                cx.listener(move |this, _, _, cx| this.compare_result(pair, cx)),
                            )
                        }),
                )
                .child(
                    close_button(
                        theme,
                        "dismiss-result",
                        "Hide result actions",
                        BUTTON_HEIGHT,
                        theme.muted_text,
                    )
                    .hint(theme, "Hide these buttons and keep the result")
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
