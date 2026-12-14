use gpui::{
    Action, ClipboardItem, Entity, Modifiers, TestAppContext, VisualTestContext, point, px,
};

use super::{batch_panel::BATCH_POLL, driver::PACE_TICK, field::Field, *};
use crate::gui::{batch::BatchRun, chart};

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
fn reset_ends_a_run_records_it_and_clears_the_board(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::Ga, TEST_SIZE);
    // A run reset before its first report has nothing to record.
    app.update(cx, |app, cx| {
        app.run(cx);
        app.reset(cx);
    });
    cx.run_until_parked();
    assert_eq!(status(&app, cx), "Ready");
    app.read_with(cx, |app, _| {
        assert!(app.progress.is_none());
        assert!(!app.can_reset());
        assert!(app.runs.is_empty());
    });

    // A playing run is recorded as stopped at its last report.
    app.update(cx, |app, cx| {
        app.select_speed(Speed::Slow, cx);
        app.run(cx);
    });
    cx.run_until_parked();
    assert_eq!(status(&app, cx), "Running");
    let reported = iteration(&app, cx);
    app.update(cx, NQueensApp::reset);
    cx.executor().advance_clock(PACE_TICK);
    cx.run_until_parked();
    assert_eq!(status(&app, cx), "Ready");
    app.read_with(cx, |app, _| {
        assert!(app.progress.is_none());
        let entry = app.runs.entries().next().unwrap();
        assert_eq!(entry.progress.stop_reason, Some(StopReason::Cancelled));
        assert_eq!(Some(entry.progress.iteration), reported);
    });

    // So is a paused one.
    app.update(cx, NQueensApp::step);
    cx.run_until_parked();
    assert_eq!(status(&app, cx), "Paused");
    app.update(cx, NQueensApp::reset);
    assert_eq!(status(&app, cx), "Ready");
    assert_eq!(app.read_with(cx, |app, _| app.runs.len()), 2);
}

/// Every way the settings change, as the buttons and shortcuts call them.
fn try_settings_changes(app: &mut NQueensApp, cx: &mut Context<NQueensApp>) {
    app.resize(Direction::Up, cx);
    app.select_solver(Solver::MinConflicts, cx);
    app.new_seed(cx);
    app.apply_preset(Preset::MinConflicts, cx);
    app.step_setting(Setting::Population, Direction::Up, cx);
    app.select_strategy(SelectionStrategy::Roulette, cx);
}

