//! Desktop GUI for the N-Queens solvers, built with gpui.
//!
//! Pick a solver, board size, and seed, then run. Solvers run on gpui's background
//! executor in frame-sized slices, so the window stays responsive and the board and
//! stats update live while a run is in progress.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui::{
    App, Application, Bounds, Context, Hsla, Rgba, SharedString, Task, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, rgb, size,
};
use n_queens_problem_gpui::{
    Solver,
    ga::StopReason,
    run::{Progress, Run, RunConfig},
};

const MIN_BOARD_SIZE: u16 = 4;
const MAX_BOARD_SIZE: u16 = 32;
const DEFAULT_BOARD_SIZE: u16 = 8;
const DEFAULT_SEED: u64 = 42;
const BOARD_PIXELS: f32 = 560.0;
/// Solver time per slice; about one frame, so progress redraws at roughly display rate.
const SLICE_BUDGET: Duration = Duration::from_millis(16);

const BACKGROUND: u32 = 0x1e_21_27;
const PANEL: u32 = 0x27_2b_33;
const TEXT: u32 = 0xe6_e6_e6;
const MUTED_TEXT: u32 = 0x9a_a0_ab;
const DISABLED_TEXT: u32 = 0x5c_62_6d;
const BUTTON: u32 = 0x3a_3f_4b;
const BUTTON_HOVER: u32 = 0x4b_52_61;
const BUTTON_ACTIVE: u32 = 0x2c_30_39;
const ACCENT: u32 = 0x2f_6f_d0;
const ACCENT_HOVER: u32 = 0x3a_7d_e0;
const RUNNING_COLOR: u32 = 0x6c_a8_ff;
const SOLVED_COLOR: u32 = 0x5f_c9_7a;
const WARNING_COLOR: u32 = 0xe0_b0_4f;
const ERROR_COLOR: u32 = 0xff_6b_6b;

/// A run being stepped in the background. Dropping it cancels the task.
struct ActiveRun {
    stop_requested: Arc<AtomicBool>,
    _task: Task<()>,
}

struct NQueensApp {
    solver: Solver,
    size: u16,
    seed: u64,
    /// The latest progress of a run with the current settings; `None` until one starts.
    progress: Option<Progress>,
    error: Option<SharedString>,
    active: Option<ActiveRun>,
}

impl NQueensApp {
    const fn new() -> Self {
        Self {
            solver: Solver::Ga,
            size: DEFAULT_BOARD_SIZE,
            seed: DEFAULT_SEED,
            progress: None,
            error: None,
            active: None,
        }
    }

    const fn is_running(&self) -> bool {
        self.active.is_some()
    }

    const fn can_reset(&self) -> bool {
        self.is_running() || self.progress.is_some() || self.error.is_some()
    }

    /// Replaces any current run with a new one for the current settings.
    fn run(&mut self, cx: &mut Context<Self>) {
        let config = RunConfig {
            solver: self.solver,
            size: self.size,
            seed: self.seed,
        };
        let stop_requested = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop_requested);

        let task = cx.spawn(async move |this, cx| {
            let background = cx.background_executor().clone();
            let mut run = match background.spawn(async move { Run::start(config) }).await {
                Ok(run) => run,
                Err(error) => {
                    log::error!("invalid run config: {error}");
                    this.update(cx, |app, cx| app.fail(error.to_string(), cx))
                        .ok();
                    return;
                }
            };

            loop {
                let stop_flag = Arc::clone(&stop_flag);
                let (returned, progress) = background
                    .spawn(async move {
                        if stop_flag.load(Ordering::Relaxed) {
                            run.cancel();
                        } else {
                            run.step_for(SLICE_BUDGET);
                        }
                        let progress = run.progress();
                        (run, progress)
                    })
                    .await;
                run = returned;

                let finished = progress.is_finished();
                let window_open = this
                    .update(cx, |app, cx| app.show_progress(progress, cx))
                    .is_ok();
                if finished || !window_open {
                    break;
                }
            }
        });

