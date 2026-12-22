//! The window's actions: their keyboard shortcuts and the menu bar that lists them.
//!
//! An action that does not apply right now, such as changing the board size during
//! a run, has no handler, so its menu item is greyed out and its shortcut does nothing.

use gpui::{Context, KeyBinding, Menu, MenuItem, prelude::*};
use n_queens_problem::Solver;

use super::{NQueensApp, Panel, driver::Speed};
use crate::gui::{
    number_input,
    presets::Preset,
    settings::Direction,
    theme::{BoardTheme, ThemeChoice},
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
            ReplayRun,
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
            ZoomIn,
            ZoomOut,
            ShowWholeBoard,
            ToggleFocusMode,
            ToggleControls,
            ToggleCharts,
            ExportCsv,
            CopyCliCommand,
            ThemeSystem,
            ThemeDark,
            ThemeLight,
            BoardWalnut,
            BoardSage,
            BoardSlate,
            BoardMaple,
            BoardGraphite,
            BoardMidnight,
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
            /// Move left in the appearance gallery.
            HighlightLeft,
            /// Move right in the gallery or open a custom preset's actions.
            HighlightRight,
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
    BoardGraphite, BoardMaple, BoardMidnight, BoardSage, BoardSlate, BoardWalnut, CancelBatch,
    CloseDropdown, CopyCliCommand, ExportCsv, HighlightLeft, HighlightNext, HighlightPrevious,
    HighlightRight, LargerBoard, NewSeed, NextAttackedQueen, NextTab, PickHighlighted, PresetDemo,
    PresetHugeBoard, PresetHybrid, PresetLargeBoard, PresetMinConflicts, PresetRecommended,
    PreviousAttackedQueen, PreviousTab, ReplayRun, ResetBoard, RunBatch, SelectGa,
    SelectMinConflicts, ShowWholeBoard, SmallerBoard, SpeedFast, SpeedMax, SpeedMedium, SpeedSlow,
    StepOnce, StopRun, ThemeDark, ThemeLight, ThemeSystem, ToggleCharts, ToggleControls,
    ToggleFocusMode, ToggleRun, ZoomIn, ZoomOut,
};

pub(super) const KEY_CONTEXT: &str = "NQueens";
/// An open dropdown list's context. It takes the arrows, Enter, Space, and Esc.
pub(super) const DROPDOWN_CONTEXT: &str = "Dropdown";

