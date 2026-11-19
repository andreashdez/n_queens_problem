//! The app state, the background run driver, and the window layout.
//!
//! A run is owned by exactly one place at a time: a background driver task while it
//! plays or takes a step, or [`Phase::Paused`] while it waits. Pausing hands the run
//! back to the app, so a paused run costs nothing.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    AsyncApp, Bounds, Context, FocusHandle, KeyBinding, MouseButton, MouseMoveEvent, Pixels, Point,
    Rgba, SharedString, Task, WeakEntity, Window, canvas, div, prelude::*, px, rgb,
};
use n_queens_problem_gpui::{
    Solver,
    ga::{SelectionStrategy, StopReason},
    run::{Progress, Run, RunConfig, Sample},
};

use super::{
    board::BoardView,
    chart::{self, ChartData},
    settings::{Direction, Setting},
    theme::Theme,
    widgets::{accent_button, button, format_elapsed, group_digits, label, stat, step_button},
};

const MIN_BOARD_SIZE: u16 = 4;
const MAX_BOARD_SIZE: u16 = 100;
const DEFAULT_BOARD_SIZE: u16 = 8;
const DEFAULT_SEED: u64 = 42;
const BOARD_PIXELS: f32 = 560.0;
/// Solver time per slice; about one frame, so progress redraws at roughly display rate.
const SLICE_BUDGET: Duration = Duration::from_millis(16);
const CHART_PANEL_WIDTH: f32 = 340.0;
const AXIS_LABEL_WIDTH: f32 = 36.0;
/// How often a speed-limited run checks whether it may take more steps.
const PACE_TICK: Duration = Duration::from_millis(16);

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

