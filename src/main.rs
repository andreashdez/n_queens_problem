//! Desktop GUI for the N-Queens solvers, built with gpui.
//!
//! This is a starting point: it solves a board with the min-conflicts baseline
//! and draws it. The genetic algorithm, live progress, and run settings come next.

use gpui::{
    App, Application, Bounds, Context, Hsla, SharedString, Window, WindowBounds, WindowOptions,
    div, prelude::*, px, rgb, size,
};
use n_queens_problem_gpui::{
    ga::{StopReason, chromosome::Chromosome},
    min_conflicts::{self, MinConflictsConfig},
};

const MIN_BOARD_SIZE: u16 = 4;
const MAX_BOARD_SIZE: u16 = 32;
const DEFAULT_BOARD_SIZE: u16 = 8;
const MAX_PASSES: u32 = 1_000;
const BOARD_PIXELS: f32 = 560.0;

struct NQueensApp {
    size: u16,
    seed: u64,
    board: Chromosome,
    stop_reason: StopReason,
}

impl NQueensApp {
    fn new() -> Self {
        let mut app = Self {
            size: DEFAULT_BOARD_SIZE,
            seed: 42,
            board: Chromosome::new((0..DEFAULT_BOARD_SIZE).collect()),
            stop_reason: StopReason::Cancelled,
        };
        app.solve();
        app
    }

    fn solve(&mut self) {
        let config = MinConflictsConfig::new(self.size, MAX_PASSES, self.seed);
        match min_conflicts::solve(config) {
            Ok(result) => {
                self.stop_reason = result.stop_reason();
                self.board = result.best_chromosome().clone();
            }
            Err(error) => log::error!("invalid solver config: {error}"),
        }
    }

    fn resize(&mut self, delta: i32, cx: &mut Context<Self>) {
        let next = (i32::from(self.size) + delta)
            .clamp(i32::from(MIN_BOARD_SIZE), i32::from(MAX_BOARD_SIZE));
        let next = u16::try_from(next).unwrap_or(DEFAULT_BOARD_SIZE);
        if next != self.size {
            self.size = next;
            self.solve();
            cx.notify();
        }
    }

    fn reseed(&mut self, cx: &mut Context<Self>) {
        self.seed = self.seed.wrapping_add(1);
        self.solve();
        cx.notify();
    }

    fn render_board(&self) -> impl IntoElement {
        let size = usize::from(self.size);
        let cell = BOARD_PIXELS / f32::from(self.size);
        let positions = self.board.get_positions();
        let conflicts = self.board.get_conflicts();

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
}

fn button(id: &'static str, label: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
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
        let status: SharedString = format!(
            "{n}×{n} · seed {seed} · {reason} · {conflicts} conflicts",
            n = self.size,
            seed = self.seed,
            reason = self.stop_reason,
            conflicts = self.board.get_conflicts_sum(),
        )
        .into();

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
                    .child(
                        button("reseed", "Solve again")
                            .on_click(cx.listener(|this, _, _, cx| this.reseed(cx))),
                    ),
            )
            .child(self.render_board())
            .child(div().text_sm().text_color(rgb(0x9a_a0_ab)).child(status))
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(720.0), px(800.0)), cx);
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