        // Dropping the previous run cancels its task; a slice already on a worker
        // finishes within the budget and its result is discarded.
        self.active = Some(ActiveRun {
            stop_requested,
            _task: task,
        });
        self.progress = None;
        self.error = None;
        cx.notify();
    }

    fn show_progress(&mut self, progress: Progress, cx: &mut Context<Self>) {
        if progress.is_finished() {
            self.active = None;
        }
        self.progress = Some(progress);
        cx.notify();
    }

    fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.active = None;
        self.error = Some(message.into());
        cx.notify();
    }

    /// Asks the run to stop after its current slice; it then reports itself as stopped.
    fn stop(&self) {
        if let Some(active) = &self.active {
            active.stop_requested.store(true, Ordering::Relaxed);
        }
    }

    /// Cancels any run and clears the board.
    fn reset(&mut self, cx: &mut Context<Self>) {
        self.active = None;
        self.progress = None;
        self.error = None;
        cx.notify();
    }

    /// Applies a settings change. The shown run no longer matches it, so the board resets.
    fn change_settings(&mut self, change: impl FnOnce(&mut Self), cx: &mut Context<Self>) {
        let before = (self.solver, self.size, self.seed);
        change(self);
        if (self.solver, self.size, self.seed) != before {
            self.reset(cx);
        }
    }

    fn resize(&mut self, delta: i32, cx: &mut Context<Self>) {
        self.change_settings(
            |app| {
                let next = (i32::from(app.size) + delta)
                    .clamp(i32::from(MIN_BOARD_SIZE), i32::from(MAX_BOARD_SIZE));
                app.size = u16::try_from(next).unwrap_or(DEFAULT_BOARD_SIZE);
            },
            cx,
        );
    }

    fn select_solver(&mut self, solver: Solver, cx: &mut Context<Self>) {
        self.change_settings(|app| app.solver = solver, cx);
    }

    fn new_seed(&mut self, cx: &mut Context<Self>) {
        // A short seed is easier to read and note down than a full u64.
        let seed = u64::from(rand::random::<u32>());
        self.change_settings(|app| app.seed = seed, cx);
    }

    fn render_board(&self) -> impl IntoElement {
        let size = usize::from(self.size);
        let cell = BOARD_PIXELS / f32::from(self.size);
        let (positions, conflicts) = self.progress.as_ref().map_or_default(|progress| {
            (
                progress.board.get_positions(),
                progress.board.get_conflicts(),
            )
        });

        div()
            .flex()
            .flex_col()
            .border_2()
            .border_color(rgb(0x3d_2b_1f))
            .children((0..size).map(|row| {
                div().flex().children((0..size).map(move |column| {
                    let square: Hsla = if (row + column) % 2 == 0 {
                        rgb(0xf0_d9_b5).into()
                    } else {
                        rgb(0xb5_88_63).into()
                    };
                    let has_queen = positions.get(column).map(|&y| usize::from(y)) == Some(row);
                    let attacked = conflicts.get(column).copied().unwrap_or(0) > 0;
                    let queen_color = if attacked {
                        rgb(0xc0_1c_28)
                    } else {
                        rgb(0x1a_1a_1a)
                    };

                    div()
                        .size(px(cell))
                        .bg(square)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(cell * 0.7))
                        .text_color(queen_color)
                        .when(has_queen, |square| square.child("♛"))
                }))
            }))
    }

    /// The run's state as a label and its color.
    fn status(&self) -> (&'static str, Rgba) {
        if self.error.is_some() {
            return ("Error", rgb(ERROR_COLOR));
        }
        let Some(progress) = &self.progress else {
            return if self.is_running() {
                ("Starting", rgb(RUNNING_COLOR))
            } else {
                ("Ready", rgb(MUTED_TEXT))
            };
        };
        match progress.stop_reason {
            None => ("Running", rgb(RUNNING_COLOR)),
            Some(StopReason::Solved) => ("Solved", rgb(SOLVED_COLOR)),
            Some(StopReason::EpochLimit) => ("Limit reached", rgb(WARNING_COLOR)),
            Some(StopReason::Cancelled) => ("Stopped", rgb(WARNING_COLOR)),
            Some(StopReason::Unsolvable) => ("No solution", rgb(ERROR_COLOR)),
        }
    }

    fn render_stats(&self) -> impl IntoElement {
        let (status, status_color) = self.status();
        let iteration_label = match self.solver {
            Solver::Ga => "Epoch",
            Solver::MinConflicts => "Pass",
        };
        let progress = self.progress.as_ref();
        let iteration = progress.map_or_else(
            || "—".to_owned(),
            |progress| {
                format!(
                    "{} / {}",
                    group_digits(progress.iteration),
                    group_digits(progress.iteration_limit)
                )
            },
        );
        let conflicts = progress.map_or_else(
            || "—".to_owned(),
            |progress| group_digits(progress.board.get_conflicts_sum()),
        );
        let restarts = progress.map_or_else(
            || "—".to_owned(),
            |progress| group_digits(progress.restarts),
        );
        let elapsed = progress.map_or_else(
            || "—".to_owned(),
            |progress| format_elapsed(progress.elapsed),
        );

        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(stat("Status", status, Some(status_color)))
                    .child(stat(iteration_label, iteration, None))
                    .child(stat("Conflicts", conflicts, None))
                    .child(stat("Restarts", restarts, None))
                    .child(stat("Time", elapsed, None)),
            )
            .when_some(self.error.clone(), |stats, error| {
                stats.child(div().text_sm().text_color(rgb(ERROR_COLOR)).child(error))
            })
    }

    fn render_controls(&self, cx: &Context<Self>) -> impl IntoElement {
        let solver_buttons = Solver::ALL.map(|solver| {
            let selected = solver == self.solver;
            button(solver.name(), solver_label(solver), true)
                .when(selected, |button| {
                    button
                        .bg(rgb(ACCENT))
                        .hover(|style| style.bg(rgb(ACCENT_HOVER)))
                })
                .on_click(cx.listener(move |this, _, _, cx| this.select_solver(solver, cx)))
        });
        let run_button = if self.is_running() {
            button("stop", "■ Stop", true).on_click(cx.listener(|this, _, _, _| this.stop()))
        } else {
            button("run", "▶ Run", true)
                .bg(rgb(ACCENT))
                .hover(|style| style.bg(rgb(ACCENT_HOVER)))
                .on_click(cx.listener(|this, _, _, cx| this.run(cx)))
        };
        let can_reset = self.can_reset();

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
                    .child(label("Board"))
                    .child(
                        button("smaller", "−", self.size > MIN_BOARD_SIZE).when(
                            self.size > MIN_BOARD_SIZE,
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
                            .child(format!("{n}×{n}", n = self.size)),
                    )
                    .child(
                        button("larger", "+", self.size < MAX_BOARD_SIZE).when(
                            self.size < MAX_BOARD_SIZE,
                            |button| {
                                button.on_click(cx.listener(|this, _, _, cx| this.resize(1, cx)))
                            },
                        ),
                    )
                    .child(div().w(px(16.0)))
                    .child(label("Seed"))
                    .child(
                        div()
                            .w(px(96.0))
                            .flex()
                            .justify_center()
                            .child(self.seed.to_string()),
                    )
                    .child(
                        button("new-seed", "New seed", true)
                            .on_click(cx.listener(|this, _, _, cx| this.new_seed(cx))),
                    ),
            )
            .child(div().flex().gap_2().child(run_button).child(
                button("reset", "Reset", can_reset).when(can_reset, |button| {
                    button.on_click(cx.listener(|this, _, _, cx| this.reset(cx)))
                }),
            ))
    }
}

