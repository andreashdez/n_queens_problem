//! The app state and the window layout.
//!
//! The run controls and background driver live in [`driver`], the board in
//! [`board_panel`], the typed fields in [`field`], the keyboard shortcuts in [`keys`],
//! the chart panel in [`charts`], and the settings and history panel in [`side`].
//!
//! A playing or paused run holds the settings: they cannot change until it ends,
//! so a stray click or key cannot throw the run away.

mod batch_panel;
mod board_cursor;
mod board_panel;
mod charts;
mod comparison;
mod completion;
mod conflicts;
mod custom_presets;
mod driver;
mod dropdown;
mod explain;
mod field;
mod history_panel;
mod inspector;
mod keys;
mod minimap;
mod panels;
mod settings_panel;
mod side;
mod stats;
mod tabs;
mod timeline;
mod toolbar;

use std::{cell::Cell, collections::HashSet, rc::Rc, time::Duration};

use gpui::{
    Bounds, Context, Entity, FocusHandle, Focusable, MouseButton, Pixels, Rgba, ScrollHandle,
    SharedString, Size, Subscription, Task, Window, canvas, div, prelude::*, px, rgb,
};
use n_queens_problem::{
    Solver,
    ga::{SelectionStrategy, StopReason},
    run::{Progress, RunConfig},
};

pub use self::keys::{Quit, key_bindings, menus};
use self::{
    batch_panel::Batch,
    board_panel::{BoardDrag, BoardLayout},
    driver::{Phase, Replay, Request, Speed},
    dropdown::{Dropdown, OpenDropdown, Row},
    field::{Field, MAX_DIGITS},
    keys::KEY_CONTEXT,
    panels::{BOTH_EDGES, PADDING, Panel, SIDEBAR_GAP},
    timeline::Timeline,
};
#[cfg(any(test, target_family = "wasm"))]
use super::link;
use super::{
    board::{BoardMotion, Overlays, Viewport},
    chart::{Samples, Shown, Span},
    command_key::CommandKey,
    hints::{self, Hinted, Hints, StepHint},
    history::{RunHistory, Slot},
    number_input::NumberInput,
    presets::Preset,
    settings::{Direction, Section, Setting},
    store::{PanelPreferences, Saved, SavedConfig, Store},
    theme::{BoardOptions, BoardTheme, Theme, ThemeChoice},
    widgets::{compact_button, group_digits, tabular_figures},
};

const MIN_BOARD_SIZE: u16 = 4;
const MAX_BOARD_SIZE: u16 = 5_000;
/// How long a settings change waits before it is written, so a burst of changes,
/// such as holding ↑ to grow the board, costs one write. A browser can close the page
/// without telling the app, and writes to memory first, so there it does not wait.
const SAVE_DELAY: Duration =
    Duration::from_millis(if cfg!(target_family = "wasm") { 0 } else { 500 });
/// How much one pixel of vertical scrolling zooms the board or the charts, as a power of e.
const ZOOM_PER_PIXEL: f32 = 0.005;
/// Lines of scrolling from a mouse wheel, in pixels.
const SCROLL_LINE: f32 = 16.0;
/// Why a control is disabled while a run holds the settings.
const LOCKED_TIP: &str = "Stop or reset the run to change this";

/// The board size one step from `size`: steps of 1 below 100, 10 below 1,000, and
/// 100 above, landing on multiples of the step, so the whole range takes a couple of
/// hundred steps.
fn step_board_size(size: u16, direction: Direction) -> u16 {
    const fn step_above(size: u16) -> u16 {
        match size {
            0..100 => 1,
            100..1_000 => 10,
            _ => 100,
        }
    }
    let next = match direction {
        Direction::Up => {
            let step = step_above(size);
            (size / step + 1) * step
        }
        Direction::Down => {
            let below = size.saturating_sub(1);
            below / step_above(below) * step_above(below)
        }
    };
    next.clamp(MIN_BOARD_SIZE, MAX_BOARD_SIZE)
}