#[gpui::test]
fn a_live_run_holds_the_settings_until_it_ends(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::Ga, TEST_SIZE);
    app.update(cx, |app, cx| {
        app.select_speed(Speed::Slow, cx);
        app.run(cx);
    });
    cx.run_until_parked();
    let before = app.read_with(cx, |app, _| app.config);
    app.update(cx, try_settings_changes);
    assert_eq!(app.read_with(cx, |app, _| app.config), before);
    assert_eq!(status(&app, cx), "Running");

    app.update(cx, NQueensApp::pause);
    cx.executor().advance_clock(PACE_TICK);
    cx.run_until_parked();
    assert_eq!(status(&app, cx), "Paused");
    app.update(cx, try_settings_changes);
    assert_eq!(app.read_with(cx, |app, _| app.config), before);
    assert_eq!(status(&app, cx), "Paused");

    app.update(cx, NQueensApp::stop);
    app.update(cx, |app, cx| app.resize(Direction::Up, cx));
    app.read_with(cx, |app, _| {
        assert_eq!(app.config.size, TEST_SIZE + 1);
        assert_eq!(app.runs.len(), 1, "the stopped run is kept");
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

    app.update(cx, |app, cx| app.resize(Direction::Up, cx));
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

#[gpui::test]
fn a_preset_fills_in_every_setting_but_the_seed(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::Ga, TEST_SIZE);
    app.update(cx, |app, cx| {
        app.config.seed = 9;
        app.apply_preset(Preset::MinConflicts, cx);
    });
    app.read_with(cx, |app, _| {
        assert_eq!(app.config, Preset::MinConflicts.config(9));
        assert_eq!(Preset::matching(&app.config), Some(Preset::MinConflicts));
    });
    app.update(cx, |app, cx| app.resize(Direction::Down, cx));
    assert_eq!(
        app.read_with(cx, |app, _| Preset::matching(&app.config)),
        None
    );
}

#[gpui::test]
fn dropdowns_take_the_arrows_and_close_on_esc_or_a_click_away(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(key_bindings()));
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    // Focus changes reach blur listeners only in the active window.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let before = app.read_with(cx, |app, _| app.config);
    let open = |which, cx: &mut VisualTestContext| {
        cx.update(|window, cx| app.update(cx, |app, cx| app.toggle_dropdown(which, window, cx)));
        cx.run_until_parked();
    };
    let highlight = |cx: &mut VisualTestContext| {
        app.read_with(cx, |app, _| app.dropdown.map(|open| open.highlight))
    };

    // ↑ moves the highlight, stopping at the first preset, instead of growing the board.
    open(Dropdown::Presets, cx);
    cx.simulate_keystrokes("up up up up up up up");
    assert_eq!(highlight(cx), Some(0));
    assert_eq!(app.read_with(cx, |app, _| app.config), before);
    cx.simulate_keystrokes("down enter");
    assert_eq!(highlight(cx), None);
    let picked = app.read_with(cx, |app, _| app.config);
    assert_eq!(picked, Preset::ALL[1].config(before.seed));

    // Esc closes the list without changing anything, and the shortcuts work again.
    open(Dropdown::Presets, cx);
    cx.simulate_keystrokes("down escape");
    assert_eq!(highlight(cx), None);
    assert_eq!(app.read_with(cx, |app, _| app.config), picked);
    cx.simulate_keystrokes("1");
    assert_eq!(app.read_with(cx, |app, _| app.speed), Speed::Slow);

    // The speed list opens on the speed in effect; its digits are not shortcuts.
    open(Dropdown::Speed, cx);
    assert_eq!(highlight(cx), Some(0));
    cx.simulate_keystrokes("4 down down enter");
    assert_eq!(app.read_with(cx, |app, _| app.speed), Speed::Fast);

    // The theme list opens on the theme in effect, and picking one switches to it.
    assert_eq!(
        app.read_with(cx, |app, _| app.theme_choice),
        ThemeChoice::System
    );
    open(Dropdown::Theme, cx);
    assert_eq!(highlight(cx), Some(0));
    cx.simulate_keystrokes("down enter");
    assert_eq!(
        app.read_with(cx, |app, _| app.theme_choice),
        ThemeChoice::Dark
    );

    // The selection strategy list opens on the strategy in effect.
    let strategy = app.read_with(cx, |app, _| app.config.ga.selection_strategy);
    open(Dropdown::Strategy, cx);
    assert_eq!(
        highlight(cx),
        SelectionStrategy::ALL.iter().position(|s| *s == strategy)
    );
    cx.simulate_keystrokes("up enter");
    assert_eq!(
        app.read_with(cx, |app, _| app.config.ga.selection_strategy),
        SelectionStrategy::Roulette
    );

    // The solver list opens on the solver in effect; G and M are not shortcuts in it.
    open(Dropdown::Solver, cx);
    assert_eq!(highlight(cx), Some(0));
    cx.simulate_keystrokes("m down enter");
    assert_eq!(
        app.read_with(cx, |app, _| app.config.solver),
        Solver::MinConflicts
    );

    // With no run to export, the export menu opens on Copy CLI command, and ↑ does not
    // reach the dimmed Export CSV.
    open(Dropdown::Export, cx);
    assert_eq!(highlight(cx), Some(1));
    cx.simulate_keystrokes("up enter");
    assert_eq!(highlight(cx), None);
    let expected = app.read_with(cx, |app, _| crate::gui::export::cli_command(&app.config));
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some(expected)
    );

    // A click elsewhere in the window closes a list too.
    open(Dropdown::Speed, cx);
    cx.simulate_click(point(px(1.0), px(1.0)), Modifiers::none());
    assert_eq!(highlight(cx), None);
    assert_eq!(app.read_with(cx, |app, _| app.speed), Speed::Fast);

    // Once a stepped run can be exported, the export menu opens on Export CSV.
    app.update(cx, |app, cx| app.step(cx));
    cx.run_until_parked();
    assert!(app.read_with(cx, |app, _| app.can_export()));
    open(Dropdown::Export, cx);
    assert_eq!(highlight(cx), Some(0));
}