const fn solver_label(solver: Solver) -> &'static str {
    match solver {
        Solver::Ga => "Genetic algorithm",
        Solver::MinConflicts => "Min-conflicts",
    }
}

/// Formats a count with thin-space thousands separators, such as `5 000`.
fn group_digits(value: u32) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3 * 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('\u{2009}');
        }
        grouped.push(digit);
    }
    grouped
}

fn format_elapsed(elapsed: Duration) -> String {
    if elapsed < Duration::from_secs(1) {
        format!("{} ms", elapsed.as_millis())
    } else {
        format!("{:.2} s", elapsed.as_secs_f64())
    }
}

fn label(text: &'static str) -> impl IntoElement {
    div().text_sm().text_color(rgb(MUTED_TEXT)).child(text)
}

fn stat(
    name: &'static str,
    value: impl Into<SharedString>,
    color: Option<Rgba>,
) -> impl IntoElement {
    div()
        .w(px(112.0))
        .flex()
        .flex_col()
        .items_center()
        .px_2()
        .py_1()
        .rounded_md()
        .bg(rgb(PANEL))
        .child(div().text_xs().text_color(rgb(MUTED_TEXT)).child(name))
        .child(
            div()
                .text_color(color.unwrap_or_else(|| rgb(TEXT)))
                .child(value.into()),
        )
}

/// A button; a disabled one is dimmed, ignores the pointer, and should get no click handler.
fn button(
    id: &'static str,
    text: impl Into<SharedString>,
    enabled: bool,
) -> gpui::Stateful<gpui::Div> {
    let button = div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_md()
        .bg(rgb(BUTTON))
        .child(text.into());
    if enabled {
        button
            .hover(|style| style.bg(rgb(BUTTON_HOVER)))
            .active(|style| style.bg(rgb(BUTTON_ACTIVE)))
            .cursor_pointer()
    } else {
        button.text_color(rgb(DISABLED_TEXT))
    }
}

