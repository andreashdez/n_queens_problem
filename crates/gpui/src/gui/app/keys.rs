//! The window's actions: their keyboard shortcuts and the menu bar that lists them.
//!
//! An action that does not apply right now, such as changing the board size during
//! a run, has no handler, so its menu item is greyed out and its shortcut does nothing.

use gpui::{Context, KeyBinding, Menu, MenuItem, prelude::*};
use n_queens_problem::Solver;

use super::{NQueensApp, driver::Speed};
use crate::gui::{
    number_input, presets::Preset, settings::Direction, theme::ThemeChoice,
    widgets::SEGMENTED_CONTEXT,
};

/// The window's actions.
pub(super) mod actions {
    #![allow(
        clippy::derive_partial_eq_without_eq,
        reason = "gpui's actions! macro derives only PartialEq."
    )]

    gpui::actions!(
        n_queens,
        [
            Quit,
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
            ShowWholeBoard,
            ExportCsv,
            CopyCliCommand,
            ThemeSystem,
            ThemeDark,
            ThemeLight,
            RunBatch,
            CancelBatch,
            PresetDemo,
            PresetRecommended,
            PresetHybrid,
            PresetLargeBoard,
            PresetMinConflicts,
            PresetHugeBoard,
            /// Highlight the row above in the open dropdown.
            HighlightPrevious,
            /// Highlight the row below in the open dropdown.
            HighlightNext,
            /// Pick the highlighted row and close the dropdown.
            PickHighlighted,
            /// Close the dropdown without changing anything.
            CloseDropdown,
            /// Select the tab to the left in the focused tab strip.
            PreviousTab,
            /// Select the tab to the right in the focused tab strip.
            NextTab,
        ]
    );
}

pub use actions::Quit;
use actions::{
    CancelBatch, CloseDropdown, CopyCliCommand, ExportCsv, HighlightNext, HighlightPrevious,
    LargerBoard, NewSeed, NextAttackedQueen, NextTab, PickHighlighted, PresetDemo, PresetHugeBoard,
    PresetHybrid, PresetLargeBoard, PresetMinConflicts, PresetRecommended, PreviousAttackedQueen,
    PreviousTab, ResetBoard, RunBatch, SelectGa, SelectMinConflicts, ShowWholeBoard, SmallerBoard,
    SpeedFast, SpeedMax, SpeedMedium, SpeedSlow, StepOnce, StopRun, ThemeDark, ThemeLight,
    ThemeSystem, ToggleRun,
};

pub(super) const KEY_CONTEXT: &str = "NQueens";
/// An open dropdown list's context. It takes the arrows, Enter, Space, and Esc.
pub(super) const DROPDOWN_CONTEXT: &str = "Dropdown";

