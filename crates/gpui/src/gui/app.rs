//! The app state and the window layout.
//!
//! The run controls and background driver live in [`driver`], the board in
//! [`board_panel`], the typed fields in [`field`], the keyboard shortcuts in [`keys`],
//! the chart panel in [`charts`], and the settings and history panel in [`side`].
//!
//! A playing or paused run holds the settings: they cannot change until it ends,
//! so a stray click or key cannot throw the run away.

mod batch_panel;
mod board_panel;
mod charts;
mod comparison;
mod completion;
mod conflicts;
mod custom_presets;
mod driver;
mod dropdown;
mod field;
mod inspector;
mod keys;
mod minimap;
mod panels;
mod side;
mod tabs;
mod timeline;
mod toolbar;

use std::{cell::Cell, collections::HashSet, rc::Rc, time::Duration};

use gpui::{
    Bounds, Context, Div, Entity, FocusHandle, Focusable, MouseButton, Pixels, Rgba, ScrollHandle,
    SharedString, Size, Stateful, Subscription, Task, Window, div, prelude::*, px, relative, rgb,
};
use n_queens_problem::{
    Solver,
    ga::{SelectionStrategy, StopReason},
    run::{Progress, RunConfig},
};

pub use self::keys::{Quit, key_bindings, menus};
use self::{
    batch_panel::Batch,
    board_panel::{BoardDrag, BoardLayout, STATS_GAP, Stats, measure},
    driver::{Drive, Phase, Replay, Request, Speed},
    dropdown::{Dropdown, OpenDropdown, Row},
    field::{Field, MAX_DIGITS},
    keys::KEY_CONTEXT,
    panels::{BOTH_EDGES, PADDING, Panel, SIDEBAR_GAP},
    timeline::Timeline,
};
use super::{
    board::{BoardMotion, Overlays, Viewport},
    chart::{Samples, Shown, Span},
    history::{RunHistory, Slot},
    number_input::NumberInput,
    presets::Preset,
    settings::{Direction, Section, Setting},
    store::{PanelPreferences, Saved, SavedConfig, Store},
    theme::{BoardTheme, Theme, ThemeChoice},
    widgets::{
        StatStyle, accent_button, button, compact, compact_button, fit_labels, format_elapsed,
        group_digits, label, reserve_width, stat, tabular_figures, tip,
    },
};

/// Status, best conflicts and iteration. Outside Focus mode, also time, restarts and rate.
const ESSENTIAL_CARDS: u16 = 3;
const STAT_CARDS: u16 = 6;
const MIN_BOARD_SIZE: u16 = 4;
const MAX_BOARD_SIZE: u16 = 5_000;
/// How long a settings change waits before it is written, so a burst of changes,
/// such as holding ↑ to grow the board, costs one write.
const SAVE_DELAY: Duration = Duration::from_millis(500);
/// How much one pixel of vertical scrolling zooms the board or the charts, as a power of e.
const ZOOM_PER_PIXEL: f32 = 0.005;
/// Lines of scrolling from a mouse wheel, in pixels.
const SCROLL_LINE: f32 = 16.0;
const RUN_LABEL: &str = "▶ Run";
const RESUME_LABEL: &str = "▶ Resume";
const PAUSE_LABEL: &str = "⏸ Pause";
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
    x: Pixels,
    span: Span,
    pan: bool,
    moved: bool,
}