/// The window's keyboard shortcuts. They are listed for the user in [`SHORTCUT_HINT`].
pub fn key_bindings() -> Vec<KeyBinding> {
    let context = Some(KEY_CONTEXT);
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

const SHORTCUT_HINT: &str =
    "Space run/pause · → step · Esc stop · R reset · ↑↓ size · N new seed · G/M solver · 1–4 speed";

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

pub struct NQueensApp {
    config: RunConfig,
    speed: Speed,
    /// The latest progress of a run with the current settings; `None` until one starts.
    progress: Option<Progress>,
    error: Option<SharedString>,
    phase: Phase,
    request: Option<Request>,
    /// The run's history, one sample per epoch or pass, appended as the driver reports.
    history: Vec<Sample>,
    /// The pointer's position across the charts, from 0.0 to 1.0, while it is over them.
    chart_hover: Option<f32>,
    /// Where the conflicts plot was last painted, to map the pointer to an iteration.
    plot_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Keeps keyboard focus in the window, so shortcuts reach it.
    focus_handle: FocusHandle,
}

impl NQueensApp {
    /// The app as the root of `window`: focused for shortcuts, and redrawn when the
    /// system switches between light and dark.
    pub fn new_in_window(window: &mut Window, cx: &Context<Self>) -> Self {
        let app = Self::new(cx);
        app.focus_handle.focus(window);
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        app
    }

    fn new(cx: &Context<Self>) -> Self {
        Self {
            config: RunConfig::new(Solver::Ga, DEFAULT_BOARD_SIZE, DEFAULT_SEED),
            speed: Speed::Max,
            progress: None,
            error: None,
            phase: Phase::Idle,
            request: None,
            history: Vec::new(),
            chart_hover: None,
            plot_bounds: Rc::default(),
            focus_handle: cx.focus_handle(),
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
            }
            driving @ Phase::Driving { .. } => {
                self.phase = driving;
                self.request = Some(Request::Stop);
            }
        }
        cx.notify();
    }

    /// Cancels any run and clears the board.
    fn reset(&mut self, cx: &mut Context<Self>) {
        self.phase = Phase::Idle;
        self.request = None;
        self.progress = None;
        self.error = None;
        self.history.clear();
        cx.notify();
    }

    fn drive(&mut self, source: Source, mode: Drive, cx: &mut Context<Self>) {
        if matches!(source, Source::New(_)) {
            self.progress = None;
            self.error = None;
            self.history.clear();
        }
        self.request = None;
        let task = cx.spawn(async move |this, cx| drive_run(this, cx, source, mode).await);
        // Replacing the phase drops any earlier driver, which cancels it.
        self.phase = Phase::Driving { mode, _task: task };
        cx.notify();
    }

    fn show_progress(&mut self, progress: Progress, samples: Vec<Sample>, cx: &mut Context<Self>) {
        self.history.extend(samples);
        if progress.is_finished() {
            self.phase = Phase::Idle;
            self.request = None;
        }
        self.progress = Some(progress);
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
        self.phase = if progress.is_finished() {
            Phase::Idle
        } else {
            Phase::Paused(run)
        };
        self.progress = Some(progress);
        cx.notify();
    }

    fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.phase = Phase::Idle;
        self.request = None;
        self.error = Some(message.into());
        cx.notify();
    }

    /// Applies a settings change. A shown run no longer matches it, so the board resets.
    fn update_config(&mut self, change: impl FnOnce(&mut RunConfig), cx: &mut Context<Self>) {
        let before = self.config;
        change(&mut self.config);
        if self.config != before {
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

    fn select_speed(&mut self, speed: Speed, cx: &mut Context<Self>) {
        // Speed only paces the driver, so a run in progress keeps going at the new pace.
        self.speed = speed;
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
            Some(None) => ("Running", rgb(theme.running)),
            Some(Some(StopReason::Solved)) => ("Solved", rgb(theme.solved)),
            Some(Some(StopReason::EpochLimit)) => ("Limit reached", rgb(theme.warning)),
            Some(Some(StopReason::Cancelled)) => ("Stopped", rgb(theme.warning)),
            Some(Some(StopReason::Unsolvable)) => ("No solution", rgb(theme.error)),
        }
    }

    fn render_board(&self, theme: &'static Theme) -> impl IntoElement {
        let (positions, conflicts) = self.progress.as_ref().map_or_default(|progress| {
            (
                progress.board.get_positions().to_vec(),
                progress.board.get_conflicts().to_vec(),
            )
        });
        let board = BoardView {
            size: self.config.size,
            positions,
            conflicts,
            theme,
        };
        div()
            .border_2()
            .border_color(rgb(theme.board_border))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, cx| board.paint(bounds, window, cx),
                )
                .size(px(BOARD_PIXELS)),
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
                    .child(
                        div()
                            .w(px(96.0))
                            .flex()
                            .justify_center()
                            .child(self.config.seed.to_string()),
                    )
                    .child(
                        button(theme, "new-seed", "New seed", true)
                            .on_click(cx.listener(|this, _, _, cx| this.new_seed(cx))),
                    ),
            )
            .child(self.render_run_row(theme, cx))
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

    fn hover_chart(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(bounds) = self.plot_bounds.get() else {
            return;
        };
        let fraction = ((position.x - bounds.left()) / bounds.size.width).clamp(0.0, 1.0);
        if self.chart_hover != Some(fraction) {
            self.chart_hover = Some(fraction);
            cx.notify();
        }
    }

    fn leave_chart(&mut self, cx: &mut Context<Self>) {
        if self.chart_hover.take().is_some() {
            cx.notify();
        }
    }

    /// The readout above the charts: the hovered sample, or else the latest one.
    fn chart_readout(&self, hovered: Option<Sample>) -> String {
        let Some(sample) = hovered.or_else(|| self.history.last().copied()) else {
            return "Run a search to chart its progress.".to_owned();
        };
        let (iteration_label, average_label) = series_labels(self.config.solver);
        let mut parts = vec![
            format!("{iteration_label} {}", group_digits(sample.iteration)),
            format!("Best {}", group_digits(sample.best_conflicts)),
            // Min-conflicts' current board is one board, so its count is whole.
            match sample.diversity {
                Some(_) => format!("{average_label} {:.1}", sample.average_conflicts),
                None => format!("{average_label} {:.0}", sample.average_conflicts),
            },
        ];
        if let Some(diversity) = sample.diversity {
            parts.push(format!("Diversity {:.0} %", diversity * 100.0));
        }
        if sample.restarted {
            parts.push("Restart".to_owned());
        }
        parts.join(" · ")
    }

    fn render_charts(&self, theme: &'static Theme, cx: &Context<Self>) -> impl IntoElement {
        let hovered = self
            .chart_hover
            .and_then(|fraction| chart::sample_at(&self.history, fraction));
        let readout = self.chart_readout(hovered);
        let data = Rc::new(ChartData::new(&self.history, hovered, theme));
        let (iteration_label, average_label) = series_labels(self.config.solver);
        let has_diversity = self.config.solver == Solver::Ga;

        let conflicts_plot = {
            let data = Rc::clone(&data);
            let plot_bounds = Rc::clone(&self.plot_bounds);
            canvas(
                move |bounds, _, _| plot_bounds.set(Some(bounds)),
                move |bounds, (), window, _| chart::paint_conflicts(bounds, &data, window),
            )
            .flex_1()
            .h(px(120.0))
        };
        let diversity_plot = has_diversity.then(|| {
            let data = Rc::clone(&data);
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| chart::paint_diversity(bounds, &data, window),
            )
            .flex_1()
            .h(px(44.0))
        });

        div()
            .w(px(CHART_PANEL_WIDTH))
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .rounded_lg()
            .bg(rgb(theme.panel))
            .child(chart_header(theme, average_label))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.muted_text))
                    .child(readout),
            )
            .child(
                div()
                    .id("charts")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                        this.hover_chart(event.position, cx);
                    }))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !hovered {
                            this.leave_chart(cx);
                        }
                    }))
                    .child(plot_row(
                        theme,
                        group_digits(format!("{:.0}", data.y_max)),
                        "0",
                        conflicts_plot,
                    ))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .pl(px(AXIS_LABEL_WIDTH + 4.0))
                            .text_xs()
                            .text_color(rgb(theme.muted_text))
                            .child("0")
                            .child(format!(
                                "{iteration_label} {}",
                                group_digits(data.last_iteration)
                            )),
                    )
                    .when_some(diversity_plot, |charts, plot| {
                        charts
                            .child(
                                div()
                                    .pt_1()
                                    .flex()
                                    .justify_between()
                                    .child(label(theme, "Diversity"))
                                    .child(legend_entry(
                                        theme,
                                        theme.series_diversity,
                                        "Distinct boards",
                                    )),
                            )
                            .child(plot_row(theme, "100 %".to_owned(), "0 %", plot))
                    }),
            )
    }

    fn render_settings(&self, theme: &'static Theme, cx: &Context<Self>) -> impl IntoElement {
        let config = &self.config;
        let can_restore = !self.has_default_settings();
        let rows = Setting::visible(config).map(|setting| {
            let id = setting as usize;
            let can_lower = setting.can_step(config, Direction::Down);
            let can_raise = setting.can_step(config, Direction::Up);
            let value_color = if setting.is_changed(config) {
                theme.changed_text
            } else {
                theme.text
            };
            setting_row(theme, setting.label()).child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        step_button(theme, ("setting-down", id), "−", can_lower).when(
                            can_lower,
                            |button| {
                                button.on_click(cx.listener(move |this, _, _, cx| {
                                    this.step_setting(setting, Direction::Down, cx);
                                }))
                            },
                        ),
                    )
                    .child(
                        div()
                            .w(px(72.0))
                            .flex()
                            .justify_center()
                            .text_color(rgb(value_color))
                            .child(setting.value(config)),
                    )
                    .child(step_button(theme, ("setting-up", id), "+", can_raise).when(
                        can_raise,
                        |button| {
                            button.on_click(cx.listener(move |this, _, _, cx| {
                                this.step_setting(setting, Direction::Up, cx);
                            }))
                        },
                    )),
            )
        });

        let strategy_row = (config.solver == Solver::Ga).then(|| {
            let strategies = [
                (SelectionStrategy::Roulette, "Roulette"),
                (SelectionStrategy::Tournament, "Tournament"),
            ];
            setting_row(theme, "Selection").child(div().flex().gap_1().children(strategies.map(
                |(strategy, name)| {
                    accent_button(theme, name, name, strategy == config.ga.selection_strategy)
                        .px_2()
                        .py_0()
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.select_strategy(strategy, cx)),
                        )
                },
            )))
        });

        div()
            .w(px(CHART_PANEL_WIDTH))
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .rounded_lg()
            .bg(rgb(theme.panel))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_lg().child("Settings"))
                    .child(
                        step_button(theme, "defaults", "Defaults", can_restore).when(
                            can_restore,
                            |button| {
                                button.on_click(cx.listener(|this, _, _, cx| {
                                    this.restore_default_settings(cx);
                                }))
                            },
                        ),
                    ),
            )
            .child(label(theme, solver_label(config.solver)))
            .children(strategy_row)
            .children(rows)
            .child(
                div()
                    .pt_2()
                    .text_xs()
                    .text_color(rgb(theme.muted_text))
                    .child("Changing a setting clears the board. Values in blue differ from the defaults."),
            )
    }
}