/// The window's keyboard shortcuts, and the keys of its number fields, dropdowns, and
/// tab strips. The menus show the shortcuts, and [`SHORTCUT_HINT`] repeats the most used.
pub fn key_bindings() -> Vec<KeyBinding> {
    // Keys without a modifier would be typed into a field or move through a dropdown
    // instead.
    let context = Some("NQueens && !NumberField && !Dropdown");
    let dropdown = Some(DROPDOWN_CONTEXT);
    let tabs = Some(SEGMENTED_CONTEXT);
    let shortcuts = [
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("space", ToggleRun, context),
        // A focused tab strip takes → to move right, keeping the other shortcuts.
        KeyBinding::new(
            "right",
            StepOnce,
            Some("NQueens && !NumberField && !Dropdown && !Segmented"),
        ),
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
        KeyBinding::new("cmd-e", ExportCsv, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-shift-c", CopyCliCommand, Some(KEY_CONTEXT)),
        KeyBinding::new("up", HighlightPrevious, dropdown),
        KeyBinding::new("down", HighlightNext, dropdown),
        KeyBinding::new("enter", PickHighlighted, dropdown),
        KeyBinding::new("space", PickHighlighted, dropdown),
        KeyBinding::new("escape", CloseDropdown, dropdown),
        KeyBinding::new("left", PreviousTab, tabs),
        KeyBinding::new("right", NextTab, tabs),
    ];
    shortcuts
        .into_iter()
        .chain(number_input::key_bindings())
        .collect()
}

/// What the line under the board says while it has nothing else to explain.
pub(super) const SHORTCUT_HINT: &str =
    "Space runs or pauses · → steps · Esc stops · every shortcut is in the menus";

/// The menu bar: every action, with its shortcut.
pub fn menus() -> Vec<Menu> {
    vec![
        Menu::new("N-Queens").items([MenuItem::action("Quit N-Queens", Quit)]),
        Menu::new("File").items([MenuItem::action("Export CSV…", ExportCsv)]),
        Menu::new("Edit").items([MenuItem::action("Copy CLI Command", CopyCliCommand)]),
        Menu::new("Run").items([
            MenuItem::action("Run, Pause, or Resume", ToggleRun),
            MenuItem::action("Step", StepOnce),
            MenuItem::action("Stop", StopRun),
            MenuItem::action("Reset Board", ResetBoard),
            MenuItem::separator(),
            MenuItem::action("Genetic Algorithm", SelectGa),
            MenuItem::action("Min-Conflicts", SelectMinConflicts),
            MenuItem::action("Larger Board", LargerBoard),
            MenuItem::action("Smaller Board", SmallerBoard),
            MenuItem::action("New Seed", NewSeed),
            MenuItem::submenu(Menu::new("Presets").items([
                MenuItem::action(Preset::Demo.label(), PresetDemo),
                MenuItem::action(Preset::Recommended.label(), PresetRecommended),
                MenuItem::action(Preset::Hybrid.label(), PresetHybrid),
                MenuItem::action(Preset::LargeBoard.label(), PresetLargeBoard),
                MenuItem::action(Preset::MinConflicts.label(), PresetMinConflicts),
                MenuItem::action(Preset::HugeBoard.label(), PresetHugeBoard),
            ])),
            MenuItem::separator(),
            MenuItem::action("At Most 10 Steps a Second", SpeedSlow),
            MenuItem::action("At Most 100 Steps a Second", SpeedMedium),
            MenuItem::action("At Most 1,000 Steps a Second", SpeedFast),
            MenuItem::action("Full Speed", SpeedMax),
            MenuItem::separator(),
            MenuItem::action("Run Batch", RunBatch),
            MenuItem::action("Cancel Batch", CancelBatch),
        ]),
        Menu::new(VIEW_MENU).items([
            MenuItem::action("Next Attacked Queen", NextAttackedQueen),
            MenuItem::action("Previous Attacked Queen", PreviousAttackedQueen),
            MenuItem::action("Show Whole Board", ShowWholeBoard),
            MenuItem::separator(),
            MenuItem::action(theme_item(ThemeChoice::System), ThemeSystem),
            MenuItem::action(theme_item(ThemeChoice::Dark), ThemeDark),
            MenuItem::action(theme_item(ThemeChoice::Light), ThemeLight),
        ]),
    ]
}

const VIEW_MENU: &str = "View";

/// A theme's item in the View menu.
const fn theme_item(choice: ThemeChoice) -> &'static str {
    match choice {
        ThemeChoice::System => "System Theme",
        ThemeChoice::Dark => "Dark Theme",
        ThemeChoice::Light => "Light Theme",
    }
}