#[gpui::test]
fn a_focused_tab_strip_takes_the_arrows_and_leaves_the_other_shortcuts(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(key_bindings()));
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.run_until_parked();
    let focus = |handle: fn(&NQueensApp) -> &FocusHandle, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let handle = handle(app.read(cx)).clone();
            handle.focus(window, cx);
        });
        cx.run_until_parked();
    };

    // → moves through the side panel's tabs and stops at the last instead of stepping.
    focus(|app| &app.side_tabs_focus, cx);
    cx.simulate_keystrokes("right right right");
    app.read_with(cx, |app, _| {
        assert_eq!(app.side_tab, SideTab::Batch);
        assert!(app.progress.is_none(), "→ does not step");
    });
    cx.simulate_keystrokes("left");
    assert_eq!(app.read_with(cx, |app, _| app.side_tab), SideTab::History);
    // The other shortcuts still work.
    cx.simulate_keystrokes("1");
    assert_eq!(app.read_with(cx, |app, _| app.speed), Speed::Slow);

    // Compare A/B is skipped until two runs are picked to compare.
    focus(|app| &app.chart_tabs_focus, cx);
    cx.simulate_keystrokes("right");
    assert_eq!(app.read_with(cx, |app, _| app.chart_tab), ChartTab::Run);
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
fn finished_and_stopped_runs_are_recorded_and_can_be_shown_again(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::MinConflicts, 12);
    app.update(cx, NQueensApp::run);
    cx.run_until_parked();
    let (first, first_board) = app.read_with(cx, |app, _| {
        let positions = app.positions().to_vec();
        (app.shown_entry.unwrap(), positions)
    });

    // A run stopped while paused is recorded too.
    app.update(cx, |app, cx| {
        app.config.solver = Solver::Ga;
        app.config.size = TEST_SIZE;
        app.step(cx);
    });
    cx.run_until_parked();
    app.update(cx, NQueensApp::stop);
    let second = app.read_with(cx, |app, _| {
        assert_eq!(app.runs.len(), 2);
        app.shown_entry.unwrap()
    });
    assert_ne!(first, second);

    app.update(cx, |app, cx| app.show_entry(first, cx));
    assert_eq!(status(&app, cx), "Solved");
    app.read_with(cx, |app, _| {
        assert_eq!(app.config.solver, Solver::MinConflicts);
        assert_eq!(app.config.size, 12);
        assert_eq!(app.positions(), first_board);
        assert_eq!(app.history[..], app.runs.get(first).unwrap().samples[..]);
        assert_eq!(app.shown_entry, Some(first));
    });

    // Rerunning gives the same result, since the seed is the same.
    app.update(cx, |app, cx| app.rerun(first, cx));
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        assert_eq!(app.runs.len(), 3);
        assert_eq!(app.positions(), first_board);
    });
}

#[gpui::test]
fn picking_two_runs_shows_their_comparison(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::MinConflicts, 12);
    for seed in [1, 2] {
        app.update(cx, |app, cx| {
            app.config.seed = seed;
            app.run(cx);
        });
        cx.run_until_parked();
    }
    let ids: Vec<u32> = app.read_with(cx, |app, _| {
        app.runs.entries().map(|entry| entry.id).collect()
    });

    app.update(cx, |app, cx| app.pick_run(Slot::A, ids[0], cx));
    assert_eq!(app.read_with(cx, |app, _| app.chart_tab), ChartTab::Run);
    app.update(cx, |app, cx| app.pick_run(Slot::B, ids[1], cx));
    assert_eq!(app.read_with(cx, |app, _| app.chart_tab), ChartTab::Compare);
    app.update(cx, |app, cx| app.pick_run(Slot::B, ids[1], cx));
    assert_eq!(app.read_with(cx, |app, _| app.chart_tab), ChartTab::Run);
}