impl Render for NQueensApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .bg(rgb(BACKGROUND))
            .text_color(rgb(TEXT))
            .child(div().text_xl().child("N-Queens"))
            .child(self.render_controls(cx))
            .child(self.render_board())
            .child(self.render_stats())
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(720.0), px(900.0)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|_| NQueensApp::new()),
        );
        if let Err(error) = window {
            eprintln!("failed to open window: {error}");
            cx.quit();
            return;
        }
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, TestAppContext};

    use super::*;

    fn new_app(cx: &mut TestAppContext, solver: Solver, size: u16) -> Entity<NQueensApp> {
        cx.new(|_| NQueensApp {
            solver,
            size,
            ..NQueensApp::new()
        })
    }

    fn stop_reason(app: &Entity<NQueensApp>, cx: &TestAppContext) -> Option<StopReason> {
        app.read_with(cx, |app, _| {
            app.progress
                .as_ref()
                .and_then(|progress| progress.stop_reason)
        })
    }

    #[gpui::test]
    fn run_shows_a_solved_board(cx: &mut TestAppContext) {
        for solver in Solver::ALL {
            let app = new_app(cx, solver, 12);
            app.update(cx, NQueensApp::run);
            assert!(app.read_with(cx, |app, _| app.is_running()));

            cx.run_until_parked();
            app.read_with(cx, |app, _| {
                assert!(!app.is_running());
                assert!(app.can_reset());
                assert_eq!(app.status().0, "Solved", "{solver}");
                let progress = app.progress.as_ref().unwrap();
                assert_eq!(progress.board.get_positions().len(), 12);
                assert_eq!(progress.board.get_conflicts_sum(), 0);
            });
        }
    }

    #[gpui::test]
    fn stop_cancels_a_run_and_keeps_its_board(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, MAX_BOARD_SIZE);
        app.update(cx, |app, cx| {
            app.run(cx);
            app.stop();
        });
        cx.run_until_parked();

        assert_eq!(stop_reason(&app, cx), Some(StopReason::Cancelled));
        app.read_with(cx, |app, _| {
            assert!(!app.is_running());
            assert_eq!(app.status().0, "Stopped");
        });
    }

    #[gpui::test]
    fn reset_cancels_a_run_and_clears_the_board(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, MAX_BOARD_SIZE);
        app.update(cx, |app, cx| {
            app.run(cx);
            app.reset(cx);
        });
        cx.run_until_parked();

        app.read_with(cx, |app, _| {
            assert!(!app.is_running());
            assert!(app.progress.is_none());
            assert!(!app.can_reset());
            assert_eq!(app.status().0, "Ready");
        });
    }

    #[gpui::test]
    fn changing_a_setting_resets_but_an_unchanged_one_does_not(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::MinConflicts, 8);
        app.update(cx, NQueensApp::run);
        cx.run_until_parked();
        assert_eq!(stop_reason(&app, cx), Some(StopReason::Solved));

        // Selecting the solver that is already selected keeps the result.
        app.update(cx, |app, cx| app.select_solver(Solver::MinConflicts, cx));
        assert_eq!(stop_reason(&app, cx), Some(StopReason::Solved));

        app.update(cx, |app, cx| app.resize(1, cx));
        app.read_with(cx, |app, _| {
            assert_eq!(app.size, 9);
            assert!(app.progress.is_none());
        });

        app.update(cx, |app, cx| {
            app.run(cx);
            app.select_solver(Solver::Ga, cx);
        });
        cx.run_until_parked();
        app.read_with(cx, |app, _| {
            assert!(!app.is_running());
            assert!(app.progress.is_none());
        });
    }

    #[gpui::test]
    fn resize_stays_within_the_supported_range(cx: &mut TestAppContext) {
        let app = new_app(cx, Solver::Ga, MIN_BOARD_SIZE);
        app.update(cx, |app, cx| app.resize(-1, cx));
        assert_eq!(app.read_with(cx, |app, _| app.size), MIN_BOARD_SIZE);

        let app = new_app(cx, Solver::Ga, MAX_BOARD_SIZE);
        app.update(cx, |app, cx| app.resize(1, cx));
        assert_eq!(app.read_with(cx, |app, _| app.size), MAX_BOARD_SIZE);
    }

    #[test]
    fn group_digits_separates_thousands() {
        assert_eq!(group_digits(0), "0");
        assert_eq!(group_digits(999), "999");
        assert_eq!(group_digits(1_000), "1\u{2009}000");
        assert_eq!(group_digits(5_000), "5\u{2009}000");
        assert_eq!(group_digits(1_234_567), "1\u{2009}234\u{2009}567");
    }

    #[test]
    fn format_elapsed_switches_to_seconds_at_one_second() {
        assert_eq!(format_elapsed(Duration::from_millis(27)), "27 ms");
        assert_eq!(format_elapsed(Duration::from_millis(1_234)), "1.23 s");
    }
}
