//! Desktop and browser GUI for the N-Queens solvers, built with gpui.
//!
//! Pick a solver, board size, seed, and solver settings, then run, pause, or step.
//! Solvers run on gpui's background executor in frame-sized slices, so the window
//! stays responsive and the board and stats update live. Settings and the window
//! size are saved between launches.

#[cfg(not(any(target_os = "macos", windows)))]
mod fonts;
mod gui;
#[cfg(target_family = "wasm")]
mod web;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};

use crate::gui::{
    app::{self, NQueensApp, Quit},
    command_key::CommandKey,
    store::Store,
};

/// Names the desktop entry that `scripts/install-linux.sh` installs, so that Linux
/// desktops show its icon for the window.
const APP_ID: &str = "dev.nqueens.app";
const DEFAULT_WINDOW: (f32, f32) = (1220.0, 920.0);
/// Half of a 1280×800 display, once the menu bar and title bar are counted. The board
/// shrinks to fit, and the sidebar folds into a drawer.
const MIN_WINDOW: (f32, f32) = (640.0, 700.0);

#[cfg(not(target_family = "wasm"))]
fn application() -> gpui::Application {
    // Warnings and errors print to the terminal; `RUST_LOG=info` adds solver progress.
    if let Err(error) = simple_logger::SimpleLogger::new()
        .with_level(log::LevelFilter::Warn)
        .env()
        .init()
    {
        eprintln!("failed to start logging: {error}");
    }
    gpui_platform::application()
}

#[cfg(target_family = "wasm")]
use web::application;

fn main() {
    application().run(|cx: &mut App| {
        #[cfg(not(any(target_os = "macos", windows)))]
        fonts::load(cx);
        #[cfg(target_family = "wasm")]
        cx.set_reduce_motion(web::prefers_reduced_motion());
        #[cfg(target_os = "macos")]
        cx.set_reduce_motion(
            objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion(),
        );
        cx.bind_keys(app::key_bindings(CommandKey::of_system(cx)));
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.set_menus(app::menus());
        // A single-window app: closing the window ends it.
        cx.on_window_closed(|cx, _| {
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
                app_id: Some(APP_ID.into()),
                ..Default::default()
            },
            move |window, cx| {
                cx.new(|cx| {
                    let app = NQueensApp::new_in_window(window, cx, store, &saved);
                    #[cfg(target_family = "wasm")]
                    let app = app.with_link(&web::address().unwrap_or_default());
                    app
                })
            },
        );
        // gpui 0.3 opens windows asynchronously.
        cx.spawn(async move |cx| {
            if let Err(error) = window.await {
                log::error!("failed to open window: {error}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
}
