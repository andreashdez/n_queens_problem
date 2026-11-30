//! The app state, the background run driver, and the window layout.
//!
//! A run is owned by exactly one place at a time: a background driver task while it
//! plays or takes a step, or [`Phase::Paused`] while it waits. Pausing hands the run
//! back to the app, so a paused run costs nothing.
//!
//! The chart panel lives in [`charts`] and the settings and history panel in [`side`].

mod charts;
mod side;
mod toolbar;

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    AsyncApp, Bounds, Context, FocusHandle, KeyBinding, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Rgba, SharedString, Size, Subscription, Task, WeakEntity, Window,
    canvas, div, prelude::*, px, rgb,
};
use n_queens_problem::{
    Solver,
    ga::{self, SelectionStrategy, StopReason},
    run::{Progress, Run, RunConfig, Sample},
};

use super::{
    board::{self, BoardView},
    chart::{Samples, Shown, Span},
    history::{RunHistory, Slot},
    presets::Preset,
    settings::{Direction, Setting},
    store::{Saved, Store},
    theme::{Theme, ThemeChoice},
    widgets::{accent_button, button, format_elapsed, group_digits, label, stat},
};

const MIN_BOARD_SIZE: u16 = 4;
const MAX_BOARD_SIZE: u16 = 100;
const DEFAULT_BOARD_SIZE: u16 = ga::DEFAULT_BOARD_SIZE;
const BOARD_PIXELS: f32 = 560.0;
/// Solver time per slice; about one frame, so progress redraws at roughly display rate.
const SLICE_BUDGET: Duration = Duration::from_millis(16);
const CHART_PANEL_WIDTH: f32 = 340.0;
/// How often a speed-limited run checks whether it may take more steps.
const PACE_TICK: Duration = Duration::from_millis(16);
/// The most digits a seed can have: `u64::MAX` has 20.
const MAX_SEED_DIGITS: usize = 20;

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
        ]
    );
}

use actions::{
    LargerBoard, NewSeed, ResetBoard, SelectGa, SelectMinConflicts, SmallerBoard, SpeedFast,
    SpeedMax, SpeedMedium, SpeedSlow, StepOnce, StopRun, ToggleRun,
};

const KEY_CONTEXT: &str = "NQueens";
/// The seed field's context. Its keys are typed into the field, not taken as shortcuts.
const SEED_CONTEXT: &str = "SeedInput";

/// The window's keyboard shortcuts. They are listed for the user in [`SHORTCUT_HINT`].
pub fn key_bindings() -> Vec<KeyBinding> {
    let context = Some("NQueens && !SeedInput");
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
    ]
}

const SHORTCUT_HINT: &str = "Space run/pause · → step · Esc stop/deselect · R reset · ↑↓ size · N new seed · G/M solver · 1–4 speed";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Speed {
    Slow,
    Medium,
    Fast,
    Max,
}

impl Speed {
    const ALL: [Self; 4] = [Self::Slow, Self::Medium, Self::Fast, Self::Max];

    const fn label(self) -> &'static str {
        match self {
            Self::Slow => "10/s",
            Self::Medium => "100/s",
            Self::Fast => "1k/s",
            Self::Max => "Max",
        }
    }

    /// The name saved in the settings file.
    const fn name(self) -> &'static str {
        match self {
            Self::Slow => "slow",
            Self::Medium => "medium",
            Self::Fast => "fast",
            Self::Max => "max",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|speed| speed.name() == name)
    }

    /// The most epochs or passes per second, or `None` for as fast as possible.
    const fn steps_per_second(self) -> Option<u32> {
        match self {
            Self::Slow => Some(10),
            Self::Medium => Some(100),
            Self::Fast => Some(1_000),
            Self::Max => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drive {
    /// Step until the run finishes or is paused or stopped.
    Play,
    /// Take one step, or show a new run's starting board, then pause.
    Step,
}

enum Phase {
    /// No run in progress. The board shows the last result, if any.
    Idle,
    /// A background task owns the run. Dropping the task cancels it.
    Driving { mode: Drive, _task: Task<()> },
    /// The run waits here until Run, Step, or Stop.
    Paused(Box<Run>),
}

/// What the app asks of a playing run; the driver checks between slices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Request {
    Pause,
    Stop,
}

enum Source {
    New(RunConfig),
    Resume(Box<Run>),
}

/// What the top of the side panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SideTab {
    Settings,
    History,
}

/// What the chart panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChartTab {
    /// The run on the board.
    Run,
    /// The two runs picked as A and B in the history.
    Compare,
}

/// A seed being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SeedDraft {
    text: String,
    /// Whether the whole text is selected, so typing replaces it.
    selected: bool,
    /// Set when Enter was pressed on text that is not a valid seed.
    invalid: bool,
}

impl SeedDraft {
    fn new(seed: u64) -> Self {
        Self {
            text: seed.to_string(),
            selected: true,
            invalid: false,
        }
    }

    /// Types the digits in `typed`, ignoring anything else and digits past the 20th.
    fn insert(&mut self, typed: &str) {
        if self.selected {
            self.text.clear();
            self.selected = false;
        }
        for digit in typed.chars().filter(char::is_ascii_digit) {
            if self.text.len() < MAX_SEED_DIGITS {
                self.text.push(digit);
            }
        }
        self.invalid = false;
    }

    fn backspace(&mut self) {
        if self.selected {
            self.text.clear();
            self.selected = false;
        } else {
            self.text.pop();
        }
        self.invalid = false;
    }

    fn seed(&self) -> Option<u64> {
        self.text.parse().ok()
    }
}

/// Where a drag across the charts started, to pan from there.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ChartDrag {
    x: Pixels,
    span: Span,
}

pub struct NQueensApp {
    config: RunConfig,
    speed: Speed,
    /// The latest progress of a run with the current settings; `None` until one starts.
    progress: Option<Progress>,
    error: Option<SharedString>,
    phase: Phase,
    request: Option<Request>,
    /// The run's history, one sample per epoch or pass, appended as the driver reports.
    history: Samples,

    /// The column of the queen being inspected.
    selected_queen: Option<usize>,
    /// The board square under the pointer, as `(column, row)`.
    hovered_square: Option<(usize, usize)>,
    /// Where the board was last painted, to map the pointer to a square.
    board_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,

    /// The seed being typed, while the seed field is being edited.
    seed_draft: Option<SeedDraft>,
    seed_focus: FocusHandle,

    /// Finished runs of this session.
    runs: RunHistory,
    /// The history entry the board shows, if it shows a finished run.
    shown_entry: Option<u32>,
    side_tab: SideTab,
    chart_tab: ChartTab,

    /// The pointer's position across the charts, from 0.0 to 1.0, while it is over them.
    chart_hover: Option<f32>,
    /// The iterations the charts show when zoomed in; `None` follows the whole run.
    chart_span: Option<Span>,
    chart_drag: Option<ChartDrag>,
    log_scale: bool,
    shown_series: Shown,
    /// Whether runs A and B are drawn in the comparison.
    shown_runs: [bool; 2],
    /// Where the conflicts plot was last painted, to map the pointer to an iteration.
    plot_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,

