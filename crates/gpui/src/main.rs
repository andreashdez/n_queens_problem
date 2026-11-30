//! Desktop GUI for the N-Queens solvers, built with gpui.
//!
//! Pick a solver, board size, seed, and solver settings, then run, pause, or step.
//! Solvers run on gpui's background executor in frame-sized slices, so the window
//! stays responsive and the board and stats update live. Settings and the window
//! size are saved between launches.

mod gui;

use gpui::{
    App, Application, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowBounds,
    WindowOptions, prelude::*, px, size,
};
use log::LevelFilter;
use simple_logger::SimpleLogger;

use crate::gui::{
    app::{self, NQueensApp},
    store::Store,
};

const DEFAULT_WINDOW: (f32, f32) = (1160.0, 920.0);
/// Small enough for a 1280×800 display once the menu bar and title bar are counted;
/// the board shrinks to fit.
const MIN_WINDOW: (f32, f32) = (1100.0, 700.0);

mod actions {
    #![allow(
        clippy::derive_partial_eq_without_eq,
        reason = "gpui's actions! macro derives only PartialEq."
    )]

    gpui::actions!(n_queens, [Quit]);
}

use actions::Quit;

fn main() {
    // Warnings and errors print to the terminal; `RUST_LOG=info` adds solver progress.
    if let Err(error) = SimpleLogger::new()
        .with_level(LevelFilter::Warn)
        .env()
        .init()
    {
        eprintln!("failed to start logging: {error}");
    }

    Application::new().run(|cx: &mut App| {
        cx.bind_keys(app::key_bindings());
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.set_menus(vec![Menu {
            name: "N-Queens".into(),
            items: vec![MenuItem::action("Quit N-Queens", Quit)],
        }]);
        // A single-window app: closing the window ends it.
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let store = Store::default_location();
        let saved = store.as_ref().map_or_default(Store::load);
        let width = saved
            .window_width
            .unwrap_or(DEFAULT_WINDOW.0)
            .max(MIN_WINDOW.0);
        let height = saved
            .window_height
            .unwrap_or(DEFAULT_WINDOW.1)
            .max(MIN_WINDOW.1);
        let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("N-Queens".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(MIN_WINDOW.0), px(MIN_WINDOW.1))),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| NQueensApp::new_in_window(window, cx, store, &saved)),
        );
        if let Err(error) = window {
            eprintln!("failed to open window: {error}");
            cx.quit();
            return;
        }
        cx.activate(true);
    });
}