impl NQueensApp {
    fn bind_actions(root: gpui::Div, cx: &Context<Self>) -> gpui::Div {
        root.on_action(cx.listener(|this, _: &ToggleRun, _, cx| this.toggle_run(cx)))
            .on_action(cx.listener(|this, _: &StepOnce, _, cx| this.step(cx)))
            .on_action(cx.listener(|this, _: &StopRun, _, cx| this.stop(cx)))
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
        let theme = Theme::for_appearance(window.appearance());
        Self::bind_actions(div(), cx)
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            // Clicking anywhere keeps the shortcuts working.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, _| this.focus_handle.focus(window)),
            )
            .size_full()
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
                    .child(self.render_board(theme))
                    .child(self.render_stats(theme))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme.muted_text))
                            .child(SHORTCUT_HINT),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(self.render_settings(theme, cx))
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

/// The iteration name and the second conflicts series' name for a solver.
const fn series_labels(solver: Solver) -> (&'static str, &'static str) {
    match solver {
        Solver::Ga => ("Epoch", "Average"),
        Solver::MinConflicts => ("Pass", "Current board"),
    }
}

/// The charts' title and the legend for the conflicts series.
fn chart_header(theme: &Theme, average_label: &'static str) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(div().text_lg().child("Progress"))
        .child(
            div()
                .flex()
                .gap_3()
                .child(legend_entry(theme, theme.series_best, "Best"))
                .child(legend_entry(theme, theme.series_average, average_label)),
        )
}