    theme_choice: ThemeChoice,
    /// Where settings are saved; `None` keeps them in memory only, as in tests.
    store: Option<Store>,
    /// The window's size, saved so the next launch opens at the same size.
    window_size: Option<Size<Pixels>>,
    /// A short message about the last export or copy, and the task that clears it.
    notice: Option<(SharedString, bool)>,
    notice_task: Option<Task<()>>,

    /// Keeps keyboard focus in the window, so shortcuts reach it.
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl NQueensApp {
    /// The app as the root of `window`, starting from `saved` settings and saving
    /// changes to `store`. It takes keyboard focus for shortcuts and redraws when the
    /// system switches between light and dark.
    pub fn new_in_window(
        window: &mut Window,
        cx: &mut Context<Self>,
        store: Option<Store>,
        saved: &Saved,
    ) -> Self {
        let app = Self::from_saved(cx, saved);
        app.focus_handle.focus(window);
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        let subscriptions = vec![
            // Clicking away from the seed field keeps a valid typed seed.
            cx.on_blur(&app.seed_focus, window, |this, window, cx| {
                this.finish_seed_edit(window, cx);
            }),
            cx.observe_window_bounds(window, |this, window, _| {
                this.window_size = Some(window.window_bounds().get_bounds().size);
            }),
            // Closing the window releases the app; quitting may not, so save on both.
            cx.on_release(|this, _| this.persist()),
            cx.on_app_quit(|this, _| {
                this.persist();
                async {}
            }),
        ];
        Self {
            store,
            window_size: Some(window.window_bounds().get_bounds().size),
            _subscriptions: subscriptions,
            ..app
        }
    }

    /// The app with default settings, saving nothing.
    #[cfg(test)]
    fn new(cx: &Context<Self>) -> Self {
        Self::from_saved(cx, &Saved::default())
    }

    fn from_saved(cx: &Context<Self>, saved: &Saved) -> Self {
        Self {
            config: saved.config(MIN_BOARD_SIZE..=MAX_BOARD_SIZE),
            speed: Speed::from_name(&saved.speed).unwrap_or(Speed::Max),
            progress: None,
            error: None,
            phase: Phase::Idle,
            request: None,
            history: Samples::default(),
            selected_queen: None,
            hovered_square: None,
            board_bounds: Rc::default(),
            seed_draft: None,
            seed_focus: cx.focus_handle(),
            runs: RunHistory::default(),
            shown_entry: None,
            side_tab: SideTab::Settings,
            chart_tab: ChartTab::Run,
            chart_hover: None,
            chart_span: None,
            chart_drag: None,
            log_scale: saved.log_scale,
            shown_series: Shown {
                best: true,
                average: true,
            },
            shown_runs: [true; 2],
            plot_bounds: Rc::default(),
            theme_choice: ThemeChoice::from_name(&saved.theme).unwrap_or(ThemeChoice::System),
            store: None,
            window_size: None,
            notice: None,
            notice_task: None,
            focus_handle: cx.focus_handle(),
            _subscriptions: Vec::new(),
        }
    }

    /// What the settings file should hold now.
    fn saved(&self) -> Saved {
        let mut saved = Saved {
            speed: self.speed.name().to_owned(),
            theme: self.theme_choice.name().to_owned(),
            log_scale: self.log_scale,
            window_width: self.window_size.map(|size| size.width.into()),
            window_height: self.window_size.map(|size| size.height.into()),
            ..Saved::default()
        };
        saved.set_config(&self.config);
        saved
    }

    /// Saves the settings, if this app has a settings file.
    fn persist(&self) {
        if let Some(store) = &self.store
            && let Err(error) = store.save(&self.saved())
        {
            log::warn!(
                "could not save settings to {}: {error}",
                store.path().display()
            );
        }
    }

    /// Run when idle, resume when paused, pause when playing.
    fn toggle_run(&mut self, cx: &mut Context<Self>) {
        if self.is_playing() {
            self.pause(cx);
        } else {
            self.run(cx);
        }
    }

    const fn is_idle(&self) -> bool {
        matches!(self.phase, Phase::Idle)
    }

    const fn is_paused(&self) -> bool {
        matches!(self.phase, Phase::Paused(_))
    }

    const fn is_playing(&self) -> bool {
        matches!(
            self.phase,
            Phase::Driving {
                mode: Drive::Play,
                ..
            }
        )
    }

    const fn can_reset(&self) -> bool {
        !self.is_idle() || self.progress.is_some() || self.error.is_some()
    }

    /// Starts a new run, or resumes a paused one.
    fn run(&mut self, cx: &mut Context<Self>) {
        if let Some(source) = self.take_source() {
            self.drive(source, Drive::Play, cx);
        }
    }

    /// Takes one step of a paused run, or starts a new run paused on its starting board.
    fn step(&mut self, cx: &mut Context<Self>) {
        if let Some(source) = self.take_source() {
            self.drive(source, Drive::Step, cx);
        }
    }

    /// The paused run, or settings for a new one; `None` while a driver owns the run.
    fn take_source(&mut self) -> Option<Source> {
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Idle => Some(Source::New(self.config)),
            Phase::Paused(run) => Some(Source::Resume(run)),
            driving @ Phase::Driving { .. } => {
                self.phase = driving;
                None
            }
        }
    }

    fn pause(&mut self, cx: &mut Context<Self>) {
        if self.is_playing() {
            self.request = Some(Request::Pause);
            cx.notify();
        }
    }

