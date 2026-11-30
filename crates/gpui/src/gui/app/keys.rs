//! The window's keyboard shortcuts and the actions they trigger.

use gpui::{Context, KeyBinding, prelude::*};
use n_queens_problem::Solver;

use super::{NQueensApp, driver::Speed};
use crate::gui::settings::Direction;

/// The window's keyboard actions.
mod actions {
    #![allow(
        clippy::derive_partial_eq_without_eq,
        reason = "gpui's actions! macro derives only PartialEq."
    )]

    gpui::actions!(
        n_queens,
        [
            /// Run, pause, or resume.
            ToggleRun,
            StepOnce,
            /// Stop a run, or else clear the board's selection.
            StopRun,
            ResetBoard,
            SmallerBoard,
            LargerBoard,
            NewSeed,
            SelectGa,
            SelectMinConflicts,
            SpeedSlow,
            SpeedMedium,
            SpeedFast,
            SpeedMax,
            NextAttackedQueen,
            PreviousAttackedQueen,
        ]
    );
}

use actions::{
    LargerBoard, NewSeed, NextAttackedQueen, PreviousAttackedQueen, ResetBoard, SelectGa,
    SelectMinConflicts, SmallerBoard, SpeedFast, SpeedMax, SpeedMedium, SpeedSlow, StepOnce,
    StopRun, ToggleRun,
};

pub(super) const KEY_CONTEXT: &str = "NQueens";
/// A typed field's context. Its keys are typed into the field, not taken as shortcuts.
pub(super) const FIELD_CONTEXT: &str = "NumberField";

/// The window's keyboard shortcuts. They are listed for the user in [`SHORTCUT_HINT`].
pub fn key_bindings() -> Vec<KeyBinding> {
    let context = Some("NQueens && !NumberField");
    vec![
        KeyBinding::new("space", ToggleRun, context),
        KeyBinding::new("right", StepOnce, context),
        KeyBinding::new("escape", StopRun, context),
        KeyBinding::new("r", ResetBoard, context),
        KeyBinding::new("down", SmallerBoard, context),
        KeyBinding::new("-", SmallerBoard, context),
        KeyBinding::new("up", LargerBoard, context),
        KeyBinding::new("=", LargerBoard, context),
        KeyBinding::new("n", NewSeed, context),
        KeyBinding::new("g", SelectGa, context),
        KeyBinding::new("m", SelectMinConflicts, context),
        KeyBinding::new("1", SpeedSlow, context),
        KeyBinding::new("2", SpeedMedium, context),
        KeyBinding::new("3", SpeedFast, context),
        KeyBinding::new("4", SpeedMax, context),
        KeyBinding::new("tab", NextAttackedQueen, context),
        KeyBinding::new("shift-tab", PreviousAttackedQueen, context),
    ]
}

pub(super) const SHORTCUT_HINT: &str = "Space run/pause · → step · Esc stop/deselect · R reset · ↑↓ size · N new seed · G/M solver · 1–4 speed · Tab next attacked queen";

impl NQueensApp {
    pub(super) fn bind_actions(root: gpui::Div, cx: &Context<Self>) -> gpui::Div {
        root.on_action(cx.listener(|this, _: &ToggleRun, _, cx| this.toggle_run(cx)))
            .on_action(cx.listener(|this, _: &StepOnce, _, cx| this.step(cx)))
            .on_action(cx.listener(|this, _: &StopRun, _, cx| this.escape(cx)))
            .on_action(cx.listener(|this, _: &ResetBoard, _, cx| this.reset(cx)))
            .on_action(cx.listener(|this, _: &SmallerBoard, _, cx| {
                this.resize(Direction::Down, cx);
            }))
            .on_action(cx.listener(|this, _: &LargerBoard, _, cx| this.resize(Direction::Up, cx)))
            .on_action(cx.listener(|this, _: &NewSeed, _, cx| this.new_seed(cx)))
            .on_action(cx.listener(|this, _: &SelectGa, _, cx| this.select_solver(Solver::Ga, cx)))
            .on_action(cx.listener(|this, _: &SelectMinConflicts, _, cx| {
                this.select_solver(Solver::MinConflicts, cx);
            }))
            .on_action(cx.listener(|this, _: &SpeedSlow, _, cx| this.select_speed(Speed::Slow, cx)))
            .on_action(cx.listener(|this, _: &SpeedMedium, _, cx| {
                this.select_speed(Speed::Medium, cx);
            }))
            .on_action(cx.listener(|this, _: &SpeedFast, _, cx| this.select_speed(Speed::Fast, cx)))
            .on_action(cx.listener(|this, _: &SpeedMax, _, cx| this.select_speed(Speed::Max, cx)))
            .on_action(cx.listener(|this, _: &NextAttackedQueen, _, cx| {
                this.select_attacked_queen(true, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousAttackedQueen, _, cx| {
                this.select_attacked_queen(false, cx);
            }))
    }
}