/// Puts a checkmark beside `choice` in the View menu and clears the other themes'.
/// gpui's menus have no checked state, so this sets it on the native menu items,
/// which gpui builds once and leaves alone. Off the main thread, as in tests, there
/// is no menu to mark.
#[cfg(target_os = "macos")]
pub(super) fn check_theme(choice: ThemeChoice) {
    use objc2_app_kit::{NSApplication, NSControlStateValueOff, NSControlStateValueOn};
    use objc2_foundation::{MainThreadMarker, NSString};

    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let Some(view) = NSApplication::sharedApplication(main_thread)
        .mainMenu()
        .and_then(|menu| menu.itemWithTitle(&NSString::from_str(VIEW_MENU)))
        .and_then(|item| item.submenu())
    else {
        return;
    };
    for theme in ThemeChoice::ALL {
        if let Some(item) = view.itemWithTitle(&NSString::from_str(theme_item(theme))) {
            item.setState(if theme == choice {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
        }
    }
}

/// Other platforms show no menu bar.
#[cfg(not(target_os = "macos"))]
pub(super) const fn check_theme(_: ThemeChoice) {}

impl NQueensApp {
    /// Handles the actions that apply now.
    pub(super) fn bind_actions(&self, root: gpui::Div, cx: &Context<Self>) -> gpui::Div {
        let idle = self.is_idle();
        let has_conflicts = self
            .progress
            .as_ref()
            .is_some_and(|progress| progress.board.get_conflicts_sum() > 0);
        root.on_action(cx.listener(|this, _: &ToggleRun, _, cx| this.toggle_run(cx)))
            .on_action(cx.listener(|this, _: &StopRun, _, cx| this.escape(cx)))
            .when(self.can_step(), |root| {
                root.on_action(cx.listener(|this, _: &StepOnce, _, cx| this.step(cx)))
            })
            .when(self.can_reset(), |root| {
                root.on_action(cx.listener(|this, _: &ResetBoard, _, cx| this.reset(cx)))
            })
            .when(idle, |root| {
                root.on_action(cx.listener(|this, _: &SmallerBoard, _, cx| {
                    this.resize(Direction::Down, cx);
                }))
                .on_action(cx.listener(|this, _: &LargerBoard, _, cx| {
                    this.resize(Direction::Up, cx);
                }))
                .on_action(cx.listener(|this, _: &NewSeed, _, cx| this.new_seed(cx)))
                .on_action(cx.listener(|this, _: &SelectGa, _, cx| {
                    this.select_solver(Solver::Ga, cx);
                }))
                .on_action(cx.listener(|this, _: &SelectMinConflicts, _, cx| {
                    this.select_solver(Solver::MinConflicts, cx);
                }))
                .map(|root| on_preset::<PresetDemo>(root, Preset::Demo, cx))
                .map(|root| on_preset::<PresetRecommended>(root, Preset::Recommended, cx))
                .map(|root| on_preset::<PresetHybrid>(root, Preset::Hybrid, cx))
                .map(|root| on_preset::<PresetLargeBoard>(root, Preset::LargeBoard, cx))
                .map(|root| on_preset::<PresetMinConflicts>(root, Preset::MinConflicts, cx))
                .map(|root| on_preset::<PresetHugeBoard>(root, Preset::HugeBoard, cx))
            })
            .on_action(cx.listener(|this, _: &SpeedSlow, _, cx| this.select_speed(Speed::Slow, cx)))
            .on_action(cx.listener(|this, _: &SpeedMedium, _, cx| {
                this.select_speed(Speed::Medium, cx);
            }))
            .on_action(cx.listener(|this, _: &SpeedFast, _, cx| this.select_speed(Speed::Fast, cx)))
            .on_action(cx.listener(|this, _: &SpeedMax, _, cx| this.select_speed(Speed::Max, cx)))
            .when(has_conflicts, |root| {
                root.on_action(cx.listener(|this, _: &NextAttackedQueen, _, cx| {
                    this.select_attacked_queen(true, cx);
                }))
                .on_action(cx.listener(
                    |this, _: &PreviousAttackedQueen, _, cx| {
                        this.select_attacked_queen(false, cx);
                    },
                ))
            })
            .when(!self.viewport().is_full(), |root| {
                root.on_action(cx.listener(|this, _: &ShowWholeBoard, _, cx| {
                    this.show_whole_board(cx);
                }))
            })
            .when(self.can_export(), |root| {
                root.on_action(cx.listener(|this, _: &ExportCsv, _, cx| this.export_csv(cx)))
            })
            .when(!self.batch.is_running(), |root| {
                root.on_action(cx.listener(|this, _: &RunBatch, _, cx| this.start_batch(cx)))
            })
            .when(self.batch.can_cancel(), |root| {
                root.on_action(cx.listener(|this, _: &CancelBatch, _, cx| this.cancel_batch(cx)))
            })
            .on_action(cx.listener(|this, _: &CopyCliCommand, _, cx| this.copy_cli_command(cx)))
            .on_action(cx.listener(|this, _: &ThemeSystem, _, cx| {
                this.select_theme(ThemeChoice::System, cx);
            }))
            .on_action(cx.listener(|this, _: &ThemeDark, _, cx| {
                this.select_theme(ThemeChoice::Dark, cx);
            }))
            .on_action(cx.listener(|this, _: &ThemeLight, _, cx| {
                this.select_theme(ThemeChoice::Light, cx);
            }))
    }
}

/// Applies `preset` when action `A` fires.
fn on_preset<A: gpui::Action>(
    root: gpui::Div,
    preset: Preset,
    cx: &Context<NQueensApp>,
) -> gpui::Div {
    root.on_action(cx.listener(move |this, _: &A, _, cx| this.apply_preset(preset, cx)))
}