/// What the top of the side panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SideTab {
    Settings,
    History,
    Batch,
}

/// What the chart panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChartTab {
    /// The run on the board.
    Run,
    /// The two runs picked as A and B in the history.
    Compare,
}

/// A drag scrubs the full timeline, or pans from its original zoomed span.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ChartDrag {
    plot: &'static str,
    x: Pixels,
    span: Span,
    pan: bool,
    moved: bool,
}

/// How the charts draw their runs. All but the log scale last only as long as the window.
struct ChartView {
    log_scale: bool,
    diversity_collapsed: bool,
    differences_collapsed: bool,
    shown: Shown,
    /// Whether runs A and B are drawn in the comparison.
    shown_runs: [bool; 2],
}

pub struct NQueensApp {
    config: RunConfig,
    /// The settings that a link opened, and the reader's own, which stay saved until
    /// the reader changes something.
    linked: Option<(RunConfig, SavedConfig)>,
    speed: Speed,
    /// The latest progress of a run with the current settings; `None` until one starts.
    /// Shared with the board's canvas, so painting a frame copies no board.
    progress: Option<Rc<Progress>>,
    error: Option<SharedString>,
    phase: Phase,
    replay: Option<Replay>,
    request: Option<Request>,
    /// The run's history, one sample per epoch or pass, appended as the driver reports.
    history: Samples,
    timeline: Timeline,

    /// The column of the queen being inspected.
    selected_queen: Option<usize>,
    overlays: Overlays,
    board_motion: BoardMotion,
    stat_motion: stats::Motion,
    /// The board square under the pointer, as `(column, row)`.
    hovered_square: Option<(usize, usize)>,
    /// Where the board was last painted, to map the pointer to a square.
    board_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// What the last frame measured around the board, to make it the largest square
    /// that fits and the control bar and stats stack match it.
    board_layout: Rc<Cell<BoardLayout>>,
    /// The part of the board in view when zoomed in; `None` shows the whole board.
    board_zoom: Option<Viewport>,
    /// Focused by Tab, so the arrows move over the board's squares.
    board_focus: FocusHandle,
    board_drag: Option<BoardDrag>,
    map_drag: Option<minimap::MapDrag>,

    /// The field being typed into, if any.
    editing: Option<Field>,
    /// The text typed into the field being edited.
    field_input: Entity<NumberInput>,
    custom_presets: custom_presets::CustomPresets,

    /// Finished runs of this session.
    runs: RunHistory,
    /// The batch being run or last run.
    batch: Batch,
    /// The history entry the board shows, if it shows a finished run.
    shown_entry: Option<u32>,
    show_result: bool,
    side_tab: SideTab,
    focus_mode: bool,
    panels: PanelPreferences,
    resizing: bool,
    /// Disclosure state survives tab, solver, and preset changes in this window.
    expanded_sections: HashSet<Section>,
    /// Where the side panel's tab is scrolled to, for its scroll indicator.
    side_scroll: ScrollHandle,
    differences_scroll: ScrollHandle,
    attackers_scroll: ScrollHandle,
    /// The hint the keyboard is showing.
    explained: Option<hints::Shown>,
    /// The side panel's tab strip, focused by clicking a tab so ← and → move through it.
    side_tabs_focus: FocusHandle,
    batch_count_focus: FocusHandle,
    batch_filter_focus: FocusHandle,
    /// The open dropdown list, if any.
    dropdown: Option<OpenDropdown>,
    /// The control to focus again once the open list, field or dialog closes, if Tab
    /// had reached it. After a click, the window takes the keys back instead.
    return_focus: Option<FocusHandle>,
    /// Focused while a dropdown list is open, so it takes the arrow keys.
    dropdown_focus: FocusHandle,
    chart_tab: ChartTab,
    /// The chart panel's tab strip, focused like the side panel's.
    chart_tabs_focus: FocusHandle,

