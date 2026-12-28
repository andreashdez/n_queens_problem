//! Fixed slots keep the next action under the pointer as playback changes phase.

use gpui::{Context, Div, FontWeight, Stateful, div, prelude::*, px, rgb};
use n_queens_problem::Solver;

use super::{Dropdown, Hinted, NQueensApp, Row, Theme, button_base, icons, separator, tool_button};
use crate::gui::{
    app::driver::{Drive, Phase, Request, Speed},
    widgets::group_digits,
};

impl NQueensApp {
    pub(super) fn playback_controls(
        &self,
        wide: bool,
        tight: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let can_step = self.can_step();
        let stoppable = !self.is_idle() && self.request != Some(Request::Stop);
        let can_reset = self.can_reset();
        let step_tip = if self.is_paused() {
            "Take one step (→)"
        } else if can_step {
            "Step to the starting board, paused (→)"
        } else {
            "Pause the run to step through it (→)"
        };
        let stop_hint = if self.timeline.inspecting() && stoppable {
            "Stop playback. Esc returns to the latest board."
        } else if self.replay.is_some() {
            "End replay and return to the original result (Esc)"
        } else if stoppable {
            "Stop the run and keep its board (Esc)"
        } else if self.request == Some(Request::Stop) {
            "Stopping…"
        } else {
            "No run to stop (Esc)"
        };
        let reset_tip = if !can_reset {
            "Reset (R) · the board is already clear"
        } else if self.is_idle() || self.replay.is_some() {
            "Reset the board (R)"
        } else {
            "Reset the board; the run is kept in history as stopped (R)"
        };
        let stop_or_replay = if self.can_replay() {
            tool_button(theme, "replay", "Replay", icons::REPLAY, true, false)
                .when(wide, |button| button.child("Replay"))
                .hint(
                    theme,
                    "Replay without adding to history (⇧R). Max replays at 10 steps/s.",
                )
                .on_click(cx.listener(|this, _, _, cx| this.replay(cx)))
        } else {
            tool_button(theme, "stop", "Stop", icons::STOP, stoppable, false)
                .when(wide, |button| button.child("Stop"))
                .hint(theme, stop_hint)
                .when(stoppable, |button| {
                    button.on_click(cx.listener(|this, _, _, cx| this.stop(cx)))
                })
        };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(3.0))
            .child(self.primary(tight, theme, cx))
            .child(
                tool_button(theme, "step", "Step", icons::STEP, can_step, false)
                    .when(wide, |button| button.child("Step"))
                    .hint(theme, step_tip)
                    .when(can_step, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| this.step(cx)))
                    }),
            )
            .child(stop_or_replay.when(wide, |button| button.w(px(86.0))))
            .child(
                tool_button(theme, "reset", "Reset", icons::RESET, can_reset, false)
                    .when(wide, |button| button.child("Reset"))
                    .hint(theme, reset_tip)
                    .when(can_reset, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| this.reset(cx)))
                    }),
            )
            .child(separator(theme))
            .child(self.speed_picker(theme, cx))
    }

    fn primary(&self, tight: bool, theme: &'static Theme, cx: &Context<Self>) -> Stateful<Div> {
        let (icon, label, hint) = match self.phase {
            Phase::Idle => (
                icons::PLAY,
                "Run",
                "Start a run with these settings (Space)",
            ),
            Phase::Paused(_) => (icons::PLAY, "Resume", "Resume the run (Space)"),
            Phase::Driving {
                mode: Drive::Play, ..
            } => (
                icons::PAUSE,
                "Pause",
                match self.request {
                    None => "Pause the run (Space)",
                    Some(Request::Pause) => "Pausing…",
                    Some(Request::Stop) => "Stopping…",
                },
            ),
            Phase::Driving {
                mode: Drive::Step, ..
            } => (icons::PLAY, "Run", "Stepping…"),
        };
        let enabled = self.can_step() || (self.is_playing() && self.request.is_none());
        button_base(theme, "primary", label, enabled)
            .w(px(if tight { 44.0 } else { 94.0 }))
            .bg(rgb(theme.accent))
            .text_color(rgb(theme.on_accent))
            .font_weight(FontWeight::SEMIBOLD)
            .child(icon.paint(theme.on_accent))
            .when(!tight, |button| button.child(label))
            .hint(theme, hint)
            .when(!enabled, |button| button.opacity(0.5))
            .when(enabled, |button| {
                button
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(theme.accent_hover)))
                    .active(move |style| style.bg(rgb(theme.accent)))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_run(cx)))
            })
    }

    fn speed_picker(&self, theme: &'static Theme, cx: &Context<Self>) -> Stateful<Div> {
        let iterations = match self.config.solver {
            Solver::Ga => "epochs",
            Solver::MinConflicts => "passes",
        };
        let open = self.is_open(Dropdown::Speed);
        let toggle = button_base(theme, "speed", "Playback speed", true)
            .aria_value(self.playback_speed().label())
            .w(px(70.0))
            .cursor_pointer()
            .when(open, |button| {
                button
                    .bg(rgb(theme.accent).alpha(0.14))
                    .text_color(rgb(theme.changed_text))
            })
            .hover(move |style| style.bg(rgb(theme.button_hover)))
            .child(self.playback_speed().label())
            .child(icons::DOWN.paint(if open {
                theme.changed_text
            } else {
                theme.muted_text
            }));
        let rows = Speed::ALL
            .into_iter()
            .zip(["1", "2", "3", "4"])
            .map(|(speed, key)| {
                let label = speed.steps_per_second().map_or_else(
                    || "As fast as possible".into(),
                    |rate| format!("At most {} {iterations} a second", group_digits(rate)).into(),
                );
                Row {
                    label,
                    shortcut: Some(key),
                }
            });
        self.dropdown(
            Dropdown::Speed,
            toggle,
            "Playback speed (1–4)",
            rows,
            theme,
            cx,
        )
    }
}