pub struct NQueensApp {
    config: RunConfig,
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
    /// The board square under the pointer, as `(column, row)`.
    hovered_square: Option<(usize, usize)>,
    /// Where the board was last painted, to map the pointer to a square.
    board_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// What the last frame measured around the board, to make it the largest square
    /// that fits and the control bar and stats stack match it.
    board_layout: Rc<Cell<BoardLayout>>,
    /// The part of the board in view when zoomed in; `None` shows the whole board.
    board_zoom: Option<Viewport>,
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
    /// The side panel's tab strip, focused by clicking a tab so ← and → move through it.
    side_tabs_focus: FocusHandle,
    /// The open dropdown list, if any.
    dropdown: Option<OpenDropdown>,
    /// Focused while a dropdown list is open, so it takes the arrow keys.
    dropdown_focus: FocusHandle,
    chart_tab: ChartTab,
    /// The chart panel's tab strip, focused like the side panel's.
    chart_tabs_focus: FocusHandle,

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
    board_theme: BoardTheme,
    /// Where settings are saved; `None` keeps them in memory only, as in tests.
    store: Option<Store>,
    /// The window's size, saved so the next launch opens at the same size.
    window_size: Option<Size<Pixels>>,
    /// The pending settings write; replacing it restarts the delay.
    save_task: Option<Task<()>>,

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
            cx.observe_window_bounds(window, |this, window, _| {
                this.window_size = Some(window.window_bounds().get_bounds().size);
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

    /// The app with default settings, saving nothing.
    #[cfg(test)]
    fn new(cx: &mut Context<Self>) -> Self {
        Self::from_saved(cx, &Saved::default())
    }

    fn from_saved(cx: &mut Context<Self>, saved: &Saved) -> Self {
        Self {
            config: saved.run.config(MIN_BOARD_SIZE..=MAX_BOARD_SIZE),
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
            hovered_square: None,
            board_bounds: Rc::default(),
            board_layout: Rc::default(),
            board_zoom: None,
            board_drag: None,
            map_drag: None,
            editing: None,
            field_input: cx.new(|cx| NumberInput::new(MAX_DIGITS, cx)),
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
            side_tabs_focus: cx.focus_handle(),
            dropdown: None,
            dropdown_focus: cx.focus_handle(),
            chart_tab: ChartTab::Run,
            chart_tabs_focus: cx.focus_handle(),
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
            board_theme: BoardTheme::from_name(&saved.board_theme),
            theme_choice: ThemeChoice::from_name(&saved.theme).unwrap_or(ThemeChoice::System),
            store: None,
            window_size: None,
            save_task: None,
            focus_handle: cx.focus_handle(),
            _subscriptions: Vec::new(),
        }
    }

    /// What the settings file should hold now.
    fn saved(&self) -> Saved {
        Saved {
            run: SavedConfig::from(&self.config),
            speed: self.speed.name().to_owned(),
            theme: self.theme_choice.name().to_owned(),
            board_theme: self.board_theme.label().to_ascii_lowercase(),
            log_scale: self.log_scale,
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
        self.board_motion = BoardMotion::default();
        let progress = Rc::new(entry.progress.clone());
        self.timeline.remember(Rc::clone(&progress));
        self.progress = Some(progress);
        self.history.replace(&entry.samples);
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
            ChartTab::Compare
        } else {
            ChartTab::Run
        };
        cx.notify();
    }

    fn clear_history(&mut self, cx: &mut Context<Self>) {
        self.return_to_latest();
        self.runs.clear();
        self.write_history();
        self.shown_entry = None;
        self.chart_tab = ChartTab::Run;
        self.chart_span = None;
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

    fn select_speed(&mut self, speed: Speed, cx: &mut Context<Self>) {
        // Speed only paces the driver, so a run in progress keeps going at the new pace.
        self.speed = speed;
        if speed != Speed::Slow {
            self.board_motion.stop_pieces();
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
            return ("Paused", rgb(theme.text));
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

    /// The bar shows the share of the iteration budget used, even if a run solves early.
    fn iteration_stat(&self, theme: &'static Theme) -> impl IntoElement {
        let progress = self.displayed().map(Rc::as_ref);
        let limit = group_digits(progress.map_or_else(
            || self.config.iteration_limit(),
            |progress| progress.iteration_limit,
        ));
        let iteration = self.displayed_iteration();
        let count = iteration.map_or_else(
            || "—".to_owned(),
            |iteration| format!("{} / {limit}", group_digits(iteration)),
        );
        stat(theme, self.iteration_label(), count, StatStyle::Secondary)
            .relative()
            // With tabular figures no count is wider than its limit.
            .child(reserve_width(format!("{limit} / {limit}")))
            .child(measure(&self.board_layout, |layout, bounds| {
                layout.card_width = Some(bounds.size.width);
            }))
            .when_some(progress, |card, progress| {
                #[allow(
                    clippy::cast_precision_loss,
                    reason = "The fraction only sizes a small bar."
                )]
                let used =
                    iteration.unwrap_or_default() as f32 / progress.iteration_limit.max(1) as f32;
                card.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_2()
                        .right_2()
                        .h(px(3.0))
                        .rounded_full()
                        .bg(rgb(theme.button))
                        .debug_selector(|| "budget-track".to_owned())
                        .child(
                            div()
                                .h_full()
                                .w(relative(used.min(1.0)))
                                .rounded_full()
                                .bg(rgb(theme.running))
                                .debug_selector(|| "budget-used".to_owned()),
                        ),
                )
            })
            .id("iteration-stat")
            .tooltip(tip(
                theme,
                "Steps taken out of the allowed maximum. A solution can be found at any step.",
            ))
    }

    const fn stat_count(&self) -> u16 {
        if self.focus_mode {
            ESSENTIAL_CARDS
        } else {
            STAT_CARDS
        }
    }

    /// The stats as a column when `stacked`, else as a row of equal cards, in two
    /// rows of three when the area is too narrow for one.
    fn render_stats(&self, stacked: bool, theme: &'static Theme) -> impl IntoElement {
        let (status, status_color) = self.status(theme);

        div()
            .flex()
            .flex_col()
            .when(!stacked, Styled::items_center)
            .gap_2()
            .child(
                div()
                    .map(|cards| {
                        if stacked {
                            cards.flex().flex_col()
                        } else {
                            let columns = self.board_layout.get().stats_columns(self.stat_count());
                            cards.grid().grid_cols_min_content(columns)
                        }
                    })
                    .gap(px(STATS_GAP))
                    .child(stat(
                        theme,
                        if self.timeline.inspecting() {
                            "Run status"
                        } else {
                            "Status"
                        },
                        status,
                        StatStyle::Primary(status_color),
                    ))
                    .child(self.conflict_stat(theme))
                    .child(self.iteration_stat(theme))
                    .when(!self.focus_mode, |cards| self.add_run_stats(cards, theme)),
            )
            .when_some(self.error.clone(), |stats, error| {
                stats.child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme.error))
                        // In a stack, the message wraps to the cards' width, not widens it.
                        .when(stacked, |message| message.w_0().min_w_full())
                        .child(error),
                )
            })
    }

    fn add_run_stats(&self, cards: Div, theme: &'static Theme) -> Div {
        let show = |format: fn(&Progress) -> String| {
            self.progress
                .as_deref()
                .map_or_else(|| "—".to_owned(), format)
        };
        if self.timeline.inspecting() {
            // These are the latest values, not measurements of the pinned board.
            let name = match self.config.solver {
                Solver::Ga => "Latest epoch",
                Solver::MinConflicts => "Latest pass",
            };
            return cards
                .child(stat(
                    theme,
                    name,
                    show(|p| group_digits(p.iteration)),
                    StatStyle::Secondary,
                ))
                .child(stat(
                    theme,
                    "Latest best",
                    show(|p| group_digits(p.board.get_conflicts_sum())),
                    StatStyle::Tertiary,
                ))
                .child(stat(
                    theme,
                    "Run time",
                    show(|p| format_elapsed(p.elapsed)),
                    StatStyle::Tertiary,
                ));
        }
        cards
            .child(stat(
                theme,
                "Solver time",
                show(|p| format_elapsed(p.elapsed)),
                StatStyle::Secondary,
            ))
            .child(stat(
                theme,
                "Restarts",
                show(|p| group_digits(p.restarts)),
                StatStyle::Tertiary,
            ))
            .child(
                stat(
                    theme,
                    rate_label(self.config.solver),
                    show(iteration_rate),
                    StatStyle::Tertiary,
                )
                .id("solver-rate")
                .tooltip(tip(
                    theme,
                    "Average steps per second of solver time, excluding pauses and playback delays",
                )),
            )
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

    /// The bar over the board: the run controls at its left, export and appearance at its
    /// right, on a second line when the board is too narrow for one.
    fn render_bar(&self, theme: &'static Theme, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(self.render_run_row(theme, cx))
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .gap_2()
                    .when(!self.focus_mode, |bar| {
                        bar.child(self.render_toolbar(theme, cx))
                            .when(self.panels.controls_hidden, |bar| {
                                bar.child(self.show_panel_button(Panel::Controls, theme, cx))
                            })
                            .when(self.panels.charts_hidden, |bar| {
                                bar.child(self.show_panel_button(Panel::Charts, theme, cx))
                            })
                    })
                    .child(
                        compact_button(
                            theme,
                            "focus-mode",
                            if self.focus_mode {
                                "Exit focus"
                            } else {
                                "Focus"
                            },
                            true,
                        )
                        .debug_selector(|| "focus-mode".to_owned())
                        .tooltip(tip(theme, "Toggle the sidebar and detailed statistics (F)"))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.toggle_focus_mode(window, cx)),
                        ),
                    ),
            )
            .children(self.completion_strip(theme, cx))
    }

    /// Run, Step, Stop, and Reset, and the speed limit.
    fn render_run_row(&self, theme: &'static Theme, cx: &Context<Self>) -> impl IntoElement {
        let main_button = fit_labels(
            compact(self.render_main_button(theme, cx)),
            &[RUN_LABEL, RESUME_LABEL, PAUSE_LABEL],
        );
        let can_step = self.can_step();
        let can_stop_run = !self.is_idle() && self.request != Some(Request::Stop);
        let reset_enabled = self.can_reset();
        let step_tip = if self.is_paused() {
            "Take one step (→)"
        } else if can_step {
            "Show a new run's starting board, paused (→)"
        } else {
            "Pause the run to step through it"
        };
        let cancel_tip = if self.timeline.inspecting() && can_stop_run {
            "Stop playback. Esc returns to the latest board."
        } else if self.replay.is_some() {
            "End replay and return to the original result (Esc)"
        } else if can_stop_run {
            "Stop the run and keep its board (Esc)"
        } else if self.request == Some(Request::Stop) {
            "Stopping…"
        } else {
            "No run to stop"
        };
        let reset_tip = if !reset_enabled {
            "The board is already clear"
        } else if self.is_idle() || self.replay.is_some() {
            "Clear the board (R)"
        } else {
            "Clear the board; the run is kept in the history as stopped (R)"
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(main_button)
            .child(
                compact_button(theme, "step", "Step", can_step)
                    .tooltip(tip(theme, step_tip))
                    .when(can_step, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| this.step(cx)))
                    }),
            )
            .child(fit_labels(
                if self.can_replay() {
                    compact_button(theme, "replay", "Replay", true)
                        .debug_selector(|| "Replay".to_owned())
                        .tooltip(tip(
                            theme,
                            "Watch again without adding to history (⇧R). Max replays at 10 steps/s.",
                        ))
                        .on_click(cx.listener(|this, _, _, cx| this.replay(cx)))
                } else {
                    compact_button(theme, "stop", "■ Stop", can_stop_run)
                        .tooltip(tip(theme, cancel_tip))
                        .when(can_stop_run, |button| {
                            button.on_click(cx.listener(|this, _, _, cx| this.stop(cx)))
                        })
                },
                &["■ Stop", "Replay"],
            ))
            .child(
                compact_button(theme, "reset", "Reset", reset_enabled)
                    .tooltip(tip(theme, reset_tip))
                    .when(reset_enabled, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| this.reset(cx)))
                    }),
            )
            .child(label(theme, "Playback").ml_1())
            .child(self.render_playback(theme, cx))
    }

    fn render_playback(&self, theme: &'static Theme, cx: &Context<Self>) -> impl IntoElement {
        let iterations = match self.config.solver {
            Solver::Ga => "epochs",
            Solver::MinConflicts => "passes",
        };

        let speed_open = self.is_open(Dropdown::Speed);
        let speed_toggle = fit_labels(
            compact_button(
                theme,
                "speed",
                format!(
                    "{} {}",
                    self.playback_speed().label(),
                    if speed_open { "▴" } else { "▾" }
                ),
                true,
            ),
            &["10/s ▾", "100/s ▾", "1k/s ▾", "Max ▾"],
        );
        let speed_rows = Speed::ALL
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
            speed_toggle,
            format!("The most {iterations} a run takes a second (1–4)"),
            speed_rows,
            theme,
            cx,
        )
    }

    /// Run, Resume, or Pause, whichever the run's phase allows.
    fn render_main_button(&self, theme: &'static Theme, cx: &Context<Self>) -> Stateful<Div> {
        match self.phase {
            Phase::Idle => accent_button(theme, "run", RUN_LABEL, true)
                .tooltip(tip(theme, "Start a run with these settings (Space)"))
                .on_click(cx.listener(|this, _, _, cx| this.run(cx))),
            Phase::Paused(_) => accent_button(theme, "run", RESUME_LABEL, true)
                .tooltip(tip(theme, "Resume the run (Space)"))
                .on_click(cx.listener(|this, _, _, cx| this.run(cx))),
            Phase::Driving {
                mode: Drive::Play, ..
            } => {
                let can_pause = self.request.is_none();
                let pause_tip = match self.request {
                    None => "Pause the run (Space)",
                    Some(Request::Pause) => "Pausing…",
                    Some(Request::Stop) => "Stopping…",
                };
                button(theme, "pause", PAUSE_LABEL, can_pause)
                    .tooltip(tip(theme, pause_tip))
                    .when(can_pause, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| this.pause(cx)))
                    })
            }
            Phase::Driving {
                mode: Drive::Step, ..
            } => button(theme, "run", RUN_LABEL, false),
        }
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
        // The navigator belongs beside the board, never over a playable square.
        let zoomed = !self.viewport().is_full();
        let stacked =
            zoomed || stats_beside(board_width, f32::from(viewport.height), self.stat_count());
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
                    .child(self.render_board(
                        self.render_bar(theme, cx),
                        if stacked {
                            Stats::Beside(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap_2()
                                    .child(self.render_stats(true, theme))
                                    .when(zoomed, |stack| stack.child(self.minimap(theme, cx))),
                            )
                        } else {
                            Stats::Below(div().child(self.render_stats(false, theme)))
                        },
                        theme,
                        cx,
                    )),
            )
            .when_some(sidebar, |root, width| {
                root.child(self.divider(theme, cx))
                    .child(self.render_sidebar(width, theme, cx))
            })
            .when(self.resizing, |root| root.child(Self::resize_overlay(cx)))
            .when_some(self.map_drag, |root, drag| {
                root.child(Self::map_overlay(drag, cx))
            })
            .children(self.preset_dialog(theme, cx))
    }
}