    /// The pointer's position across the charts, from 0.0 to 1.0, while it is over them.
    chart_hover: Option<f32>,
    /// The iteration the keys picked in a comparison; hovering reads out another.
    compare_pin: Option<u32>,
    /// The iterations the charts show when zoomed in; `None` follows the whole run.
    chart_span: Option<Span>,
    chart_drag: Option<ChartDrag>,
    chart_view: ChartView,
    /// Where the conflicts plot was last painted, to map the pointer to an iteration.
    plot_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,

    theme_choice: ThemeChoice,
    board_theme: BoardTheme,
    board_options: BoardOptions,
    /// Where settings are saved; `None` keeps them in memory only, as in tests.
    store: Option<Store>,
    /// The window's size, saved so the next launch opens at the same size.
    window_size: Option<Size<Pixels>>,
    /// The width inside the window, which decides between the sidebar and the drawer.
    content_width: Option<Pixels>,
    /// The panel open over the board while the window is too narrow for the sidebar.
    drawer: Option<Panel>,
    /// The pending settings write; replacing it restarts the delay.
    save_task: Option<Task<()>>,

    /// The key that shortcuts hold, for the tooltips and menus that name them.
    command_key: CommandKey,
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
        let mut app = Self::from_saved(cx, saved);
        app.content_width = Some(window.viewport_size().width);
        app.focus_handle.focus(window, cx);
        keys::check_view_menu(&app);
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        let subscriptions = vec![
            // Clicking away from a field keeps a value it takes.
            cx.on_blur(
                &app.field_input.focus_handle(cx),
                window,
                |this, window, cx| {
                    this.finish_edit(window, cx);
                },
            ),
            cx.on_blur(&app.dropdown_focus, window, |this, _, cx| {
                this.dropdown_blurred(cx);
            }),
            // The cursor goes with the focus.
            cx.on_blur(&app.board_focus, window, |this, _, cx| {
                this.leave_board(cx);
            }),
            // A focused control can go away, as Stop does when a run ends. The window
            // takes the keys then, or the shortcuts would stop working.
            cx.on_focus_lost(window, |this, window, cx| {
                this.focus_handle.focus(window, cx);
            }),
            // Any other key puts the hint away.
            cx.observe_keystrokes(|this, event, _, cx| {
                let steps = |action: &dyn gpui::Action| action.as_any().is::<StepHint>();
                if this.explained.is_some() && !event.action.as_deref().is_some_and(steps) {
                    this.explained = None;
                    cx.notify();
                }
            }),
            cx.observe_window_bounds(window, |this, window, _| {
                this.window_size = Some(window.window_bounds().get_bounds().size);
                this.window_resized(window.viewport_size().width);
            }),
            // Closing the window releases the app; quitting may not, so write on both.
            cx.on_release(|this, _| this.write_settings()),
            cx.on_app_quit(|this, _| {
                this.write_settings();
                async {}
            }),
        ];
        let runs = store.as_ref().map_or_default(|store| {
            RunHistory::from_saved(store.load_history(), MIN_BOARD_SIZE..=MAX_BOARD_SIZE)
        });
        Self {
            store,
            runs,
            window_size: Some(window.window_bounds().get_bounds().size),
            _subscriptions: subscriptions,
            ..app
        }
    }

    /// Starts from the run that the page's `address` links to, if it does.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn with_link(mut self, address: &str) -> Self {
        if let Some(config) = link::parse(address, &(MIN_BOARD_SIZE..=MAX_BOARD_SIZE)) {
            self.linked = Some((config, SavedConfig::from(&self.config)));
            self.config = config;
        }
        self
    }

    /// The app with default settings, saving nothing.
    #[cfg(test)]
    fn new(cx: &mut Context<Self>) -> Self {
        Self::from_saved(cx, &Saved::default())
    }

    fn from_saved(cx: &mut Context<Self>, saved: &Saved) -> Self {
        cx.default_global::<Hints>();
        Self {
            config: saved.run.config(MIN_BOARD_SIZE..=MAX_BOARD_SIZE),
            linked: None,
            speed: Speed::from_name(&saved.speed).unwrap_or(Speed::Slow),
            progress: None,
            error: None,
            phase: Phase::Idle,
            replay: None,
            request: None,
            history: Samples::default(),
            timeline: Timeline::default(),
            selected_queen: None,
            overlays: Overlays::default(),
            board_motion: BoardMotion::default(),
            stat_motion: stats::Motion::default(),
            hovered_square: None,
            board_bounds: Rc::default(),
            board_layout: Rc::default(),
            board_zoom: None,
            board_focus: cx.focus_handle().tab_stop(true),
            board_drag: None,
            map_drag: None,
            editing: None,
            field_input: cx.new(|cx| NumberInput::new(MAX_DIGITS, cx)),
            command_key: CommandKey::of_system(cx),
            custom_presets: custom_presets::CustomPresets::from_saved(&saved.custom_presets),
            runs: RunHistory::default(),
            batch: Batch::default(),
            shown_entry: None,
            show_result: false,
            side_tab: SideTab::Settings,
            focus_mode: false,
            panels: saved.panels,
            resizing: false,
            expanded_sections: HashSet::from([Section::General, Section::Algorithm]),
            side_scroll: ScrollHandle::new(),
            differences_scroll: ScrollHandle::new(),
            attackers_scroll: ScrollHandle::new(),
            explained: None,
            side_tabs_focus: cx.focus_handle().tab_stop(true),
            batch_count_focus: cx.focus_handle().tab_stop(true),
            batch_filter_focus: cx.focus_handle().tab_stop(true),
            return_focus: None,
            dropdown: None,
            dropdown_focus: cx.focus_handle(),
            chart_tab: ChartTab::Run,
            chart_tabs_focus: cx.focus_handle().tab_stop(true),
            chart_hover: None,
            compare_pin: None,
            chart_span: None,
            chart_drag: None,
            chart_view: ChartView {
                log_scale: saved.log_scale,
                diversity_collapsed: false,
                differences_collapsed: false,
                shown: Shown {
                    best: true,
                    average: true,
                    restarts: true,
                },
                shown_runs: [true; 2],
            },
            plot_bounds: Rc::default(),
            board_theme: BoardTheme::from_name(&saved.board_theme),
            board_options: saved.board_options,
            theme_choice: ThemeChoice::from_name(&saved.theme).unwrap_or(ThemeChoice::System),
            store: None,
            window_size: None,
            content_width: None,
            drawer: None,
            save_task: None,
            focus_handle: cx.focus_handle(),
            _subscriptions: Vec::new(),
        }
    }

    /// Notes the focused control before something else takes focus from it.
    fn remember_focus(&mut self, window: &Window, cx: &Context<Self>) {
        self.return_focus = window
            .last_input_was_keyboard()
            .then(|| window.focused(cx))
            .flatten();
    }

    /// Focuses the control noted by [`Self::remember_focus`], or else the window.
    fn restore_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.return_focus
            .take()
            .unwrap_or_else(|| self.focus_handle.clone())
            .focus(window, cx);
    }

    fn step_hint(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.explained = Hints::step(self.explained, forward, cx);
        cx.notify();
    }

    /// What the settings file should hold now.
    fn saved(&self) -> Saved {
        let run = match &self.linked {
            Some((linked, own)) if *linked == self.config => own.clone(),
            _ => SavedConfig::from(&self.config),
        };
        Saved {
            run,
            speed: self.speed.name().to_owned(),
            theme: self.theme_choice.name().to_owned(),
            board_theme: self.board_theme.label().to_ascii_lowercase(),
            board_options: self.board_options,
            log_scale: self.chart_view.log_scale,
            window_width: self.window_size.map(|size| size.width.into()),
            window_height: self.window_size.map(|size| size.height.into()),
            panels: self.panels,
            custom_presets: self.custom_presets.saved(),
        }
    }

    /// Saves the settings after [`SAVE_DELAY`], if this app has a settings file.
    fn persist(&mut self, cx: &Context<Self>) {
        if self.store.is_none() {
            return;
        }
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            this.update(cx, |app, _| app.write_settings()).ok();
        }));
    }

    /// Writes the settings now, if this app has a settings file.
    fn write_settings(&self) {
        if let Some(store) = &self.store
            && let Err(error) = store.save(&self.saved())
        {
            log::warn!(
                "could not save settings to {}: {error}",
                store.path().display()
            );
        }
    }

    /// Writes the run history now, if this app has a settings file. Runs finish
    /// seldom, so each change is written at once.
    fn write_history(&self) {
        if let Some(store) = &self.store
            && let Err(error) = store.save_history(&self.runs.to_saved())
        {
            log::warn!("could not save the run history: {error}");
        }
    }

    /// Puts a finished run back on the board, with its settings, while no run is going.
    fn show_entry(&mut self, id: u32, cx: &mut Context<Self>) {
        if !self.is_idle() {
            return;
        }
        let Some(entry) = self.runs.get(id) else {
            return;
        };
        self.timeline = Timeline::default();
        self.chart_hover = None;
        self.chart_drag = None;
        self.config = entry.config;
        let progress = Rc::new(entry.progress.clone());
        self.timeline.remember(Rc::clone(&progress));
        self.progress = Some(progress);
        self.history.replace(&entry.samples);
        self.reset_motion();
        self.error = None;
        self.selected_queen = None;
        self.shown_entry = Some(id);
        self.show_result = false;
        self.chart_span = None;
        self.chart_tab = ChartTab::Run;
        self.persist(cx);
        cx.notify();
    }

    /// Runs a finished run's settings again, while no run is going.
    fn rerun(&mut self, id: u32, cx: &mut Context<Self>) {
        if !self.is_idle() {
            return;
        }
        if let Some(config) = self.runs.get(id).map(|entry| entry.config) {
            self.config = config;
            self.persist(cx);
            self.run(cx);
        }
    }

    /// Picks a run as A or B, and shows the comparison once both are picked.
    fn pick_run(&mut self, slot: Slot, id: u32, cx: &mut Context<Self>) {
        self.runs.pick(slot, id);
        self.show_comparison(cx);
    }

    fn show_comparison(&mut self, cx: &mut Context<Self>) {
        self.return_to_latest();
        self.differences_scroll = ScrollHandle::new();
        self.chart_span = None;
        self.chart_tab = if self.runs.pair().is_some() {
            self.chart_view.shown_runs = [true; 2];
            self.reveal_panel(Panel::Charts, cx);
            ChartTab::Compare
        } else {
            ChartTab::Run
        };
        cx.notify();
    }

    /// Applies a settings change while no run holds the settings. A shown run no
    /// longer matches the change, so the board resets.
    fn update_config(&mut self, change: impl FnOnce(&mut RunConfig), cx: &mut Context<Self>) {
        if !self.is_idle() {
            return;
        }
        let before = self.config;
        change(&mut self.config);
        if self.config != before {
            self.persist(cx);
            self.reset(cx);
        }
    }

    fn resize(&mut self, direction: Direction, cx: &mut Context<Self>) {
        self.update_config(
            |config| config.size = step_board_size(config.size, direction),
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

    fn reset_motion(&mut self) {
        self.board_motion = BoardMotion::default();
        self.stat_motion = stats::Motion::default();
    }

    fn select_speed(&mut self, speed: Speed, cx: &mut Context<Self>) {
        // Speed only paces the driver, so a run in progress keeps going at the new pace.
        self.speed = speed;
        if speed != Speed::Slow {
            self.board_motion.stop_pieces();
            self.stat_motion = stats::Motion::default();
        }
        if let Some(replay) = &mut self.replay {
            replay.speed = speed;
        }
        self.persist(cx);
        cx.notify();
    }

    fn has_default_settings(&self) -> bool {
        self.config == RunConfig::new(self.config.solver, self.config.size, self.config.seed)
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
            return ("Paused", rgb(theme.warning));
        }
        match self.progress.as_ref().map(|progress| progress.stop_reason) {
            None if self.is_idle() => ("Ready", rgb(theme.muted_text)),
            None => ("Starting", rgb(theme.running)),
            Some(None) if self.replay.is_some() => ("Replaying", rgb(theme.running)),
            Some(None) => ("Running", rgb(theme.running)),
            Some(Some(reason)) => outcome(reason, theme),
        }
    }

    /// The run status always describes the driver. Label the board's own time
    /// separately, even if the driver finishes while a sample is pinned.
    fn iteration_label(&self) -> &'static str {
        match (
            self.config.solver,
            self.timeline.inspecting(),
            self.timeline.pinned(),
        ) {
            (Solver::Ga, false, _) => "Epoch",
            (Solver::MinConflicts, false, _) => "Pass",
            (Solver::Ga, true, true) => "Pinned epoch",
            (Solver::MinConflicts, true, true) => "Pinned pass",
            (Solver::Ga, true, false) => "Preview epoch",
            (Solver::MinConflicts, true, false) => "Preview pass",
        }
    }

    fn toggle_focus_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_mode = !self.focus_mode;
        self.layout_changed(window, cx);
    }

    fn layout_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_handle.focus(window, cx);
        self.resizing = false;
        self.map_drag = None;
        self.hovered_square = None;
        self.chart_drag = None;
        self.chart_hover = None;
        self.inspect_sample(None, cx);
        cx.notify();
    }
}

