//! Desktop GUI for the N-Queens solvers, built with gpui.
//!
//! Pick a solver, board size, seed, and solver settings, then run, pause, or step.
//! Solvers run on gpui's background executor in frame-sized slices, so the window
//! stays responsive and the board and stats update live.

mod gui;

use gpui::{
    App, Application, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowBounds,
    WindowOptions, prelude::*, px, size,
};

use crate::gui::app::{self, NQueensApp};

mod actions {
    #![allow(
        clippy::derive_partial_eq_without_eq,
        reason = "gpui's actions! macro derives only PartialEq."
    )]

    gpui::actions!(n_queens, [Quit]);
}

use actions::Quit;

fn main() {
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

        let bounds = Bounds::centered(None, size(px(1160.0), px(920.0)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("N-Queens".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(1100.0), px(880.0))),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| NQueensApp::new_in_window(window, cx)),
        );
        if let Err(error) = window {
            eprintln!("failed to open window: {error}");
            cx.quit();
            return;
        }
        cx.activate(true);
    });
}