#[gpui::test]
fn clicking_a_queen_inspects_it_and_escape_clears_it(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::MinConflicts, 8);
    app.update(cx, NQueensApp::run);
    cx.run_until_parked();
    let row = app.read_with(cx, |app, _| usize::from(app.positions()[3]));

    app.update(cx, |app, cx| app.click_square((3, row), cx));
    assert_eq!(app.read_with(cx, |app, _| app.selected_queen), Some(3));
    app.update(cx, NQueensApp::escape);
    assert_eq!(app.read_with(cx, |app, _| app.selected_queen), None);

    app.update(cx, |app, cx| app.click_square((3, row), cx));
    app.update(cx, |app, cx| app.click_square((3, row), cx));
    assert_eq!(
        app.read_with(cx, |app, _| app.selected_queen),
        None,
        "clicking the selected queen again clears it"
    );
    app.update(cx, |app, cx| {
        app.click_square((3, row), cx);
        app.click_square((3, (row + 1) % 8), cx);
    });
    assert_eq!(
        app.read_with(cx, |app, _| app.selected_queen),
        None,
        "clicking an empty square clears it"
    );

    app.update(cx, |app, cx| {
        app.click_square((3, row), cx);
        app.run(cx);
    });
    assert_eq!(
        app.read_with(cx, |app, _| app.selected_queen),
        None,
        "a new run clears it"
    );
}