/// The window's keyboard shortcuts, and the keys of its number fields, dropdowns, and
/// tab strips. The menus show the shortcuts.
pub fn key_bindings() -> Vec<KeyBinding> {
    // Keys without a modifier would be typed into a field or move through a dropdown
    // instead.
    let context = Some("NQueens && !NumberField && !Dropdown && !PresetDialog");
    let dropdown = Some(DROPDOWN_CONTEXT);
    let tabs = Some(SEGMENTED_CONTEXT);
    let shortcuts = [
        KeyBinding::new("escape", number_input::Cancel, Some("PresetDialog")),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("space", ToggleRun, context),
        // A focused tab strip takes → to move right, keeping the other shortcuts.
        KeyBinding::new(
            "right",
            StepOnce,
            Some("NQueens && !NumberField && !Dropdown && !PresetDialog && !Segmented"),
        ),
        KeyBinding::new("escape", StopRun, context),
        KeyBinding::new("r", ResetBoard, context),
        KeyBinding::new("shift-r", ReplayRun, context),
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
        KeyBinding::new("cmd-=", ZoomIn, context),
        KeyBinding::new("cmd--", ZoomOut, context),
        KeyBinding::new("cmd-0", ShowWholeBoard, context),
        KeyBinding::new("f", ToggleFocusMode, context),
        KeyBinding::new("tab", NextAttackedQueen, context),
        KeyBinding::new("shift-tab", PreviousAttackedQueen, context),
        KeyBinding::new("cmd-e", ExportCsv, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-shift-c", CopyCliCommand, Some(KEY_CONTEXT)),
        KeyBinding::new("up", HighlightPrevious, dropdown),
        KeyBinding::new("down", HighlightNext, dropdown),
        KeyBinding::new("left", HighlightLeft, dropdown),
        KeyBinding::new("right", HighlightRight, dropdown),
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

/// The menu bar: every action, with its shortcut.
pub fn menus() -> Vec<Menu> {
    vec![
        Menu::new("N-Queens").items([MenuItem::action("Quit N-Queens", Quit)]),
        Menu::new("File").items([MenuItem::action("Export CSV…", ExportCsv)]),
        Menu::new("Edit").items([MenuItem::action("Copy CLI Command", CopyCliCommand)]),
        Menu::new("Run").items([
            MenuItem::action("Run, Pause, or Resume", ToggleRun),
            MenuItem::action("Step", StepOnce),
            MenuItem::action("Replay", ReplayRun),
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
            MenuItem::action(SHOW_CONTROLS, ToggleControls),
            MenuItem::action(SHOW_CHARTS, ToggleCharts),
            MenuItem::action("Toggle Focus Mode", ToggleFocusMode),
            MenuItem::separator(),
            MenuItem::action("Next Attacked Queen", NextAttackedQueen),
            MenuItem::action("Previous Attacked Queen", PreviousAttackedQueen),
            MenuItem::action("Zoom In", ZoomIn),
            MenuItem::action("Zoom Out", ZoomOut),
            MenuItem::action("Show Whole Board", ShowWholeBoard),
            MenuItem::separator(),
            MenuItem::action(theme_item(ThemeChoice::System), ThemeSystem),
            MenuItem::action(theme_item(ThemeChoice::Dark), ThemeDark),
            MenuItem::action(theme_item(ThemeChoice::Light), ThemeLight),
            MenuItem::separator(),
            MenuItem::action(board_item(BoardTheme::Walnut), BoardWalnut),
            MenuItem::action(board_item(BoardTheme::Sage), BoardSage),
            MenuItem::action(board_item(BoardTheme::Slate), BoardSlate),
            MenuItem::action(board_item(BoardTheme::Maple), BoardMaple),
            MenuItem::action(board_item(BoardTheme::Graphite), BoardGraphite),
            MenuItem::action(board_item(BoardTheme::Midnight), BoardMidnight),
        ]),
    ]
}

const VIEW_MENU: &str = "View";
const SHOW_CONTROLS: &str = "Show Controls";
const SHOW_CHARTS: &str = "Show Charts";

/// A theme's item in the View menu.
const fn theme_item(choice: ThemeChoice) -> &'static str {
    match choice {
        ThemeChoice::System => "System Theme",
        ThemeChoice::Dark => "Dark Theme",
        ThemeChoice::Light => "Light Theme",
    }
}

const fn board_item(choice: BoardTheme) -> &'static str {
    match choice {
        BoardTheme::Walnut => "Walnut Board",
        BoardTheme::Sage => "Sage Board",
        BoardTheme::Slate => "Slate Board",
        BoardTheme::Maple => "Maple Board",
        BoardTheme::Graphite => "Graphite Board",
        BoardTheme::Midnight => "Midnight Board",
    }
}

/// Checks the preferred panels and active themes in the View menu.
/// gpui's menus have no checked state, so this sets it on the native menu items,
/// which gpui builds once and leaves alone. Off the main thread, as in tests, there
/// is no menu to mark.
#[cfg(target_os = "macos")]
pub(super) fn check_view_menu(app: &NQueensApp) {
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
    let panels = [
        (SHOW_CONTROLS, !app.panels.controls_hidden),
        (SHOW_CHARTS, !app.panels.charts_hidden),
    ];
    let themes = ThemeChoice::ALL.map(|theme| (theme_item(theme), theme == app.theme_choice));
    let boards = BoardTheme::ALL.map(|theme| (board_item(theme), theme == app.board_theme));
    for (name, checked) in panels.into_iter().chain(themes).chain(boards) {
        if let Some(item) = view.itemWithTitle(&NSString::from_str(name)) {
            item.setState(if checked {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
        }
    }
}

/// Other platforms show no menu bar.
#[cfg(not(target_os = "macos"))]
pub(super) const fn check_view_menu(_: &NQueensApp) {}

impl NQueensApp {
    /// Handles the actions that apply now.
    pub(super) fn bind_actions(&self, root: gpui::Div, cx: &Context<Self>) -> gpui::Div {
        if self.custom_presets.dialog_open() {
            return root;
        }
        let idle = self.is_idle();
        root.on_action(cx.listener(|this, _: &ToggleRun, _, cx| this.toggle_run(cx)))
            .on_action(cx.listener(|this, _: &StopRun, _, cx| this.escape(cx)))
            .on_action(cx.listener(|this, _: &ToggleFocusMode, window, cx| {
                this.toggle_focus_mode(window, cx);
            }))
            .when(!self.focus_mode, |root| {
                root.on_action(cx.listener(|this, _: &ToggleControls, window, cx| {
                    this.toggle_panel(Panel::Controls, window, cx);
                }))
                .on_action(cx.listener(|this, _: &ToggleCharts, window, cx| {
                    this.toggle_panel(Panel::Charts, window, cx);
                }))
            })
            .when(self.can_step(), |root| {
                root.on_action(cx.listener(|this, _: &StepOnce, _, cx| this.step(cx)))
            })
            .when(self.can_replay(), |root| {
                root.on_action(cx.listener(|this, _: &ReplayRun, _, cx| this.replay(cx)))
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
            .when(self.has_conflicts(), |root| {
                root.on_action(cx.listener(|this, _: &NextAttackedQueen, _, cx| {
                    this.select_attacked_queen(true, cx);
                }))
                .on_action(cx.listener(
                    |this, _: &PreviousAttackedQueen, _, cx| {
                        this.select_attacked_queen(false, cx);
                    },
                ))
            })
            .when(self.can_zoom_in(), |root| {
                root.on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom_board(true, cx)))
            })
            .when(!self.viewport().is_full(), |root| {
                root.on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom_board(false, cx)))
                    .on_action(cx.listener(|this, _: &ShowWholeBoard, _, cx| {
                        this.show_whole_board(cx);
                    }))
            })
            .when(self.can_export(), |root| {
                root.on_action(cx.listener(|this, _: &ExportCsv, window, cx| {
                    this.export_csv(window, cx);
                }))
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
            .on_action(cx.listener(|this, _: &BoardWalnut, _, cx| {
                this.select_board_theme(BoardTheme::Walnut, cx);
            }))
            .on_action(cx.listener(|this, _: &BoardSage, _, cx| {
                this.select_board_theme(BoardTheme::Sage, cx);
            }))
            .on_action(cx.listener(|this, _: &BoardSlate, _, cx| {
                this.select_board_theme(BoardTheme::Slate, cx);
            }))
            .on_action(cx.listener(|this, _: &BoardMaple, _, cx| {
                this.select_board_theme(BoardTheme::Maple, cx);
            }))
            .on_action(cx.listener(|this, _: &BoardGraphite, _, cx| {
                this.select_board_theme(BoardTheme::Graphite, cx);
            }))
            .on_action(cx.listener(|this, _: &BoardMidnight, _, cx| {
                this.select_board_theme(BoardTheme::Midnight, cx);
            }))
    }
}

/// Applies `preset` when action `A` fires.
fn on_preset<A: gpui::Action>(
    root: gpui::Div,
    preset: Preset,
    cx: &Context<NQueensApp>,
) -> gpui::Div {
    root.on_action(cx.listener(move |this, _: &A, _, cx| this.choose_builtin(preset, cx)))
}