/// A plot with its y-axis's top and bottom values to its left.
fn plot_row(theme: &Theme, top: String, bottom: &'static str, plot: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .gap_1()
        .child(
            div()
                .w(px(AXIS_LABEL_WIDTH))
                .flex()
                .flex_col()
                .justify_between()
                .items_end()
                .text_xs()
                .text_color(rgb(theme.muted_text))
                .child(top)
                .child(bottom),
        )
        .child(plot)
}

/// A short line in the series color beside the series name.
fn legend_entry(theme: &Theme, color: u32, name: &'static str) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .text_xs()
        .text_color(rgb(theme.muted_text))
        .child(div().w(px(12.0)).h(px(2.0)).rounded_sm().bg(rgb(color)))
        .child(name)
}

const fn solver_label(solver: Solver) -> &'static str {
    match solver {
        Solver::Ga => "Genetic algorithm",
        Solver::MinConflicts => "Min-conflicts",
    }
}

fn setting_row(theme: &Theme, name: &'static str) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(label(theme, name))
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, TestAppContext};

    use super::*;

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
            let first = chart::sample_at(&app.history, 0.0);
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
        let (app, cx) = cx.add_window_view(|window, cx| NQueensApp::new_in_window(window, cx));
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
    fn resize_stays_within_the_supported_range(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, MIN_BOARD_SIZE);
        app.update(cx, |app, cx| app.resize(-1, cx));
        assert_eq!(app.read_with(cx, |app, _| app.config.size), MIN_BOARD_SIZE);

        let app = new_app(cx, Solver::Ga, MAX_BOARD_SIZE);
        app.update(cx, |app, cx| app.resize(1, cx));
        assert_eq!(app.read_with(cx, |app, _| app.config.size), MAX_BOARD_SIZE);
    }
}