impl Render for NQueensApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme_choice.resolve(window.appearance());
        let viewport = window.viewport_size();
        let sidebar = self.sidebar_width(viewport);
        let board_width = f32::from(viewport.width)
            - BOTH_EDGES
            - sidebar.map_or(0.0, |width| width + SIDEBAR_GAP);
        let stats = self.render_stats(board_width, theme, window, cx);
        self.bind_actions(div(), cx)
            .font_features(tabular_figures())
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            // Clicking anywhere keeps the shortcuts working.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.focus_handle.focus(window, cx)),
            )
            .size_full()
            .relative()
            .p(px(PADDING))
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(theme.background))
            .text_color(rgb(theme.text))
            .when(self.explained.is_some(), |root| {
                root.on_mouse_move(cx.listener(|this, _, _, cx| {
                    this.explained = None;
                    cx.notify();
                }))
            })
            .child(canvas(|_, _, cx| Hints::clear(cx), |_, (), _, _| {}).absolute())
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .child(self.render_board(stats, theme, window, cx)),
            )
            .when_some(sidebar, |root, width| {
                root.child(self.divider(width, viewport, theme, cx))
                    .child(self.render_sidebar(width, theme, cx))
            })
            .children(self.render_drawer(viewport, theme, cx))
            .when(self.resizing, |root| root.child(Self::resize_overlay(cx)))
            .when_some(self.map_drag, |root, drag| {
                root.child(Self::map_overlay(drag, cx))
            })
            .children(self.preset_dialog(theme, cx))
            .children(self.explained.map(|shown| hints::overlay(shown, theme)))
    }
}

const fn strategy_label(strategy: SelectionStrategy) -> &'static str {
    match strategy {
        SelectionStrategy::Roulette => "Roulette",
        SelectionStrategy::Tournament => "Tournament",
    }
}

const fn solver_label(solver: Solver) -> &'static str {
    match solver {
        Solver::Ga => "Genetic algorithm",
        Solver::MinConflicts => "Min-conflicts",
    }
}

/// The solver's throughput, independent of the playback limit.
const fn rate_label(solver: Solver) -> &'static str {
    match solver {
        Solver::Ga => "Epochs/s",
        Solver::MinConflicts => "Passes/s",
    }
}

/// Epochs or passes per second of solver time.
fn iteration_rate(progress: &Progress) -> Option<String> {
    let seconds = progress.elapsed.as_secs_f64();
    (seconds > 0.0).then(|| group_digits(format!("{:.0}", f64::from(progress.iteration) / seconds)))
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
mod tests;