#[gpui::test]
fn chart_readout_shows_the_hovered_or_latest_sample(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::Ga, TEST_SIZE);
    let readout = app.read_with(cx, |app, _| app.chart_readout(None));
    assert!(readout.starts_with("Run a search to chart its progress."));

    app.update(cx, NQueensApp::run);
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        let last = app.history.last().unwrap().iteration;
        assert!(
            app.chart_readout(None)
                .starts_with(&format!("Epoch\u{a0}{}", group_digits(last)))
        );
        let first = chart::sample_at(&app.history, Span::full(last), 0.0);
        let readout = app.chart_readout(first);
        assert!(
            readout.starts_with("Epoch\u{a0}0 · Best\u{a0}"),
            "{readout}"
        );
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
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.run_until_parked();

    cx.simulate_keystrokes("up up");
    assert_eq!(
        app.read_with(cx, |app, _| app.config.size),
        n_queens_problem::ga::DEFAULT_BOARD_SIZE + 2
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
fn the_seed_field_takes_typed_digits_instead_of_shortcuts(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(key_bindings()));
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.run_until_parked();

    cx.update(|window, cx| app.update(cx, |app, cx| app.start_edit(Field::Seed, window, cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("1 2 x 3 backspace 4 space");
    app.read_with(cx, |app, cx| {
        assert_eq!(app.field_input.read(cx).text(), "124");
        assert_eq!(app.speed, Speed::Max, "digits are not speed shortcuts");
        assert!(app.is_idle(), "space does not start a run");
    });
    // The arrows move the caret instead of stepping a run.
    cx.simulate_keystrokes("left left 5 right");
    app.read_with(cx, |app, cx| {
        assert_eq!(app.field_input.read(cx).text(), "1524");
        assert!(app.progress.is_none(), "→ does not step");
    });
    // A paste keeps only the digits, replacing the selection.
    cx.write_to_clipboard(ClipboardItem::new_string("seed 7 7".to_owned()));
    cx.simulate_keystrokes("cmd-a cmd-v");
    assert_eq!(
        app.read_with(cx, |app, cx| app.field_input.read(cx).text().to_owned()),
        "77"
    );
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        assert_eq!(app.config.seed, 77);
        assert!(app.editing.is_none());
    });
    // Shortcuts work again once the seed is applied.
    cx.simulate_keystrokes("1");
    assert_eq!(app.read_with(cx, |app, _| app.speed), Speed::Slow);

    // A seed too large for 64 bits is flagged and not applied; Esc cancels it.
    cx.update(|window, cx| app.update(cx, |app, cx| app.start_edit(Field::Seed, window, cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 enter");
    assert!(app.read_with(cx, |app, cx| app.field_input.read(cx).is_flagged()));
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(app.editing.is_none());
        assert_eq!(app.config.seed, 77);
    });
}

#[gpui::test]
fn resize_stays_within_the_supported_range(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::Ga, MIN_BOARD_SIZE);
    app.update(cx, |app, cx| app.resize(Direction::Down, cx));
    assert_eq!(app.read_with(cx, |app, _| app.config.size), MIN_BOARD_SIZE);

    let app = new_app(cx, Solver::Ga, MAX_BOARD_SIZE);
    app.update(cx, |app, cx| app.resize(Direction::Up, cx));
    assert_eq!(app.read_with(cx, |app, _| app.config.size), MAX_BOARD_SIZE);
}

#[test]
fn board_size_steps_grow_with_the_board() {
    let walk = |from: u16, direction: Direction| {
        std::iter::successors(Some(from), |size| {
            Some(step_board_size(*size, direction)).filter(|next| next != size)
        })
        .collect::<Vec<_>>()
    };
    let up = walk(MIN_BOARD_SIZE, Direction::Up);
    assert_eq!(up[..3], [4, 5, 6]);
    assert!(up.windows(3).any(|w| w == [99, 100, 110]));
    assert!(up.windows(3).any(|w| w == [990, 1_000, 1_100]));
    assert_eq!(up.last(), Some(&MAX_BOARD_SIZE));
    assert!(up.len() < 250, "{} steps", up.len());

    let mut down = walk(MAX_BOARD_SIZE, Direction::Down);
    down.reverse();
    assert_eq!(down, up, "stepping down retraces stepping up");
    // A size between steps, as an edited settings file may hold, moves to the next step.
    assert_eq!(step_board_size(105, Direction::Up), 110);
    assert_eq!(step_board_size(105, Direction::Down), 100);
}

#[gpui::test]
fn settings_changes_are_saved_and_restored(cx: &mut TestAppContext) {
    let directory =
        std::env::temp_dir().join(format!("n_queens_app_settings_{}", std::process::id()));
    let path = directory.join("settings.json");
    let (app, cx) = cx.add_window_view(|window, cx| {
        let store = Some(Store::new(path.clone()));
        NQueensApp::new_in_window(window, cx, store, &Saved::default())
    });
    app.update(cx, |app, cx| {
        app.apply_preset(Preset::MinConflicts, cx);
        app.select_speed(Speed::Fast, cx);
        app.select_theme(ThemeChoice::Light, cx);
    });
    assert!(!path.exists(), "nothing is written before the save delay");
    // Changes are written together once the save delay has passed.
    cx.executor().advance_clock(SAVE_DELAY);
    cx.run_until_parked();

    let saved = Store::new(path.clone()).load();
    assert_eq!(saved.speed, "fast");
    assert_eq!(saved.theme, "light");
    assert!(saved.window_width.is_some());
    let expected = app.read_with(cx, |app, _| app.config);
    assert_eq!(saved.run.config(MIN_BOARD_SIZE..=MAX_BOARD_SIZE), expected);

    let restored = cx.update(|_, cx| cx.new(|cx| NQueensApp::from_saved(cx, &saved)));
    restored.read_with(cx, |app, _| {
        assert_eq!(app.config, expected);
        assert_eq!(app.speed, Speed::Fast);
        assert_eq!(app.theme_choice, ThemeChoice::Light);
        assert!(app.store.is_none(), "an app without a store saves nothing");
    });

    // Closing the window saves state that changed without saving at once.
    assert!(saved.log_scale);
    app.update(cx, |app, _| app.log_scale = false);
    // The window holds the only other handle, so closing it releases the app.
    drop(app);
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    let closed = Store::new(path).load();
    let _ = std::fs::remove_dir_all(&directory);
    assert!(!closed.log_scale);
}

/// A window whose app keeps its settings and history in `path`, starting from the
/// min-conflicts preset.
fn open_with_store<'a>(
    cx: &'a mut TestAppContext,
    path: &std::path::Path,
) -> (Entity<NQueensApp>, &'a mut VisualTestContext) {
    let path = path.to_owned();
    cx.add_window_view(move |window, cx| {
        let saved = Saved {
            run: SavedConfig::from(&Preset::MinConflicts.config(5)),
            ..Saved::default()
        };
        NQueensApp::new_in_window(window, cx, Some(Store::new(path)), &saved)
    })
}