/// Whether the stats stand beside the board rather than under it: beside
/// when that leaves the board at least as large, as in a window wider than it is
/// tall. The heights and width here are the layout's, rounded.
fn stats_beside(width: f32, window_height: f32, cards: u16) -> bool {
    /// The control bar above the board, and the gap under it.
    const ABOVE: f32 = 41.0 + inspector::INSPECTOR_HEIGHT;
    /// A stat card's width and height.
    const CARD: (f32, f32) = (118.0, 51.0);
    /// The stack of stats beside the board, and the gap between them.
    const STACK: f32 = CARD.0 + 16.0;
    let height = window_height - BOTH_EDGES - ABOVE;
    // A row of stats under the board, and the gap over it; two rows when one does not
    // fit across, as `BoardLayout::stats_columns` decides.
    // Include a gap between adjacent cards, with no trailing gap.
    let extent = |count: f32, length: f32| count.mul_add(length + STATS_GAP, -STATS_GAP);
    let rows = if width >= extent(f32::from(cards), CARD.0) {
        1.0
    } else {
        2.0
    };
    // Only the row containing Best conflicts has an extra line.
    let under_stats = 16.0 + extent(rows, CARD.1) + conflicts::CAPTION_HEIGHT;
    let beside = (width - STACK).min(height);
    let under = width.min(height - under_stats);
    beside >= under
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
fn iteration_rate(progress: &Progress) -> String {
    let seconds = progress.elapsed.as_secs_f64();
    if seconds > 0.0 {
        group_digits(format!("{:.0}", f64::from(progress.iteration) / seconds))
    } else {
        "—".to_owned()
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
mod tests;