    /// Cancels the run but keeps its board.
    fn stop(&mut self, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Idle => {}
            Phase::Paused(mut run) => {
                run.cancel();
                self.progress = Some(run.progress());
                self.record_run();
            }
            driving @ Phase::Driving { .. } => {
                self.phase = driving;
                self.request = Some(Request::Stop);
            }
        }
        cx.notify();
    }

    /// Escape: stops a run, or else clears the board's selection.
    fn escape(&mut self, cx: &mut Context<Self>) {
        if self.is_idle() {
            if self.selected_queen.take().is_some() {
                cx.notify();
            }
        } else {
            self.stop(cx);
        }
    }

    /// Cancels any run and clears the board.
    fn reset(&mut self, cx: &mut Context<Self>) {
        self.phase = Phase::Idle;
        self.request = None;
        self.progress = None;
        self.error = None;
        self.clear_shown_run();
        cx.notify();
    }

    /// Forgets what the board and charts show about the last run.
    fn clear_shown_run(&mut self) {
        self.history.clear();
        self.selected_queen = None;
        self.shown_entry = None;
        self.chart_span = None;
        self.chart_drag = None;
        self.chart_tab = ChartTab::Run;
    }

    fn drive(&mut self, source: Source, mode: Drive, cx: &mut Context<Self>) {
        if matches!(source, Source::New(_)) {
            self.progress = None;
            self.error = None;
            self.clear_shown_run();
        }
        self.request = None;
        let task = cx.spawn(async move |this, cx| drive_run(this, cx, source, mode).await);
        // Replacing the phase drops any earlier driver, which cancels it.
        self.phase = Phase::Driving { mode, _task: task };
        cx.notify();
    }

    fn show_progress(&mut self, progress: Progress, samples: Vec<Sample>, cx: &mut Context<Self>) {
        self.history.extend(samples);
        let finished = progress.is_finished();
        self.progress = Some(progress);
        if finished {
            self.phase = Phase::Idle;
            self.request = None;
            self.record_run();
        }
        cx.notify();
    }

    /// Takes a run back from its driver: it pauses, or stops if Stop was pressed.
    fn park(&mut self, mut run: Box<Run>, cx: &mut Context<Self>) {
        if self.request == Some(Request::Stop) {
            run.cancel();
        }
        self.request = None;
        self.history.extend(run.samples_since(self.history.len()));
        let progress = run.progress();
        let finished = progress.is_finished();
        self.progress = Some(progress);
        if finished {
            self.phase = Phase::Idle;
            self.record_run();
        } else {
            self.phase = Phase::Paused(run);
        }
        cx.notify();
    }

    /// Adds the finished run on the board to the history, which then shows it as current.
    fn record_run(&mut self) {
        if let Some(progress) = self.progress.clone().filter(Progress::is_finished) {
            let id = self.runs.record(self.config, progress, &self.history);
            self.shown_entry = Some(id);
            if self.runs.pair().is_none() && self.chart_tab == ChartTab::Compare {
                self.chart_tab = ChartTab::Run;
            }
        }
    }

    fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.phase = Phase::Idle;
        self.request = None;
        self.error = Some(message.into());
        cx.notify();
    }

    /// Puts a finished run back on the board, with its settings, while no run is going.
    fn show_entry(&mut self, id: u32, cx: &mut Context<Self>) {
        if !self.is_idle() {
            return;
        }
        let Some(entry) = self.runs.get(id) else {
            return;
        };
        self.config = entry.config;
        self.persist();
        self.progress = Some(entry.progress.clone());
        self.history.replace(&entry.samples);
        self.error = None;
        self.selected_queen = None;
        self.shown_entry = Some(id);
        self.chart_span = None;
        self.chart_tab = ChartTab::Run;
        cx.notify();
    }

    /// Runs a finished run's settings again, while no run is going.
    fn rerun(&mut self, id: u32, cx: &mut Context<Self>) {
        if !self.is_idle() {
            return;
        }
        if let Some(config) = self.runs.get(id).map(|entry| entry.config) {
            self.config = config;
            self.persist();
            self.run(cx);
        }
    }

    /// Picks a run as A or B, and shows the comparison once both are picked.
    fn pick_run(&mut self, slot: Slot, id: u32, cx: &mut Context<Self>) {
        self.runs.pick(slot, id);
        self.chart_span = None;
        self.chart_tab = if self.runs.pair().is_some() {
            ChartTab::Compare
        } else {
            ChartTab::Run
        };
        cx.notify();
    }

    fn clear_history(&mut self, cx: &mut Context<Self>) {
        self.runs.clear();
        self.shown_entry = None;
        self.chart_tab = ChartTab::Run;
        self.chart_span = None;
        cx.notify();
    }

    /// Applies a settings change. A shown run no longer matches it, so the board resets.
    fn update_config(&mut self, change: impl FnOnce(&mut RunConfig), cx: &mut Context<Self>) {
        let before = self.config;
        change(&mut self.config);
        if self.config != before {
            self.persist();
            self.reset(cx);
        }
    }

    fn resize(&mut self, delta: i32, cx: &mut Context<Self>) {
        self.update_config(
            |config| {
                let next = (i32::from(config.size) + delta)
                    .clamp(i32::from(MIN_BOARD_SIZE), i32::from(MAX_BOARD_SIZE));
                config.size = u16::try_from(next).unwrap_or(DEFAULT_BOARD_SIZE);
            },
            cx,
        );
    }

    fn select_solver(&mut self, solver: Solver, cx: &mut Context<Self>) {
        self.update_config(|config| config.solver = solver, cx);
    }

    fn new_seed(&mut self, cx: &mut Context<Self>) {
        // A short seed is easier to read and note down than a full u64.
        let seed = u64::from(rand::random::<u32>());
        self.update_config(|config| config.seed = seed, cx);
    }

    fn step_setting(&mut self, setting: Setting, direction: Direction, cx: &mut Context<Self>) {
        self.update_config(
            |config| {
                setting.step(config, direction);
            },
            cx,
        );
    }

    fn select_strategy(&mut self, strategy: SelectionStrategy, cx: &mut Context<Self>) {
        self.update_config(|config| config.ga.selection_strategy = strategy, cx);
    }

    fn restore_default_settings(&mut self, cx: &mut Context<Self>) {
        self.update_config(
            |config| *config = RunConfig::new(config.solver, config.size, config.seed),
            cx,
        );
    }

    /// Fills in a preset's solver, size, and settings, keeping the seed.
    fn apply_preset(&mut self, preset: Preset, cx: &mut Context<Self>) {
        self.update_config(|config| *config = preset.config(config.seed), cx);
    }

    fn select_speed(&mut self, speed: Speed, cx: &mut Context<Self>) {
        // Speed only paces the driver, so a run in progress keeps going at the new pace.
        self.speed = speed;
        self.persist();
        cx.notify();
    }

    fn has_default_settings(&self) -> bool {
        self.config == RunConfig::new(self.config.solver, self.config.size, self.config.seed)
    }

    fn start_seed_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.seed_draft.is_none() {
            self.seed_draft = Some(SeedDraft::new(self.config.seed));
        }
        self.seed_focus.focus(window);
        cx.notify();
    }

    /// Types into the seed field: digits, Backspace, ⌘V, Enter to apply, Esc to cancel.
    fn seed_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.seed_draft else {
            return;
        };
        let keystroke = &event.keystroke;
        match keystroke.key.as_str() {
            "enter" => self.commit_seed(window, cx),
            "escape" => self.cancel_seed_edit(window, cx),
            "backspace" => draft.backspace(),
            "v" if keystroke.modifiers.platform => {
                let pasted = cx
                    .read_from_clipboard()
                    .and_then(|item| item.text())
                    .unwrap_or_default();
                draft.insert(&pasted);
            }
            key if !keystroke.modifiers.modified()
                && key.len() == 1
                && key.chars().all(|key| key.is_ascii_digit()) =>
            {
                draft.insert(key);
            }
            // Leave other keys, such as ⌘Q, to the rest of the window.
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Applies the typed seed, or flags it if it is not a whole number that fits.
    fn commit_seed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.seed_draft else {
            return;
        };
        match draft.seed() {
            Some(seed) => {
                self.seed_draft = None;
                self.focus_handle.focus(window);
                self.update_config(|config| config.seed = seed, cx);
            }
            None => draft.invalid = true,
        }
        cx.notify();
    }

    fn cancel_seed_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.seed_draft = None;
        self.focus_handle.focus(window);
        cx.notify();
    }

    /// When the field loses focus: keeps a valid typed seed, and drops an invalid one.
    fn finish_seed_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.seed_draft.as_ref().map(SeedDraft::seed) {
            None => {}
            Some(Some(_)) => self.commit_seed(window, cx),
            Some(None) => self.cancel_seed_edit(window, cx),
        }
    }

    /// The queen rows shown on the board, by column.
    fn positions(&self) -> &[u16] {
        self.progress
            .as_ref()
            .map_or(&[], |progress| progress.board.get_positions())
    }

    fn hover_board(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let square = self
            .board_bounds
            .get()
            .and_then(|bounds| board::square_at(bounds, self.config.size, event.position));
        if self.hovered_square != square {
            self.hovered_square = square;
            cx.notify();
        }
    }

    fn leave_board(&mut self, cx: &mut Context<Self>) {
        if self.hovered_square.take().is_some() {
            cx.notify();
        }
    }

    /// Inspects the clicked queen; clicking it again or an empty square clears the selection.
    fn click_square(&mut self, (column, row): (usize, usize), cx: &mut Context<Self>) {
        let is_queen = self
            .positions()
            .get(column)
            .is_some_and(|queen| usize::from(*queen) == row);
        self.selected_queen = (is_queen && self.selected_queen != Some(column)).then_some(column);
        cx.notify();
    }

    fn press_board(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if let Some(square) = self
            .board_bounds
            .get()
            .and_then(|bounds| board::square_at(bounds, self.config.size, event.position))
        {
            self.click_square(square, cx);
        }
    }

    /// The run's state as a label and its color.
    fn status(&self, theme: &Theme) -> (&'static str, Rgba) {
        if self.error.is_some() {
            return ("Error", rgb(theme.error));
        }
        match self.request {
            Some(Request::Stop) => return ("Stopping", rgb(theme.warning)),
            Some(Request::Pause) => return ("Pausing", rgb(theme.running)),
            None => {}
        }
        if self.is_paused() {
            return ("Paused", rgb(theme.text));
        }
        match self.progress.as_ref().map(|progress| progress.stop_reason) {
            None if self.is_idle() => ("Ready", rgb(theme.muted_text)),
            None => ("Starting", rgb(theme.running)),
            Some(None) => ("Running", rgb(theme.running)),
            Some(Some(reason)) => outcome(reason, theme),
        }
    }

    fn render_board(&self, theme: &'static Theme, cx: &Context<Self>) -> impl IntoElement {
        let (positions, conflicts) = self.progress.as_ref().map_or_default(|progress| {
            (
                progress.board.get_positions().to_vec(),
                progress.board.get_conflicts().to_vec(),
            )
        });
        let inspection = board::inspection(&positions, self.selected_queen, self.hovered_square);
        let board = BoardView {
            size: self.config.size,
            positions,
            conflicts,
            selected: self.selected_queen,
            hovered: self.hovered_square,
            theme,
        };
        let board_bounds = Rc::clone(&self.board_bounds);

        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id("board")
                    .border_2()
                    .border_color(rgb(theme.board_border))
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                        this.hover_board(event, cx);
                    }))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !hovered {
                            this.leave_board(cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            this.press_board(event, cx);
                        }),
                    )
                    .child(
                        canvas(
                            move |bounds, _, _| board_bounds.set(Some(bounds)),
                            move |bounds, (), window, cx| board.paint(bounds, window, cx),
                        )
                        .size(px(BOARD_PIXELS)),
                    ),
            )
            .child(
                div()
                    .h(px(18.0))
                    .text_sm()
                    .text_color(rgb(theme.muted_text))
                    .child(inspection),
            )
    }

    fn render_stats(&self, theme: &'static Theme) -> impl IntoElement {
        let (status, status_color) = self.status(theme);
        let iteration_label = match self.config.solver {
            Solver::Ga => "Epoch",
            Solver::MinConflicts => "Pass",
        };
        let progress = self.progress.as_ref();
        let show =
            |format: fn(&Progress) -> String| progress.map_or_else(|| "—".to_owned(), format);

        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(stat(theme, "Status", status, Some(status_color)))
                    .child(stat(
                        theme,
                        iteration_label,
                        show(|progress| {
                            format!(
                                "{} / {}",
                                group_digits(progress.iteration),
                                group_digits(progress.iteration_limit)
                            )
                        }),
                        None,
                    ))
                    .child(stat(
                        theme,
                        "Conflicts",
                        show(|progress| group_digits(progress.board.get_conflicts_sum())),
                        None,
                    ))
                    .child(stat(
                        theme,
                        "Restarts",
                        show(|progress| group_digits(progress.restarts)),
                        None,
                    ))
                    .child(stat(
                        theme,
                        "Solver time",
                        show(|progress| format_elapsed(progress.elapsed)),
                        None,
                    )),
            )
            .when_some(self.error.clone(), |stats, error| {
                stats.child(div().text_sm().text_color(rgb(theme.error)).child(error))
            })
    }

    fn render_controls(&self, theme: &'static Theme, cx: &Context<Self>) -> impl IntoElement {
        let size = self.config.size;
        let solver_buttons = Solver::ALL.map(|solver| {
            accent_button(
                theme,
                solver.name(),
                solver_label(solver),
                solver == self.config.solver,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.select_solver(solver, cx)))
        });

        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .child(div().flex().gap_2().children(solver_buttons))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(label(theme, "Board"))
                    .child(
                        button(theme, "smaller", "−", size > MIN_BOARD_SIZE).when(
                            size > MIN_BOARD_SIZE,
                            |button| {
                                button.on_click(cx.listener(|this, _, _, cx| this.resize(-1, cx)))
                            },
                        ),
                    )
                    .child(
                        div()
                            .w(px(64.0))
                            .flex()
                            .justify_center()
                            .child(format!("{size}×{size}")),
                    )
                    .child(
                        button(theme, "larger", "+", size < MAX_BOARD_SIZE).when(
                            size < MAX_BOARD_SIZE,
                            |button| {
                                button.on_click(cx.listener(|this, _, _, cx| this.resize(1, cx)))
                            },
                        ),
                    )
                    .child(div().w(px(16.0)))
                    .child(label(theme, "Seed"))
                    .child(self.render_seed_field(theme, cx))
                    .child(
                        button(theme, "new-seed", "New seed", true)
                            .on_click(cx.listener(|this, _, _, cx| this.new_seed(cx))),
                    ),
            )
            .child(self.render_run_row(theme, cx))
    }

    /// The seed, which turns into a text field when clicked.
    fn render_seed_field(&self, theme: &'static Theme, cx: &Context<Self>) -> impl IntoElement {
        let border = match &self.seed_draft {
            None => theme.button,
            Some(draft) if draft.invalid => theme.error,
            Some(_) => theme.accent,
        };
        let field = div()
            .id("seed")
            .track_focus(&self.seed_focus)
            .key_context(SEED_CONTEXT)
            .w(px(184.0))
            .h(px(28.0))
            .px_2()
            .flex()
            .items_center()
            .rounded_md()
            .border_1()
            .border_color(rgb(border))
            .cursor_text()
            .on_click(cx.listener(|this, _, window, cx| this.start_seed_edit(window, cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.seed_key(event, window, cx);
            }));
        match &self.seed_draft {
            None => field.child(self.config.seed.to_string()),
            Some(draft) => {
                let text = div()
                    .child(draft.text.clone())
                    .when(draft.selected, |text| {
                        text.bg(rgb(theme.accent)).text_color(rgb(theme.on_accent))
                    });
                field
                    .child(text)
                    .child(div().w(px(1.5)).h(px(16.0)).bg(rgb(theme.text)))
            }
        }
    }

    /// Run, Step, Stop, and Reset, and the speed limit.
    fn render_run_row(&self, theme: &'static Theme, cx: &Context<Self>) -> impl IntoElement {
        let main_button = match self.phase {
            Phase::Idle => accent_button(theme, "run", "▶ Run", true)
                .on_click(cx.listener(|this, _, _, cx| this.run(cx))),
            Phase::Paused(_) => accent_button(theme, "run", "▶ Resume", true)
                .on_click(cx.listener(|this, _, _, cx| this.run(cx))),
            Phase::Driving {
                mode: Drive::Play, ..
            } => button(theme, "pause", "⏸ Pause", self.request.is_none())
                .when(self.request.is_none(), |button| {
                    button.on_click(cx.listener(|this, _, _, cx| this.pause(cx)))
                }),
            Phase::Driving {
                mode: Drive::Step, ..
            } => button(theme, "run", "▶ Run", false),
        };
        let idle_or_paused = !matches!(self.phase, Phase::Driving { .. });
        let can_stop_run = !self.is_idle() && self.request != Some(Request::Stop);
        let reset_enabled = self.can_reset();

        let speed_buttons = Speed::ALL.map(|speed| {
            accent_button(theme, speed.label(), speed.label(), speed == self.speed)
                .on_click(cx.listener(move |this, _, _, cx| this.select_speed(speed, cx)))
        });

        div()
            .flex()
            .items_center()
            .gap_2()
            .child(main_button)
            .child(
                button(theme, "step", "Step", idle_or_paused).when(idle_or_paused, |button| {
                    button.on_click(cx.listener(|this, _, _, cx| this.step(cx)))
                }),
            )
            .child(
                button(theme, "stop", "■ Stop", can_stop_run).when(can_stop_run, |button| {
                    button.on_click(cx.listener(|this, _, _, cx| this.stop(cx)))
                }),
            )
            .child(
                button(theme, "reset", "Reset", reset_enabled).when(reset_enabled, |button| {
                    button.on_click(cx.listener(|this, _, _, cx| this.reset(cx)))
                }),
            )
            .child(div().w(px(16.0)))
            .child(label(theme, "Speed"))
            .children(speed_buttons)
    }
}