#[gpui::test]
fn finished_runs_are_saved_and_load_in_the_next_window(cx: &mut TestAppContext) {
    let directory =
        std::env::temp_dir().join(format!("n_queens_app_history_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let path = directory.join("settings.json");

    let (app, window_cx) = open_with_store(cx, &path);
    app.update(window_cx, NQueensApp::run);
    window_cx.run_until_parked();
    let (config, positions) = app.read_with(window_cx, |app, _| {
        assert_eq!(app.runs.len(), 1);
        (app.config, app.positions().to_vec())
    });

    let (reopened, window_cx) = open_with_store(cx, &path);
    reopened.read_with(window_cx, |app, _| {
        let entry = app.runs.entries().next().expect("the saved run loads");
        assert_eq!(entry.config, config);
        assert_eq!(entry.progress.board.get_positions(), positions);
    });

    reopened.update(window_cx, NQueensApp::clear_history);
    let (cleared, window_cx) = open_with_store(cx, &path);
    let runs = cleared.read_with(window_cx, |app, _| app.runs.len());
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(runs, 0, "clearing the history clears the file");
}

/// Lets a batch's driver poll until the batch ends.
fn finish_batch(app: &Entity<NQueensApp>, cx: &mut TestAppContext) {
    for _ in 0..1_000 {
        if !app.read_with(cx, |app, _| app.batch.is_running()) {
            return;
        }
        cx.executor().advance_clock(BATCH_POLL);
        cx.run_until_parked();
    }
    panic!("the batch did not finish");
}

#[gpui::test]
fn a_batch_runs_consecutive_seeds_and_a_run_can_be_loaded(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::MinConflicts, 12);
    app.update(cx, |app, cx| {
        app.config.seed = 100;
        app.batch.count = 5;
        app.start_batch(cx);
    });
    assert!(app.read_with(cx, |app, _| app.batch.is_running()));
    finish_batch(&app, cx);

    app.read_with(cx, |app, _| {
        let seeds: Vec<u64> = app.batch.results.iter().map(|run| run.seed).collect();
        assert_eq!(seeds, [100, 101, 102, 103, 104]);
        assert!(app.batch.results.iter().all(BatchRun::solved));
        assert!(app.is_idle(), "a batch leaves the board alone");
    });

    app.update(cx, |app, cx| {
        app.config.size = 20;
        app.load_batch_run(103, cx);
    });
    app.read_with(cx, |app, _| {
        assert_eq!(app.config.seed, 103);
        assert_eq!(app.config.size, 12, "the batch's settings come back");
    });
}

#[gpui::test]
fn a_cancelled_batch_ends_and_keeps_what_it_finished(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::Ga, TEST_SIZE);
    app.update(cx, |app, cx| {
        app.batch.count = 5;
        app.start_batch(cx);
        app.cancel_batch(cx);
    });
    finish_batch(&app, cx);
    app.read_with(cx, |app, _| {
        assert!(app.batch.results.len() < 5);
        assert!(app.batch.can_clear());
    });
}

#[gpui::test]
fn copy_cli_command_puts_the_current_settings_on_the_clipboard(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::MinConflicts, 30);
    app.update(cx, NQueensApp::copy_cli_command);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    let expected = app.read_with(cx, |app, _| crate::gui::export::cli_command(&app.config));
    assert_eq!(copied, Some(expected));
    assert!(app.read_with(cx, |app, _| app.notice.is_some()));
}

#[gpui::test]
fn export_waits_for_a_run_that_is_not_moving(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::Ga, TEST_SIZE);
    assert!(!app.read_with(cx, |app, _| app.can_export()));
    app.update(cx, NQueensApp::run);
    assert!(!app.read_with(cx, |app, _| app.can_export()));
    cx.run_until_parked();
    assert!(app.read_with(cx, |app, _| app.can_export()));
}

