//! The window's actions: their keyboard shortcuts and the menu bar that lists them.
//!
//! An action that does not apply right now, such as changing the board size during
//! a run, has no handler, so its menu item is greyed out and its shortcut does nothing.

use gpui::{Context, KeyBinding, Menu, MenuItem, prelude::*};
use n_queens_problem::Solver;

use super::{
    NQueensApp, Panel, board_cursor::BOARD_CONTEXT, driver::Speed, panels::DIVIDER_CONTEXT,
};
use crate::gui::{
    command_key::CommandKey,
    help,
    hints::StepHint,
    number_input,
    presets::Preset,
    settings::Direction,
    theme::{BoardTheme, ThemeChoice},
    widgets::{RevealFocus, SEGMENTED_CONTEXT},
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
            NextQueen,
            PreviousQueen,
            NextAttackedQueen,
            PreviousAttackedQueen,
            /// Select the queen under the focused board's cursor, or clear the selection.
            InspectSquare,
            /// Give the sidebar its default width.
            ResetSidebar,
            /// Pin the recorded sample after the pinned one.
            NextSample,
            /// Pin the recorded sample before the pinned one, or before the latest.
            PreviousSample,
            /// Pin the restart after the pinned sample.
            NextRestart,
            /// Pin the restart before the pinned sample.
            PreviousRestart,
            /// Move keyboard focus to the next control.
            FocusNext,
            /// Move keyboard focus to the previous control.
            FocusPrevious,
            ZoomIn,
            ZoomOut,
            ShowWholeBoard,
            ToggleFocusMode,
            ToggleControls,
            ToggleCharts,
            ExportCsv,
            CopyLink,
            CopyCliCommand,
            OpenUserGuide,
            OpenHowItWorks,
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

/// Move the focused board's cursor by columns and rows.
#[derive(Clone, PartialEq, Eq, gpui::Action)]
#[action(namespace = n_queens, no_json)]
pub(super) struct MoveCursor(pub(super) isize, pub(super) isize);

/// Pan the zoomed-in board by half views across and down.
#[derive(Clone, PartialEq, Eq, gpui::Action)]
#[action(namespace = n_queens, no_json)]
pub(super) struct PanBoard(pub(super) i8, pub(super) i8);

/// Scroll the focused table by one row.
#[derive(Clone, PartialEq, Eq, gpui::Action)]
#[action(namespace = n_queens, no_json)]
pub(super) struct ScrollRows(pub(super) Direction);

/// Widen (up) or narrow (down) the sidebar.
#[derive(Clone, PartialEq, Eq, gpui::Action)]
#[action(namespace = n_queens, no_json)]
pub(super) struct StepSidebar(pub(super) Direction);

pub use actions::Quit;
use actions::{
    BoardGraphite, BoardMaple, BoardMidnight, BoardSage, BoardSlate, BoardWalnut, CancelBatch,
    CloseDropdown, CopyCliCommand, CopyLink, ExportCsv, FocusNext, FocusPrevious, HighlightLeft,
    HighlightNext, HighlightPrevious, HighlightRight, LargerBoard, NewSeed, NextAttackedQueen,
    NextQueen, NextRestart, NextSample, NextTab, OpenHowItWorks, OpenUserGuide, PickHighlighted,
    PresetDemo, PresetHugeBoard, PresetHybrid, PresetLargeBoard, PresetMinConflicts,
    PresetRecommended, PreviousAttackedQueen, PreviousQueen, PreviousRestart, PreviousSample,
    PreviousTab, ReplayRun, ResetBoard, RunBatch, SelectGa, SelectMinConflicts, ShowWholeBoard,
    SmallerBoard, SpeedFast, SpeedMax, SpeedMedium, SpeedSlow, StepOnce, StopRun, ThemeDark,
    ThemeLight, ThemeSystem, ToggleCharts, ToggleControls, ToggleFocusMode, ToggleRun, ZoomIn,
    ZoomOut,
};

pub(super) use actions::{InspectSquare, ResetSidebar};

pub(super) const KEY_CONTEXT: &str = "NQueens";
/// An open dropdown list's context. It takes the arrows, Enter, Space, and Esc.
pub(super) const DROPDOWN_CONTEXT: &str = "Dropdown";
/// A focused table's context. It takes ↑ and ↓.
pub(super) const TABLE_CONTEXT: &str = "Table";

/// The window's keyboard shortcuts, and the keys of its number fields, dropdowns, and
/// tab strips. The menus show the shortcuts. Those with ⌘ on a Mac use Ctrl elsewhere.
pub fn key_bindings(command_key: CommandKey) -> Vec<KeyBinding> {
    let key = |command, control| command_key.pick(command, control);
    // Keys without a modifier would be typed into a field or move through a dropdown
    // instead.
    let context = Some("NQueens && !NumberField && !Dropdown && !PresetDialog");
    let dropdown = Some(DROPDOWN_CONTEXT);
    let tabs = Some(SEGMENTED_CONTEXT);
    let board = Some(BOARD_CONTEXT);
    let divider = Some(DIVIDER_CONTEXT);
    let table = Some(TABLE_CONTEXT);
    // The focused board takes ↑ and ↓ to move over its squares, and a table to scroll.
    let vertical =
        Some("NQueens && !NumberField && !Dropdown && !PresetDialog && !Board && !Table");
    // Tab leaves a field or a tab strip, but an open list would be left behind.
    let focusable = Some("NQueens && !Dropdown");
    let shortcuts = [
        KeyBinding::new("escape", number_input::Cancel, Some("PresetDialog")),
        // A page cannot quit the browser.
        #[cfg(not(target_family = "wasm"))]
        KeyBinding::new(key("cmd-q", "ctrl-q"), Quit, None),
        KeyBinding::new("tab", FocusNext, focusable),
        KeyBinding::new("shift-tab", FocusPrevious, focusable),
        KeyBinding::new("tab", CloseDropdown, dropdown),
        KeyBinding::new("shift-tab", CloseDropdown, dropdown),
        // Space clicks a focused control instead.
        KeyBinding::new(
            "space",
            ToggleRun,
            Some("NQueens && !NumberField && !Dropdown && !PresetDialog && !Control"),
        ),
        // A focused tab strip, board, or divider takes → to move right, keeping the
        // other shortcuts.
        KeyBinding::new(
            "right",
            StepOnce,
            Some(
                "NQueens && !NumberField && !Dropdown && !PresetDialog && !Segmented && !Board \
                 && !Divider",
            ),
        ),
        KeyBinding::new("escape", StopRun, context),
        KeyBinding::new("r", ResetBoard, context),
        KeyBinding::new("shift-r", ReplayRun, context),
        KeyBinding::new("down", SmallerBoard, vertical),
        KeyBinding::new("-", SmallerBoard, context),
        KeyBinding::new("up", LargerBoard, vertical),
        KeyBinding::new("=", LargerBoard, context),
        KeyBinding::new("n", NewSeed, context),
        KeyBinding::new("g", SelectGa, context),
        KeyBinding::new("m", SelectMinConflicts, context),
        KeyBinding::new("1", SpeedSlow, context),
        KeyBinding::new("2", SpeedMedium, context),
        KeyBinding::new("3", SpeedFast, context),
        KeyBinding::new("4", SpeedMax, context),
        KeyBinding::new(key("cmd-=", "ctrl-="), ZoomIn, context),
        KeyBinding::new(key("cmd--", "ctrl--"), ZoomOut, context),
        KeyBinding::new(key("cmd-0", "ctrl-0"), ShowWholeBoard, context),
        KeyBinding::new("f", ToggleFocusMode, context),
        KeyBinding::new("q", NextQueen, context),
        KeyBinding::new("shift-q", PreviousQueen, context),
        KeyBinding::new("a", NextAttackedQueen, context),
        KeyBinding::new("shift-a", PreviousAttackedQueen, context),
        KeyBinding::new(",", PreviousSample, context),
        KeyBinding::new(".", NextSample, context),
        KeyBinding::new("h", StepHint { forward: true }, context),
        KeyBinding::new("shift-h", StepHint { forward: false }, context),
        KeyBinding::new("t", NextRestart, context),
        KeyBinding::new("shift-t", PreviousRestart, context),
        KeyBinding::new(key("cmd-e", "ctrl-e"), ExportCsv, Some(KEY_CONTEXT)),
        KeyBinding::new(
            key("cmd-shift-c", "ctrl-shift-c"),
            CopyCliCommand,
            Some(KEY_CONTEXT),
        ),
        KeyBinding::new("f1", OpenUserGuide, Some(KEY_CONTEXT)),
        KeyBinding::new("up", HighlightPrevious, dropdown),
        KeyBinding::new("down", HighlightNext, dropdown),
        KeyBinding::new("left", HighlightLeft, dropdown),
        KeyBinding::new("right", HighlightRight, dropdown),
        KeyBinding::new("enter", PickHighlighted, dropdown),
        KeyBinding::new("space", PickHighlighted, dropdown),
        KeyBinding::new("escape", CloseDropdown, dropdown),
        KeyBinding::new("left", PreviousTab, tabs),
        KeyBinding::new("right", NextTab, tabs),
        KeyBinding::new("left", MoveCursor(-1, 0), board),
        KeyBinding::new("right", MoveCursor(1, 0), board),
        KeyBinding::new("up", MoveCursor(0, -1), board),
        KeyBinding::new("down", MoveCursor(0, 1), board),
        KeyBinding::new("shift-left", PanBoard(-1, 0), board),
        KeyBinding::new("shift-right", PanBoard(1, 0), board),
        KeyBinding::new("shift-up", PanBoard(0, -1), board),
        KeyBinding::new("shift-down", PanBoard(0, 1), board),
        KeyBinding::new("enter", InspectSquare, board),
        KeyBinding::new("up", ScrollRows(Direction::Up), table),
        KeyBinding::new("down", ScrollRows(Direction::Down), table),
        KeyBinding::new("left", StepSidebar(Direction::Up), divider),
        KeyBinding::new("right", StepSidebar(Direction::Down), divider),
        KeyBinding::new("enter", ResetSidebar, divider),
    ];
    shortcuts
        .into_iter()
        .chain(number_input::key_bindings(command_key))
        .collect()
}

/// The menu bar: every action, with its shortcut.
pub fn menus() -> Vec<Menu> {
    vec![
        Menu::new("N-Queens").items([MenuItem::action("Quit N-Queens", Quit)]),
        Menu::new("File").items([MenuItem::action("Export CSV…", ExportCsv)]),
        Menu::new("Edit").items([
            MenuItem::action("Copy Link", CopyLink),
            MenuItem::action("Copy CLI Command", CopyCliCommand),
        ]),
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
            MenuItem::action("Next Hint", StepHint { forward: true }),
            MenuItem::action("Previous Hint", StepHint { forward: false }),
            MenuItem::separator(),
            MenuItem::action("Next Queen", NextQueen),
            MenuItem::action("Previous Queen", PreviousQueen),
            MenuItem::action("Next Attacked Queen", NextAttackedQueen),
            MenuItem::action("Previous Attacked Queen", PreviousAttackedQueen),
            MenuItem::action("Next Recorded Sample", NextSample),
            MenuItem::action("Previous Recorded Sample", PreviousSample),
            MenuItem::action("Next Restart", NextRestart),
            MenuItem::action("Previous Restart", PreviousRestart),
            MenuItem::separator(),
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
        Menu::new("Help").items([
            MenuItem::action("User Guide", OpenUserGuide),
            MenuItem::action("How It Works", OpenHowItWorks),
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
        (SHOW_CONTROLS, app.shows(Panel::Controls)),
        (SHOW_CHARTS, app.shows(Panel::Charts)),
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
        root.map(on_tab)
            .on_action(cx.listener(|this, _: &ToggleRun, _, cx| this.toggle_run(cx)))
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
            .map(|root| self.bind_queen_keys(root, cx))
            .map(|root| self.bind_timeline_keys(root, cx))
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
            .on_action(cx.listener(|this, _: &CopyLink, _, cx| this.copy_link(cx)))
            .on_action(cx.listener(|this, _: &CopyCliCommand, _, cx| this.copy_cli_command(cx)))
            .on_action(|_: &OpenUserGuide, _, cx| cx.open_url(help::USER_GUIDE))
            .on_action(|_: &OpenHowItWorks, _, cx| cx.open_url(help::HOW_IT_WORKS))
            .map(|root| on_theme::<ThemeSystem>(root, ThemeChoice::System, cx))
            .map(|root| on_theme::<ThemeDark>(root, ThemeChoice::Dark, cx))
            .map(|root| on_theme::<ThemeLight>(root, ThemeChoice::Light, cx))
            .map(|root| on_board::<BoardWalnut>(root, BoardTheme::Walnut, cx))
            .map(|root| on_board::<BoardSage>(root, BoardTheme::Sage, cx))
            .map(|root| on_board::<BoardSlate>(root, BoardTheme::Slate, cx))
            .map(|root| on_board::<BoardMaple>(root, BoardTheme::Maple, cx))
            .map(|root| on_board::<BoardGraphite>(root, BoardTheme::Graphite, cx))
            .map(|root| on_board::<BoardMidnight>(root, BoardTheme::Midnight, cx))
    }

    /// Handles stepping through the hints, and the charts' runs.
    fn bind_timeline_keys(&self, root: gpui::Div, cx: &Context<Self>) -> gpui::Div {
        root.on_action(cx.listener(|this, step: &StepHint, _, cx| {
            this.step_hint(step.forward, cx);
        }))
        .when(self.can_step_samples(), |root| {
            root.on_action(cx.listener(|this, _: &NextSample, _, cx| this.step_sample(1, cx)))
                .on_action(cx.listener(|this, _: &PreviousSample, _, cx| {
                    this.step_sample(-1, cx);
                }))
        })
        .when(self.can_step_restarts(), |root| {
            root.on_action(cx.listener(|this, _: &NextRestart, _, cx| this.step_restart(true, cx)))
                .on_action(cx.listener(|this, _: &PreviousRestart, _, cx| {
                    this.step_restart(false, cx);
                }))
        })
    }

    /// Handles stepping through the queens while a board shows some.
    fn bind_queen_keys(&self, root: gpui::Div, cx: &Context<Self>) -> gpui::Div {
        root.when(self.displayed().is_some(), |root| {
            root.on_action(cx.listener(|this, _: &NextQueen, _, cx| {
                this.select_queen(true, |_| true, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousQueen, _, cx| {
                this.select_queen(false, |_| true, cx);
            }))
        })
        .when(self.has_conflicts(), |root| {
            root.on_action(cx.listener(|this, _: &NextAttackedQueen, _, cx| {
                this.select_attacked_queen(true, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousAttackedQueen, _, cx| {
                this.select_attacked_queen(false, cx);
            }))
        })
    }
}

/// Tab moves through the window's controls, scrolling each into view.
fn on_tab(root: gpui::Div) -> gpui::Div {
    root.on_action(|_: &FocusNext, window, cx| {
        window.focus_next(cx);
        window.dispatch_action(Box::new(RevealFocus), cx);
    })
    .on_action(|_: &FocusPrevious, window, cx| {
        window.focus_prev(cx);
        window.dispatch_action(Box::new(RevealFocus), cx);
    })
}

/// Selects the window's `theme` when action `A` fires.
fn on_theme<A: gpui::Action>(
    root: gpui::Div,
    theme: ThemeChoice,
    cx: &Context<NQueensApp>,
) -> gpui::Div {
    root.on_action(cx.listener(move |this, _: &A, _, cx| this.select_theme(theme, cx)))
}

/// Selects the board's `theme` when action `A` fires.
fn on_board<A: gpui::Action>(
    root: gpui::Div,
    theme: BoardTheme,
    cx: &Context<NQueensApp>,
) -> gpui::Div {
    root.on_action(cx.listener(move |this, _: &A, _, cx| this.select_board_theme(theme, cx)))
}

/// Applies `preset` when action `A` fires.
fn on_preset<A: gpui::Action>(
    root: gpui::Div,
    preset: Preset,
    cx: &Context<NQueensApp>,
) -> gpui::Div {
    root.on_action(cx.listener(move |this, _: &A, _, cx| this.choose_builtin(preset, cx)))
}
