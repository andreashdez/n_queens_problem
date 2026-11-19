//! Desktop GUI for the N-Queens solvers, built with gpui.
//!
//! Pick a solver, board size, seed, and solver settings, then run, pause, or step.
//! Solvers run on gpui's background executor in frame-sized slices, so the window
//! stays responsive and the board and stats update live.

mod gui;

use gpui::{App, Application, Bounds, WindowBounds, WindowOptions, prelude::*, px, size};

use crate::gui::app::NQueensApp;

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1160.0), px(940.0)), cx);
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