#[gpui::test]
fn typed_sizes_and_settings_apply_or_say_what_they_take(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(key_bindings()));
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.run_until_parked();

    cx.update(|window, cx| app.update(cx, |app, cx| app.start_edit(Field::Size, window, cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("1 2 3 4 enter");
    assert_eq!(app.read_with(cx, |app, _| app.config.size), 1_234);

    // ↑ and ↓ step the typed value as the + and − buttons do, without resizing the
    // board until Enter.
    cx.update(|window, cx| app.update(cx, |app, cx| app.start_edit(Field::Size, window, cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("up up");
    app.read_with(cx, |app, cx| {
        assert_eq!(app.field_input.read(cx).text(), "1400");
        assert_eq!(app.config.size, 1_234);
    });
    cx.simulate_keystrokes("down enter");
    assert_eq!(app.read_with(cx, |app, _| app.config.size), 1_300);

    let population = Field::Setting(Setting::Population);
    cx.update(|window, cx| app.update(cx, |app, cx| app.start_edit(population, window, cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("5 enter");
    app.read_with(cx, |app, cx| {
        assert!(app.field_input.read(cx).is_flagged());
        let notice = app
            .notice
            .as_ref()
            .map(|(text, error)| (text.as_ref(), *error));
        assert_eq!(notice, Some(("Population is 10–10\u{202f}000.", true)));
    });
    cx.simulate_keystrokes("backspace 7 5 0 enter");
    app.read_with(cx, |app, _| {
        assert!(app.editing.is_none());
        assert_eq!(app.config.ga.population, 750);
    });
}

#[gpui::test]
fn tab_steps_through_the_attacked_queens(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(key_bindings()));
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.run_until_parked();
    // → shows a new run's starting board, which has conflicts.
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    let attacked: Vec<usize> = app.read_with(cx, |app, _| {
        let conflicts = app.progress.as_ref().unwrap().board.get_conflicts();
        (0..conflicts.len())
            .filter(|column| conflicts[*column] > 0)
            .collect()
    });
    assert!(attacked.len() >= 2, "{attacked:?}");

    cx.simulate_keystrokes("tab");
    assert_eq!(
        app.read_with(cx, |app, _| app.selected_queen),
        Some(attacked[0])
    );
    cx.simulate_keystrokes("tab");
    assert_eq!(
        app.read_with(cx, |app, _| app.selected_queen),
        Some(attacked[1])
    );
    cx.simulate_keystrokes("shift-tab shift-tab");
    assert_eq!(
        app.read_with(cx, |app, _| app.selected_queen),
        attacked.last().copied(),
        "going back from the first wraps around"
    );

    // A zoomed-in board moves to show the queen Tab selects.
    app.update(cx, |app, _| {
        app.board_zoom = Some(Viewport::full(app.config.size).zoom(point(0.0, 0.0), 0.0));
    });
    cx.simulate_keystrokes("tab");
    app.read_with(cx, |app, _| {
        let column = app.selected_queen.unwrap();
        let row = usize::from(app.positions()[column]);
        let view = app.viewport();
        assert!(!view.is_full());
        for (index, start) in [(column, view.left), (row, view.top)] {
            #[allow(clippy::cast_precision_loss, reason = "Board indices are small.")]
            let index = index as f32;
            assert!(
                start <= index && index + 1.0 <= start + view.span,
                "{view:?}"
            );
        }
    });
}

#[gpui::test]
fn menu_actions_are_available_only_when_they_apply(cx: &mut TestAppContext) {
    use keys::actions::{ExportCsv, LargerBoard, ShowWholeBoard, StepOnce, ToggleRun};

    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.run_until_parked();
    let available = |cx: &mut VisualTestContext, action: &dyn Action| {
        cx.update(|window, cx| window.is_action_available(action, cx))
    };

    assert!(available(cx, &ToggleRun));
    assert!(available(cx, &LargerBoard));
    assert!(!available(cx, &ExportCsv), "nothing to export yet");
    assert!(!available(cx, &ShowWholeBoard), "the whole board shows");

    app.update(cx, |app, cx| {
        app.select_speed(Speed::Slow, cx);
        app.run(cx);
    });
    cx.run_until_parked();
    assert!(available(cx, &ToggleRun), "Space pauses");
    assert!(!available(cx, &LargerBoard), "the run holds the settings");
    assert!(!available(cx, &StepOnce));
    assert!(!available(cx, &ExportCsv), "the run is still changing");

    app.update(cx, NQueensApp::stop);
    cx.executor().advance_clock(PACE_TICK);
    cx.run_until_parked();
    app.update(cx, |app, cx| {
        app.board_zoom = Some(Viewport::full(app.config.size).zoom(point(0.5, 0.5), 0.5));
        cx.notify();
    });
    cx.run_until_parked();
    assert!(available(cx, &LargerBoard));
    assert!(available(cx, &ExportCsv));
    assert!(available(cx, &ShowWholeBoard));
    cx.dispatch_action(ShowWholeBoard);
    assert!(app.read_with(cx, |app, _| app.viewport().is_full()));
}
