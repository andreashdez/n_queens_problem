//! Desktop GUI for the N-Queens solvers, built with gpui.
//!
//! Solvers run on gpui's background executor in frame-sized slices, so the window
//! stays responsive and the board updates live while a run is in progress.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui::{
    App, Application, Bounds, Context, Hsla, SharedString, Task, Window, WindowBounds,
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
const BOARD_PIXELS: f32 = 560.0;
/// Solver time per slice; about one frame, so progress redraws at roughly display rate.
const SLICE_BUDGET: Duration = Duration::from_millis(16);

/// A run being stepped in the background. Dropping it cancels the task.
struct ActiveRun {
    stop_requested: Arc<AtomicBool>,
    _task: Task<()>,
}

struct NQueensApp {
    solver: Solver,
    size: u16,
    seed: u64,
    /// The latest progress of the current or most recent run.
    progress: Option<Progress>,
    error: Option<SharedString>,
    active: Option<ActiveRun>,
}

impl NQueensApp {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut app = Self {
            solver: Solver::default(),
            size: DEFAULT_BOARD_SIZE,
            seed: 42,
            progress: None,
            error: None,
            active: None,
        };
        app.start_run(cx);
        app
    }

    const fn is_running(&self) -> bool {
        self.active.is_some()
    }

    /// Replaces any current run with a new one for the current settings.
    fn start_run(&mut self, cx: &mut Context<Self>) {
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

    fn stop(&self) {
        if let Some(active) = &self.active {
            active.stop_requested.store(true, Ordering::Relaxed);
        }
    }

    fn resize(&mut self, delta: i32, cx: &mut Context<Self>) {
        let next = (i32::from(self.size) + delta)
            .clamp(i32::from(MIN_BOARD_SIZE), i32::from(MAX_BOARD_SIZE));
        let next = u16::try_from(next).unwrap_or(DEFAULT_BOARD_SIZE);
        if next != self.size {
            self.size = next;
            self.start_run(cx);
        }
    }

    fn select_solver(&mut self, solver: Solver, cx: &mut Context<Self>) {
        if solver != self.solver {
            self.solver = solver;
            self.start_run(cx);
        }
    }

    fn reseed(&mut self, cx: &mut Context<Self>) {
        self.seed = self.seed.wrapping_add(1);
        self.start_run(cx);
    }

    /// The board of the latest progress, if it matches the selected size.
    fn current_board(&self) -> Option<&Progress> {
        self.progress
            .as_ref()
            .filter(|progress| progress.board.get_positions().len() == usize::from(self.size))
    }

    fn render_board(&self) -> impl IntoElement {
        let size = usize::from(self.size);
        let cell = BOARD_PIXELS / f32::from(self.size);
        let (positions, conflicts) = self.current_board().map_or_default(|progress| {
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

    fn status(&self) -> SharedString {
        if let Some(error) = &self.error {
            return error.clone();
        }
        let Some(progress) = self.current_board() else {
            return "Starting…".into();
        };
        let (iteration_label, limit_label) = match progress.solver {
            Solver::Ga => ("epoch", "epoch limit reached"),
            Solver::MinConflicts => ("pass", "pass limit reached"),
        };
        let state = match progress.stop_reason {
            None => "running",
            Some(StopReason::Solved) => "solved",
            Some(StopReason::EpochLimit) => limit_label,
            Some(StopReason::Cancelled) => "stopped",
            Some(StopReason::Unsolvable) => "no solution exists",
        };
        format!(
            "{solver} · {n}×{n} · seed {seed} · {iteration_label} {iteration} · {state} · {conflicts} conflicts · {elapsed:.2} s",
            solver = solver_label(progress.solver),
            n = self.size,
            seed = self.seed,
            iteration = progress.iteration,
            conflicts = progress.board.get_conflicts_sum(),
            elapsed = progress.elapsed.as_secs_f64(),
        )
        .into()
    }
}

const fn solver_label(solver: Solver) -> &'static str {
    match solver {
        Solver::Ga => "Genetic algorithm",
        Solver::MinConflicts => "Min-conflicts",
    }
}

fn button(id: impl Into<SharedString>, label: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .px_3()
        .py_1()
        .rounded_md()
        .bg(rgb(0x3a_3f_4b))
        .hover(|style| style.bg(rgb(0x4b_52_61)))
        .active(|style| style.bg(rgb(0x2c_30_39)))
        .cursor_pointer()
        .child(label)
}

impl Render for NQueensApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let solver_buttons = Solver::ALL.map(|solver| {
            button(solver.name(), solver_label(solver))
                .when(solver == self.solver, |button| {
                    button
                        .bg(rgb(0x2f_6f_d0))
                        .hover(|style| style.bg(rgb(0x3a_7d_e0)))
                })
                .on_click(cx.listener(move |this, _, _, cx| this.select_solver(solver, cx)))
        });
        let run_button = if self.is_running() {
            button("stop", "Stop").on_click(cx.listener(|this, _, _, _| this.stop()))
        } else {
            button("reseed", "Solve again").on_click(cx.listener(|this, _, _, cx| this.reseed(cx)))
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .bg(rgb(0x1e_21_27))
            .text_color(rgb(0xe6_e6_e6))
            .child(div().text_xl().child("N-Queens"))
            .child(div().flex().gap_2().children(solver_buttons))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        button("smaller", "−")
                            .on_click(cx.listener(|this, _, _, cx| this.resize(-1, cx))),
                    )
                    .child(
                        div()
                            .w(px(56.0))
                            .flex()
                            .justify_center()
                            .child(format!("N = {}", self.size)),
                    )
                    .child(
                        button("larger", "+")
                            .on_click(cx.listener(|this, _, _, cx| this.resize(1, cx))),
                    )
                    .child(run_button),
            )
            .child(self.render_board())
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(0x9a_a0_ab))
                    .child(self.status()),
            )
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(720.0), px(840.0)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(NQueensApp::new),
        );
        if let Err(error) = window {
            eprintln!("failed to open window: {error}");
            cx.quit();
            return;
        }
        cx.activate(true);
    });
}