impl NQueensApp {
    fn bind_actions(root: gpui::Div, cx: &Context<Self>) -> gpui::Div {
        root.on_action(cx.listener(|this, _: &ToggleRun, _, cx| this.toggle_run(cx)))
            .on_action(cx.listener(|this, _: &StepOnce, _, cx| this.step(cx)))
            .on_action(cx.listener(|this, _: &StopRun, _, cx| this.escape(cx)))
            .on_action(cx.listener(|this, _: &ResetBoard, _, cx| this.reset(cx)))
            .on_action(cx.listener(|this, _: &SmallerBoard, _, cx| this.resize(-1, cx)))
            .on_action(cx.listener(|this, _: &LargerBoard, _, cx| this.resize(1, cx)))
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
    }
}

impl Render for NQueensApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme_choice.resolve(window.appearance());
        Self::bind_actions(div(), cx)
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            // Clicking anywhere keeps the shortcuts working.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, _| this.focus_handle.focus(window)),
            )
            .size_full()
            .p_4()
            .flex()
            .items_center()
            .justify_center()
            .gap_6()
            .bg(rgb(theme.background))
            .text_color(rgb(theme.text))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_4()
                    .child(self.render_controls(theme, cx))
                    .child(self.render_board(theme, cx))
                    .child(self.render_stats(theme))
                    .child(self.render_toolbar(theme, cx))
                    .child(self.render_hint_line(theme)),
            )
            .child(
                div()
                    .h_full()
                    .w(px(CHART_PANEL_WIDTH))
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(self.render_side_panel(theme, cx))
                    .child(self.render_charts(theme, cx)),
            )
    }
}

/// Steps a run in the background until it finishes, or hands it back to the app to pause.
#[allow(
    clippy::future_not_send,
    reason = "The driver runs on gpui's foreground executor; only the solver slices move to worker threads."
)]
async fn drive_run(this: WeakEntity<NQueensApp>, cx: &mut AsyncApp, source: Source, mode: Drive) {
    let background = cx.background_executor().clone();
    let (mut run, is_new) = match source {
        Source::Resume(run) => (run, false),
        Source::New(config) => {
            match background
                .spawn(async move { Run::start(config).map(Box::new) })
                .await
            {
                Ok(run) => (run, true),
                Err(error) => {
                    log::error!("invalid run config: {error}");
                    this.update(cx, |app, cx| app.fail(error.to_string(), cx))
                        .ok();
                    return;
                }
            }
        }
    };

    if mode == Drive::Step {
        // A new run first shows its starting board; later steps advance one at a time.
        if !is_new {
            run = background
                .spawn(async move {
                    run.step_up_to(1, SLICE_BUDGET);
                    run
                })
                .await;
        }
        this.update(cx, |app, cx| app.park(run, cx)).ok();
        return;
    }

    // The app already holds a resumed run's history, so send only what comes next.
    let mut sent = if is_new { 0 } else { run.sample_count() };
    let mut pacer = Pacer::new();
    loop {
        let Ok((request, speed)) = this.update(cx, |app, _| (app.request, app.speed)) else {
            return;
        };
        if request.is_some() {
            this.update(cx, |app, cx| app.park(run, cx)).ok();
            return;
        }
        let max_steps = match speed.steps_per_second() {
            None => u32::MAX,
            Some(rate) => match pacer.allowance(rate) {
                0 => {
                    background.timer(PACE_TICK).await;
                    continue;
                }
                allowed => allowed,
            },
        };

        let (returned, progress, samples) = background
            .spawn(async move {
                run.step_up_to(max_steps, SLICE_BUDGET);
                let samples = run.samples_since(sent);
                let progress = run.progress();
                (run, progress, samples)
            })
            .await;
        run = returned;
        sent += samples.len();

        let finished = progress.is_finished();
        let window_open = this
            .update(cx, |app, cx| app.show_progress(progress, samples, cx))
            .is_ok();
        if finished || !window_open {
            return;
        }
    }
}

/// Spreads a speed limit's steps over time: credit builds up at the step rate and
/// each step spends one.
struct Pacer {
    credit: f64,
    last: Instant,
}

impl Pacer {
    fn new() -> Self {
        // Start with one step's credit, so a run starts moving at once.
        Self {
            credit: 1.0,
            last: Instant::now(),
        }
    }

    /// How many steps may be taken now.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "The credit is non-negative and capped well below u32::MAX."
    )]
    fn allowance(&mut self, steps_per_second: u32) -> u32 {
        let now = Instant::now();
        let rate = f64::from(steps_per_second);
        // Cap the credit at a tenth of a second, so a stall doesn't cause a burst.
        self.credit = rate
            .mul_add(now.duration_since(self.last).as_secs_f64(), self.credit)
            .min(rate.mul_add(0.1, 1.0));
        self.last = now;
        let allowed = self.credit.floor();
        self.credit -= allowed;
        allowed as u32
    }
}

const fn solver_label(solver: Solver) -> &'static str {
    match solver {
        Solver::Ga => "Genetic algorithm",
        Solver::MinConflicts => "Min-conflicts",
    }
}

/// How a run ended, as a label and its color.
fn outcome(reason: StopReason, theme: &Theme) -> (&'static str, Rgba) {
    match reason {
        StopReason::Solved => ("Solved", rgb(theme.solved)),
        StopReason::EpochLimit => ("Limit reached", rgb(theme.warning)),
        StopReason::Cancelled => ("Stopped", rgb(theme.warning)),
        StopReason::Unsolvable => ("No solution", rgb(theme.error)),
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, TestAppContext};

    use super::*;
    use crate::gui::chart;

    /// Large enough that runs take many epochs, small enough to finish quickly in debug builds.
    const TEST_SIZE: u16 = 32;

    fn new_app(cx: &mut TestAppContext, solver: Solver, size: u16) -> Entity<NQueensApp> {
        cx.new(|cx| {
            let mut app = NQueensApp::new(cx);
            app.config.solver = solver;
            app.config.size = size;
            app
        })
    }

    fn iteration(app: &Entity<NQueensApp>, cx: &TestAppContext) -> Option<u32> {
        app.read_with(cx, |app, _| {
            app.progress.as_ref().map(|progress| progress.iteration)
        })
    }

    fn status(app: &Entity<NQueensApp>, cx: &TestAppContext) -> &'static str {
        app.read_with(cx, |app, _| app.status(&Theme::DARK).0)
    }

    #[gpui::test]
    fn run_shows_a_solved_board(cx: &mut TestAppContext) {
        for solver in Solver::ALL {
            let app = new_app(cx, solver, 12);
            app.update(cx, NQueensApp::run);
            assert!(app.read_with(cx, |app, _| app.is_playing()));

            cx.run_until_parked();
            assert_eq!(status(&app, cx), "Solved", "{solver}");
            app.read_with(cx, |app, _| {
                assert!(app.is_idle());
                assert!(app.can_reset());
                let progress = app.progress.as_ref().unwrap();
                assert_eq!(progress.board.get_positions().len(), 12);
                assert_eq!(progress.board.get_conflicts_sum(), 0);
            });
        }
    }

    #[gpui::test]
    fn stop_cancels_a_playing_run_and_keeps_its_board(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, TEST_SIZE);
        app.update(cx, |app, cx| {
            app.run(cx);
            app.stop(cx);
        });
        assert_eq!(status(&app, cx), "Stopping");
        cx.run_until_parked();

        assert_eq!(status(&app, cx), "Stopped");
        assert!(app.read_with(cx, |app, _| app.is_idle() && app.progress.is_some()));
    }

    #[gpui::test]
    fn step_starts_paused_then_advances_one_epoch_at_a_time(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, TEST_SIZE);
        app.update(cx, NQueensApp::step);
        cx.run_until_parked();
        assert_eq!(status(&app, cx), "Paused");
        assert_eq!(iteration(&app, cx), Some(0));

        for expected in 1..=3 {
            app.update(cx, NQueensApp::step);
            cx.run_until_parked();
            assert_eq!(iteration(&app, cx), Some(expected));
            assert_eq!(status(&app, cx), "Paused");
        }

        app.update(cx, NQueensApp::run);
        cx.run_until_parked();
        assert_eq!(status(&app, cx), "Solved");
    }

    #[gpui::test]
    fn pause_hands_the_run_back_and_resume_continues_it(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, TEST_SIZE);
        app.update(cx, |app, cx| {
            app.run(cx);
            app.pause(cx);
        });
        assert_eq!(status(&app, cx), "Pausing");
        cx.run_until_parked();
        assert_eq!(status(&app, cx), "Paused");
        let paused_at = iteration(&app, cx).unwrap();

        app.update(cx, NQueensApp::step);
        cx.run_until_parked();
        assert_eq!(iteration(&app, cx), Some(paused_at + 1));

        app.update(cx, NQueensApp::stop);
        assert_eq!(status(&app, cx), "Stopped");
        assert_eq!(iteration(&app, cx), Some(paused_at + 1));
    }

    #[gpui::test]
    fn a_speed_limit_paces_the_run(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, TEST_SIZE);
        app.update(cx, |app, cx| {
            app.select_speed(Speed::Slow, cx);
            app.run(cx);
        });
        cx.run_until_parked();

        // The first step is free; the next waits for credit at ten steps a second.
        assert_eq!(status(&app, cx), "Running");
        assert!(iteration(&app, cx).is_some_and(|iteration| iteration <= 2));

        app.update(cx, NQueensApp::stop);
        cx.executor().advance_clock(PACE_TICK);
        cx.run_until_parked();
        assert_eq!(status(&app, cx), "Stopped");
    }

    #[gpui::test]
    fn reset_cancels_a_run_and_clears_the_board(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, TEST_SIZE);
        app.update(cx, |app, cx| {
            app.run(cx);
            app.reset(cx);
        });
        cx.run_until_parked();

        assert_eq!(status(&app, cx), "Ready");
        app.read_with(cx, |app, _| {
            assert!(app.progress.is_none());
            assert!(!app.can_reset());
            assert!(app.runs.is_empty(), "an abandoned run is not recorded");
        });
    }

    #[gpui::test]
    fn settings_changes_reset_the_board_but_speed_does_not(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::MinConflicts, 8);
        let run_to_end = |cx: &mut TestAppContext| {
            app.update(cx, NQueensApp::run);
            cx.run_until_parked();
            assert_eq!(status(&app, cx), "Solved");
        };

        run_to_end(cx);
        app.update(cx, |app, cx| {
            app.select_solver(Solver::MinConflicts, cx);
            app.select_speed(Speed::Fast, cx);
        });
        assert_eq!(status(&app, cx), "Solved");

        app.update(cx, |app, cx| app.resize(1, cx));
        assert_eq!(status(&app, cx), "Ready");

        // A speed limit waits on timers, which only advance on request in tests.
        app.update(cx, |app, cx| app.select_speed(Speed::Max, cx));
        run_to_end(cx);
        app.update(cx, |app, cx| {
            app.step_setting(Setting::MaxPasses, Direction::Up, cx);
        });
        assert_eq!(status(&app, cx), "Ready");
        assert!(!app.read_with(cx, |app, _| app.has_default_settings()));

        app.update(cx, NQueensApp::restore_default_settings);
        assert!(app.read_with(cx, |app, _| app.has_default_settings()));
    }

    #[gpui::test]
    fn a_changed_setting_reaches_the_next_run(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, TEST_SIZE);
        app.update(cx, |app, cx| {
            app.config.ga.population = 10;
            while app.config.ga.max_epochs > 10 {
                app.step_setting(Setting::MaxEpochs, Direction::Down, cx);
            }
            app.run(cx);
        });
        cx.run_until_parked();

        app.read_with(cx, |app, _| {
            let progress = app.progress.as_ref().unwrap();
            assert_eq!(progress.iteration_limit, 10);
            assert!(progress.is_finished());
        });
    }

    #[gpui::test]
    fn a_preset_fills_in_every_setting_but_the_seed(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, TEST_SIZE);
        app.update(cx, |app, cx| {
            app.config.seed = 9;
            app.apply_preset(Preset::MinConflicts, cx);
        });
        app.read_with(cx, |app, _| {
            assert_eq!(app.config, Preset::MinConflicts.config(9));
            assert_eq!(Preset::matching(&app.config), Some(Preset::MinConflicts));
        });
        app.update(cx, |app, cx| app.resize(-1, cx));
        assert_eq!(
            app.read_with(cx, |app, _| Preset::matching(&app.config)),
            None
        );
    }

    /// The history holds each iteration exactly once, from zero to the latest.
    fn assert_history_matches_progress(app: &Entity<NQueensApp>, cx: &TestAppContext) {
        app.read_with(cx, |app, _| {
            let progress = app.progress.as_ref().unwrap();
            let iterations: Vec<u32> = app.history.iter().map(|sample| sample.iteration).collect();
            let expected: Vec<u32> = (0..=progress.iteration).collect();
            assert_eq!(iterations, expected);
        });
    }

    #[gpui::test]
    fn history_covers_every_iteration_of_a_run(cx: &mut TestAppContext) {
        for solver in Solver::ALL {
            let app = new_app(cx, solver, TEST_SIZE);
            app.update(cx, NQueensApp::run);
            cx.run_until_parked();
            assert_history_matches_progress(&app, cx);
        }
    }

    #[gpui::test]
    fn history_survives_pause_step_and_resume_without_gaps(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, TEST_SIZE);
        app.update(cx, NQueensApp::step);
        cx.run_until_parked();
        assert_history_matches_progress(&app, cx);

        app.update(cx, NQueensApp::step);
        cx.run_until_parked();
        assert_history_matches_progress(&app, cx);

        app.update(cx, |app, cx| {
            app.run(cx);
            app.pause(cx);
        });
        cx.run_until_parked();
        assert_history_matches_progress(&app, cx);

        app.update(cx, NQueensApp::run);
        cx.run_until_parked();
        assert_eq!(status(&app, cx), "Solved");
        assert_history_matches_progress(&app, cx);

        app.update(cx, NQueensApp::reset);
        assert!(app.read_with(cx, |app, _| app.history.is_empty()));
    }

    #[gpui::test]
    fn finished_and_stopped_runs_are_recorded_and_can_be_shown_again(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::MinConflicts, 12);
        app.update(cx, NQueensApp::run);
        cx.run_until_parked();
        let (first, first_board) = app.read_with(cx, |app, _| {
            let positions = app.positions().to_vec();
            (app.shown_entry.unwrap(), positions)
        });

        // A run stopped while paused is recorded too.
        app.update(cx, |app, cx| {
            app.config.solver = Solver::Ga;
            app.config.size = TEST_SIZE;
            app.step(cx);
        });
        cx.run_until_parked();
        app.update(cx, NQueensApp::stop);
        let second = app.read_with(cx, |app, _| {
            assert_eq!(app.runs.len(), 2);
            app.shown_entry.unwrap()
        });
        assert_ne!(first, second);

        app.update(cx, |app, cx| app.show_entry(first, cx));
        assert_eq!(status(&app, cx), "Solved");
        app.read_with(cx, |app, _| {
            assert_eq!(app.config.solver, Solver::MinConflicts);
            assert_eq!(app.config.size, 12);
            assert_eq!(app.positions(), first_board);
            assert_eq!(app.history[..], app.runs.get(first).unwrap().samples[..]);
            assert_eq!(app.shown_entry, Some(first));
        });

        // Rerunning gives the same result, since the seed is the same.
        app.update(cx, |app, cx| app.rerun(first, cx));
        cx.run_until_parked();
        app.read_with(cx, |app, _| {
            assert_eq!(app.runs.len(), 3);
            assert_eq!(app.positions(), first_board);
        });
    }

    #[gpui::test]
    fn picking_two_runs_shows_their_comparison(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::MinConflicts, 12);
        for seed in [1, 2] {
            app.update(cx, |app, cx| {
                app.config.seed = seed;
                app.run(cx);
            });
            cx.run_until_parked();
        }
        let ids: Vec<u32> = app.read_with(cx, |app, _| {
            app.runs.entries().map(|entry| entry.id).collect()
        });

        app.update(cx, |app, cx| app.pick_run(Slot::A, ids[0], cx));
        assert_eq!(app.read_with(cx, |app, _| app.chart_tab), ChartTab::Run);
        app.update(cx, |app, cx| app.pick_run(Slot::B, ids[1], cx));
        assert_eq!(app.read_with(cx, |app, _| app.chart_tab), ChartTab::Compare);
        app.update(cx, |app, cx| app.pick_run(Slot::B, ids[1], cx));
        assert_eq!(app.read_with(cx, |app, _| app.chart_tab), ChartTab::Run);
    }

    #[gpui::test]
    fn clicking_a_queen_inspects_it_and_escape_clears_it(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::MinConflicts, 8);
        app.update(cx, NQueensApp::run);
        cx.run_until_parked();
        let row = app.read_with(cx, |app, _| usize::from(app.positions()[3]));

        app.update(cx, |app, cx| app.click_square((3, row), cx));
        assert_eq!(app.read_with(cx, |app, _| app.selected_queen), Some(3));
        app.update(cx, NQueensApp::escape);
        assert_eq!(app.read_with(cx, |app, _| app.selected_queen), None);

        app.update(cx, |app, cx| app.click_square((3, row), cx));
        app.update(cx, |app, cx| app.click_square((3, row), cx));
        assert_eq!(
            app.read_with(cx, |app, _| app.selected_queen),
            None,
            "clicking the selected queen again clears it"
        );
        app.update(cx, |app, cx| {
            app.click_square((3, row), cx);
            app.click_square((3, (row + 1) % 8), cx);
        });
        assert_eq!(
            app.read_with(cx, |app, _| app.selected_queen),
            None,
            "clicking an empty square clears it"
        );

        app.update(cx, |app, cx| {
            app.click_square((3, row), cx);
            app.run(cx);
        });
        assert_eq!(
            app.read_with(cx, |app, _| app.selected_queen),
            None,
            "a new run clears it"
        );
    }

    #[gpui::test]
    fn chart_readout_shows_the_hovered_or_latest_sample(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, TEST_SIZE);
        let readout = app.read_with(cx, |app, _| app.chart_readout(None));
        assert_eq!(readout, "Run a search to chart its progress.");

        app.update(cx, NQueensApp::run);
        cx.run_until_parked();
        app.read_with(cx, |app, _| {
            let last = app.history.last().unwrap().iteration;
            assert!(
                app.chart_readout(None)
                    .starts_with(&format!("Epoch {}", group_digits(last)))
            );
            let first = chart::sample_at(&app.history, Span::full(last), 0.0);
            let readout = app.chart_readout(first);
            assert!(readout.starts_with("Epoch 0 · Best "), "{readout}");
            assert!(readout.contains("Diversity"), "{readout}");
        });
    }

    #[gpui::test]
    fn space_toggles_between_running_and_paused(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, TEST_SIZE);
        app.update(cx, NQueensApp::toggle_run);
        assert!(app.read_with(cx, |app, _| app.is_playing()));
        app.update(cx, NQueensApp::toggle_run);
        cx.run_until_parked();
        assert_eq!(status(&app, cx), "Paused");
        app.update(cx, NQueensApp::toggle_run);
        assert!(app.read_with(cx, |app, _| app.is_playing()));
    }

    #[gpui::test]
    fn every_shortcut_has_an_action_handler(cx: &mut TestAppContext) {
        cx.update(|cx| cx.bind_keys(key_bindings()));
        let (app, cx) = cx.add_window_view(|window, cx| {
            NQueensApp::new_in_window(window, cx, None, &Saved::default())
        });
        cx.run_until_parked();

        cx.simulate_keystrokes("up up");
        assert_eq!(
            app.read_with(cx, |app, _| app.config.size),
            DEFAULT_BOARD_SIZE + 2
        );
        cx.simulate_keystrokes("m 1");
        app.read_with(cx, |app, _| {
            assert_eq!(app.config.solver, Solver::MinConflicts);
            assert_eq!(app.speed, Speed::Slow);
        });
        cx.simulate_keystrokes("4 g space");
        cx.run_until_parked();
        assert_eq!(
            app.read_with(cx, |app, _| app.status(&Theme::DARK).0),
            "Solved"
        );
        cx.simulate_keystrokes("r");
        assert_eq!(
            app.read_with(cx, |app, _| app.status(&Theme::DARK).0),
            "Ready"
        );
    }

    #[gpui::test]
    fn the_seed_field_takes_typed_digits_instead_of_shortcuts(cx: &mut TestAppContext) {
        cx.update(|cx| cx.bind_keys(key_bindings()));
        let (app, cx) = cx.add_window_view(|window, cx| {
            NQueensApp::new_in_window(window, cx, None, &Saved::default())
        });
        cx.run_until_parked();

        cx.update(|window, cx| app.update(cx, |app, cx| app.start_seed_edit(window, cx)));
        cx.run_until_parked();
        cx.simulate_keystrokes("1 2 x 3 backspace 4 space");
        app.read_with(cx, |app, _| {
            assert_eq!(app.seed_draft.as_ref().unwrap().text, "124");
            assert_eq!(app.speed, Speed::Max, "digits are not speed shortcuts");
            assert!(app.is_idle(), "space does not start a run");
        });
        cx.simulate_keystrokes("enter");
        app.read_with(cx, |app, _| {
            assert_eq!(app.config.seed, 124);
            assert!(app.seed_draft.is_none());
        });
        // Shortcuts work again once the seed is applied.
        cx.simulate_keystrokes("1");
        assert_eq!(app.read_with(cx, |app, _| app.speed), Speed::Slow);

        // A seed too large for 64 bits is flagged and not applied; Esc cancels it.
        cx.update(|window, cx| app.update(cx, |app, cx| app.start_seed_edit(window, cx)));
        cx.run_until_parked();
        cx.simulate_keystrokes("9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 enter");
        assert!(app.read_with(cx, |app, _| app.seed_draft.as_ref().unwrap().invalid));
        cx.simulate_keystrokes("escape");
        app.read_with(cx, |app, _| {
            assert!(app.seed_draft.is_none());
            assert_eq!(app.config.seed, 124);
        });
    }

    #[gpui::test]
    fn resize_stays_within_the_supported_range(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, MIN_BOARD_SIZE);
        app.update(cx, |app, cx| app.resize(-1, cx));
        assert_eq!(app.read_with(cx, |app, _| app.config.size), MIN_BOARD_SIZE);

        let app = new_app(cx, Solver::Ga, MAX_BOARD_SIZE);
        app.update(cx, |app, cx| app.resize(1, cx));
        assert_eq!(app.read_with(cx, |app, _| app.config.size), MAX_BOARD_SIZE);
    }

    #[gpui::test]
    fn settings_changes_are_saved_and_restored(cx: &mut TestAppContext) {
        let directory =
            std::env::temp_dir().join(format!("n_queens_app_settings_{}", std::process::id()));
        let path = directory.join("settings.json");
        let (app, cx) = cx.add_window_view(|window, cx| {
            let store = Some(Store::new(path.clone()));
            NQueensApp::new_in_window(window, cx, store, &Saved::default())
        });
        app.update(cx, |app, cx| {
            app.apply_preset(Preset::MinConflicts, cx);
            app.select_speed(Speed::Fast, cx);
            app.select_theme(ThemeChoice::Light, cx);
        });

        let saved = Store::new(path.clone()).load();
        assert_eq!(saved.speed, "fast");
        assert_eq!(saved.theme, "light");
        assert!(saved.window_width.is_some());
        let expected = app.read_with(cx, |app, _| app.config);
        assert_eq!(saved.config(MIN_BOARD_SIZE..=MAX_BOARD_SIZE), expected);

        let restored = cx.update(|_, cx| cx.new(|cx| NQueensApp::from_saved(cx, &saved)));
        restored.read_with(cx, |app, _| {
            assert_eq!(app.config, expected);
            assert_eq!(app.speed, Speed::Fast);
            assert_eq!(app.theme_choice, ThemeChoice::Light);
            assert!(app.store.is_none(), "an app without a store saves nothing");
        });

        // Closing the window saves state that changed without saving at once.
        assert!(saved.log_scale);
        app.update(cx, |app, _| app.log_scale = false);
        // The window holds the only other handle, so closing it releases the app.
        drop(app);
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
        let closed = Store::new(path).load();
        let _ = std::fs::remove_dir_all(&directory);
        assert!(!closed.log_scale);
    }

    #[gpui::test]
    fn copy_cli_command_puts_the_current_settings_on_the_clipboard(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::MinConflicts, 30);
        app.update(cx, NQueensApp::copy_cli_command);
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        let expected = app.read_with(cx, |app, _| crate::gui::export::cli_command(&app.config));
        assert_eq!(copied, Some(expected));
        assert!(app.read_with(cx, |app, _| app.notice.is_some()));
    }

    #[gpui::test]
    fn export_waits_for_a_run_that_is_not_moving(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, TEST_SIZE);
        assert!(!app.read_with(cx, |app, _| app.can_export()));
        app.update(cx, NQueensApp::run);
        assert!(!app.read_with(cx, |app, _| app.can_export()));
        cx.run_until_parked();
        assert!(app.read_with(cx, |app, _| app.can_export()));
    }
}
