use gpui::{
    Action, ClipboardItem, Entity, Modifiers, TestAppContext, VisualTestContext, point, px,
};

use super::{batch_panel::BATCH_POLL, driver::PACE_TICK, field::Field, toolbar::Menu, *};
use crate::gui::batch::BatchRun;

/// Large enough that runs take many epochs, small enough to finish quickly in debug builds.
const TEST_SIZE: u16 = 32;

fn new_app(cx: &mut TestAppContext, solver: Solver, size: u16) -> Entity<NQueensApp> {
    cx.new(|cx| {
        let mut app = NQueensApp::new(cx);
        // Run to completion without advancing the test clock unless a test opts into pacing.
        app.speed = Speed::Max;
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
fn first_launch_paces_the_run_at_ten_steps_per_second(cx: &mut TestAppContext) {
    let app = cx.new(NQueensApp::new);
    assert_eq!(
        app.read_with(cx, |app, _| app.speed.steps_per_second()),
        Some(10)
    );
    app.update(cx, NQueensApp::run);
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

#[cfg(debug_assertions)]
#[gpui::test]
fn settings_sections_follow_the_solver_and_keep_their_state(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.simulate_resize(gpui::size(px(1220.0), px(1050.0)));
    cx.run_until_parked();
    let click = |name, cx: &mut VisualTestContext| {
        let bounds = cx.debug_bounds(name).expect(name);
        cx.simulate_click(bounds.center(), Modifiers::none());
        cx.run_until_parked();
    };
    assert!(cx.debug_bounds("Population").is_some());
    assert!(cx.debug_bounds("Mutation rate").is_none());
    assert!(cx.debug_bounds("Local search rate").is_none());
    let original = app.read_with(cx, |app, _| app.config);
    click("Algorithm", cx);
    assert!(cx.debug_bounds("Population").is_none());
    click("Advanced", cx);
    assert!(cx.debug_bounds("Mutation rate").is_some());
    click("Local search", cx);
    click("Local search tries", cx);
    app.read_with(cx, |app, _| {
        assert_eq!(app.config, original);
        assert!(app.editing.is_none(), "local search is off");
    });

    click("solver-repair", cx);
    assert_eq!(
        app.read_with(cx, |app, _| app.config.solver),
        Solver::MinConflicts
    );
    assert!(cx.debug_bounds("Advanced").is_none());
    assert!(cx.debug_bounds("Local search").is_none());
    click("Algorithm", cx);
    assert!(cx.debug_bounds("Max passes").is_some());
    app.update(cx, |app, cx| app.apply_preset(Preset::Hybrid, cx));
    settle(cx);
    assert!(cx.debug_bounds("Mutation rate").is_some());
    // All four sections are now expanded. Bring the last row into view.
    app.update(cx, |app, cx| {
        app.side_scroll
            .set_offset(point(px(0.0), -app.side_scroll.max_offset().y));
        cx.notify();
    });
    settle(cx);
    assert!(
        cx.debug_bounds("Local search tries").unwrap().bottom()
            <= cx.debug_bounds("controls-panel").unwrap().bottom()
    );
    click("Local search tries", cx);
    assert_eq!(
        app.read_with(cx, |app, _| app.editing),
        Some(Field::Setting(Setting::LocalSearchAttempts))
    );
}

#[cfg(debug_assertions)]
#[gpui::test]
fn settings_reset_one_value_and_lock_without_moving_the_charts(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.bind_keys(key_bindings(CommandKey::Command));
        cx.set_reduce_motion(true);
    });
    let (app, cx) = cx.add_window_view(|window, cx| {
        let mut saved = Saved::default();
        saved.panels.sidebar_width = Some(360.0);
        saved.run.seed = u64::MAX;
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    cx.simulate_resize(gpui::size(px(1160.0), px(1100.0)));
    settle(cx);
    let click = |name, cx: &mut VisualTestContext| {
        let target = cx.debug_bounds(name).expect(name).center();
        cx.simulate_click(target, Modifiers::none());
        settle(cx);
    };
    click("solver-repair", cx);
    click("solver-ga", cx);
    let defaults = app.read_with(cx, |app, _| app.config);
    assert_eq!(defaults.solver, Solver::Ga);
    assert_eq!(defaults.seed, u64::MAX);
    click("increase-Population", cx);
    click("decrease-Max epochs", cx);
    let modified = app.read_with(cx, |app, _| app.config);
    assert!(modified.ga.population > defaults.ga.population);
    assert!(modified.ga.max_epochs < defaults.ga.max_epochs);
    click("reset-Population", cx);
    let mut expected = modified;
    expected.ga.population = defaults.ga.population;
    assert_eq!(app.read_with(cx, |app, _| app.config), expected);
    assert!(cx.debug_bounds("reset-Population").is_none());
    click("strategy", cx);
    cx.simulate_keystrokes("up enter");
    settle(cx);
    assert!(cx.debug_bounds("Tournament size").is_none());
    click("reset-Selection", cx);
    assert!(cx.debug_bounds("Tournament size").is_some());
    let charts = cx.debug_bounds("charts-panel").unwrap();
    let row = cx.debug_bounds("settings-Max epochs").unwrap();
    let reset = cx.debug_bounds("reset-Max epochs").unwrap();
    cx.simulate_keystrokes("right");
    settle(cx);
    assert!(app.read_with(cx, |app, _| app.is_paused()));
    assert_eq!(cx.debug_bounds("charts-panel"), Some(charts));
    assert_eq!(cx.debug_bounds("settings-Max epochs"), Some(row));
    assert!(cx.debug_bounds("settings-locked").is_some());
    for name in [
        "reset-Max epochs",
        "Preset picker",
        "Save preset",
        "solver-repair",
        "increase-Population",
        "new-seed",
    ] {
        assert!(cx.debug_bounds(name).is_none(), "{name}");
    }
    cx.simulate_click(reset.center(), Modifiers::none());
    click("Max epochs", cx);
    click("Advanced", cx);
    assert!(cx.debug_bounds("Mutation rate").is_some());
    app.read_with(cx, |app, _| {
        assert_eq!(app.config, expected);
        assert!(app.editing.is_none());
    });
    cx.simulate_keystrokes("r");
    settle(cx);
    assert!(!app.read_with(cx, |app, _| app.runs.is_empty()));
    let close = cx.debug_bounds("hide-controls").unwrap();
    assert_eq!(
        close.right(),
        row.right(),
        "close button must align with the value column"
    );
    assert!(cx.debug_bounds("defaults").unwrap().right() <= close.left());
    click("reset-Max epochs", cx);
    assert_eq!(app.read_with(cx, |app, _| app.config), defaults);
}

#[cfg(debug_assertions)]
#[gpui::test]
fn statistics_share_a_surface_and_leave_only_essential_metrics_in_focus(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.bind_keys(key_bindings(CommandKey::Command));
        cx.set_reduce_motion(true);
    });
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    let check = |columns: usize, focus: bool, cx: &mut VisualTestContext| {
        let panel = cx.debug_bounds("statistics").unwrap();
        let first = cx.debug_bounds("Status").unwrap();
        for (index, label) in [
            "Status",
            "Best conflicts",
            "Epoch",
            "Solver time",
            "Restarts",
            "Epochs/s",
        ]
        .into_iter()
        .enumerate()
        {
            if focus && index >= 3 {
                assert!(cx.debug_bounds(label).is_none());
                continue;
            }
            let cell = cx.debug_bounds(label).expect(label);
            assert_eq!(cell.size, first.size);
            let cells = |count: usize| f32::from(u8::try_from(count).unwrap());
            assert_eq!(
                cell.left(),
                panel.left() + first.size.width * cells(index % columns)
            );
            assert_eq!(
                cell.top(),
                panel.top() + first.size.height * cells(index / columns)
            );
            assert!(cell.right() <= panel.right() && cell.bottom() <= panel.bottom());
        }
    };
    for (width, height, columns) in [(1160.0, 700.0, 1), (1160.0, 1100.0, 3), (1220.0, 920.0, 6)] {
        cx.simulate_resize(gpui::size(px(width), px(height)));
        settle(cx);
        check(columns, false, cx);
    }
    app.update(cx, NQueensApp::step);
    settle(cx);
    check(6, false, cx);
    cx.simulate_keystrokes("f");
    settle(cx);
    check(1, true, cx);
    cx.simulate_resize(gpui::size(px(1160.0), px(1350.0)));
    settle(cx);
    check(3, true, cx);
    cx.simulate_keystrokes("cmd-=");
    settle(cx);
    check(1, true, cx);
    assert!(cx.debug_bounds("minimap").is_some());
}

#[cfg(debug_assertions)]
#[gpui::test]
fn pinned_budget_and_live_run_details_stay_distinct_after_an_early_solution(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (app, cx) = cx.add_window_view(|window, cx| {
        let saved = Saved {
            speed: "max".into(),
            ..Saved::default()
        };
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    cx.simulate_resize(gpui::size(px(1220.0), px(920.0)));
    app.update(cx, NQueensApp::run);
    settle(cx);
    let used = cx.debug_bounds("budget-used").unwrap().size.width;
    let track = cx.debug_bounds("budget-track").unwrap().size.width;
    app.read_with(cx, |app, _| {
        let progress = app.progress.as_ref().unwrap();
        assert_eq!(progress.stop_reason, Some(StopReason::Solved));
        assert!(progress.iteration < progress.iteration_limit);
    });
    assert!(used < track);
    app.update(cx, |app, cx| {
        let sample = app.history[0];
        app.timeline.pin = Some(sample);
        app.inspect_sample(Some(sample), cx);
    });
    settle(cx);
    for label in [
        "Run status",
        "Pinned epoch",
        "Best conflicts",
        "Latest epoch",
        "Latest best",
        "Run time",
    ] {
        assert!(cx.debug_bounds(label).is_some(), "{label}");
    }
    assert_eq!(cx.debug_bounds("budget-used").unwrap().size.width, px(0.0));
    assert!(cx.debug_bounds("Restarts").is_none());
}

#[cfg(debug_assertions)]
#[gpui::test]
fn budget_bar_tracks_iterations_in_both_stats_layouts(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("budget-track").is_none());
    app.update(cx, NQueensApp::step);
    cx.run_until_parked();
    app.update(cx, |app, cx| {
        let progress = Rc::make_mut(app.progress.as_mut().unwrap());
        progress.iteration = progress.iteration_limit / 2;
        cx.notify();
    });
    for (width, height, stacked) in [(1160.0, 700.0, true), (1220.0, 920.0, false)] {
        cx.simulate_resize(gpui::size(px(width), px(height)));
        cx.run_until_parked();
        let status = cx.debug_bounds("Status").unwrap();
        let conflicts = cx.debug_bounds("Best conflicts").unwrap();
        if stacked {
            assert!(status.bottom() <= conflicts.top());
        } else {
            assert!(status.right() <= conflicts.left());
        }
        let track = cx.debug_bounds("budget-track").unwrap();
        let used = cx.debug_bounds("budget-used").unwrap();
        assert!(track.size.width > px(0.0));
        assert!((used.size.width - track.size.width / 2.0).abs() <= px(1.0));
    }
    app.update(cx, NQueensApp::reset);
    cx.run_until_parked();
    assert!(cx.debug_bounds("budget-track").is_none());
}

/// Test windows have no platform frame loop. Before clicking in a toolbar
/// that changed size, deliver the frames used to measure and position it.
#[cfg(debug_assertions)]
fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    for _ in 0..8 {
        if cx.update(Window::simulate_next_frame) == 0 {
            return;
        }
        cx.run_until_parked();
    }
    panic!("layout did not settle");
}

#[cfg(debug_assertions)]
#[gpui::test]
fn focus_mode_preserves_board_inspection_and_playback(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.bind_keys(key_bindings(CommandKey::Command));
        cx.set_reduce_motion(true);
    });
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.simulate_resize(gpui::size(px(1220.0), px(920.0)));
    cx.run_until_parked();
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    cx.simulate_keystrokes("a cmd-=");
    settle(cx);
    let (board, selected, zoom) = app.read_with(cx, |app, _| {
        (
            app.board_bounds.get().unwrap(),
            app.selected_queen.unwrap(),
            app.viewport(),
        )
    });
    cx.simulate_keystrokes("f");
    settle(cx);
    assert!(cx.debug_bounds("sidebar-resize").is_none());
    assert!(cx.debug_bounds("Solver time").is_none());
    assert!(cx.debug_bounds("Best conflicts").is_some());
    app.read_with(cx, |app, _| {
        assert!(app.board_bounds.get().unwrap().size.width > board.size.width);
        assert_eq!(app.viewport(), zoom);
        assert_eq!(app.selected_queen, Some(selected));
    });
    cx.simulate_keystrokes("right");
    let exit = cx.debug_bounds("focus-mode").unwrap();
    cx.simulate_click(exit.center(), Modifiers::none());
    settle(cx);
    assert!(cx.debug_bounds("sidebar-resize").is_some());
    assert!(cx.debug_bounds("Solver time").is_some());
    app.read_with(cx, |app, _| {
        assert_eq!(app.displayed_iteration(), Some(1));
        assert!(app.is_paused());
        assert_eq!(app.board_bounds.get(), Some(board));
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn controls_fit_the_active_tab_and_scroll_before_squeezing_the_charts(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.simulate_resize(gpui::size(px(1220.0), px(1100.0)));
    settle(cx);
    let controls = cx.debug_bounds("controls-panel").unwrap();
    let charts = cx.debug_bounds("charts-panel").unwrap();
    let general = cx.debug_bounds("General").unwrap();
    cx.simulate_click(general.center(), Modifiers::none());
    settle(cx);
    assert!(cx.debug_bounds("controls-panel").unwrap().bottom() < controls.bottom());
    assert!(cx.debug_bounds("charts-panel").unwrap().top() < charts.top());
    assert_eq!(
        cx.debug_bounds("charts-panel").unwrap().bottom(),
        charts.bottom()
    );

    app.update(cx, |app, cx| app.show_side_tab(SideTab::History, cx));
    settle(cx);
    let history = cx.debug_bounds("controls-panel").unwrap();
    assert!(history.size.height < controls.size.height);
    app.update(cx, |app, cx| app.show_side_tab(SideTab::Batch, cx));
    settle(cx);
    let batch = cx.debug_bounds("controls-panel").unwrap();
    assert!(batch.bottom() < cx.debug_bounds("charts-panel").unwrap().top());
    assert_eq!(
        app.read_with(cx, |app, _| app.batch.scroll.max_offset().y),
        px(0.0)
    );

    app.update(cx, |app, cx| {
        app.expanded_sections
            .extend(Section::for_solver(Solver::Ga));
        app.show_side_tab(SideTab::Settings, cx);
    });
    cx.simulate_resize(gpui::size(px(1160.0), px(700.0)));
    settle(cx);
    let charts = cx.debug_bounds("charts-panel").unwrap();
    assert!(charts.size.height >= px(360.0));
    assert!(charts.top() > cx.debug_bounds("controls-panel").unwrap().bottom());
    assert_eq!(charts.bottom(), px(700.0 - PADDING));
    assert!(app.read_with(cx, |app, _| app.side_scroll.max_offset().y > px(0.0)));
}

#[cfg(debug_assertions)]
#[gpui::test]
fn panels_toggle_independently_and_focus_temporarily_hides_the_layout(cx: &mut TestAppContext) {
    use super::keys::actions::{ToggleCharts, ToggleControls};

    cx.update(|cx| cx.bind_keys(key_bindings(CommandKey::Command)));
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.simulate_resize(gpui::size(px(1220.0), px(920.0)));
    settle(cx);
    let click = |name, cx: &mut VisualTestContext| {
        let position = cx.debug_bounds(name).expect(name).center();
        cx.simulate_click(position, Modifiers::none());
        settle(cx);
    };
    let initial = app.read_with(cx, |app, _| app.board_bounds.get().unwrap());
    let controls = cx.debug_bounds("controls-panel").unwrap();
    let charts = cx.debug_bounds("charts-panel").unwrap();
    click("hide-controls", cx);
    assert!(cx.debug_bounds("controls-panel").is_none());
    let full = cx.debug_bounds("charts-panel").unwrap();
    assert_eq!(full.top(), controls.top());
    assert_eq!(full.bottom(), charts.bottom());
    cx.simulate_keystrokes("f");
    settle(cx);
    assert!(cx.debug_bounds("sidebar-resize").is_none());
    assert!(cx.debug_bounds("panels").is_none());
    assert!(app.read_with(cx, |app, _| app.saved().panels.controls_hidden));
    cx.simulate_keystrokes("f");
    settle(cx);
    assert!(cx.debug_bounds("controls-panel").is_none());
    assert_eq!(cx.debug_bounds("charts-panel"), Some(full));

    click("hide-charts", cx);
    assert!(cx.debug_bounds("sidebar-resize").is_none());
    assert!(cx.debug_bounds("Solver time").is_some());
    assert!(
        app.read_with(cx, |app, _| app.board_bounds.get().unwrap().size.width
            > initial.size.width)
    );
    click("panels", cx);
    click("dropdown-row-0", cx);
    assert_eq!(cx.debug_bounds("controls-panel"), Some(controls));
    assert!(cx.debug_bounds("charts-panel").is_none());
    click("panels", cx);
    click("dropdown-row-1", cx);
    assert_eq!(cx.debug_bounds("charts-panel"), Some(charts));
    cx.dispatch_action(ToggleCharts);
    settle(cx);
    assert!(cx.debug_bounds("charts-panel").is_none());
    cx.dispatch_action(ToggleControls);
    settle(cx);
    assert!(cx.debug_bounds("sidebar-resize").is_none());
    cx.dispatch_action(ToggleCharts);
    settle(cx);
    assert_eq!(cx.debug_bounds("charts-panel"), Some(full));
}

#[cfg(debug_assertions)]
#[gpui::test]
fn sidebar_tabs_keep_their_size_with_full_history_and_a_running_batch(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (app, view) = cx.add_window_view(|window, cx| {
        let saved = Saved {
            run: SavedConfig::from(&RunConfig::new(Solver::MinConflicts, 12, 42)),
            speed: Speed::Max.name().to_owned(),
            ..Saved::default()
        };
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    view.simulate_resize(gpui::size(px(1220.0), px(920.0)));
    for _ in 0..crate::gui::history::CAPACITY {
        app.update(view, NQueensApp::run);
        view.run_until_parked();
    }
    let header = |width, tab, action, view: &mut VisualTestContext| {
        app.update(view, |app, cx| {
            app.panels.sidebar_width = Some(width);
            app.show_side_tab(tab, cx);
        });
        settle(view);
        let panel = view.debug_bounds("controls-panel").unwrap();
        let tabs = view.debug_bounds("side-tabs").unwrap();
        let action = view.debug_bounds(action).unwrap();
        let close = view.debug_bounds("hide-controls").unwrap();
        assert_eq!(panel.size.width, px(width));
        assert!(tabs.right() <= action.left() && action.right() <= close.left());
        assert_eq!(
            close.right(),
            panel.right() - px(PADDING),
            "At {width}px: tabs {tabs:?}, action {action:?}, close {close:?}"
        );
        (tabs.size, action.size.width)
    };
    let (full, _) = header(480.0, SideTab::Settings, "defaults", view);
    assert!(view.debug_bounds("batch-running").is_none());
    app.update(view, NQueensApp::start_batch);
    let check = |tab, action, view: &mut VisualTestContext| {
        let (wide, labeled) = header(440.0, tab, action, view);
        let (narrow, icon) = header(360.0, tab, action, view);
        assert_eq!(wide, full);
        assert_eq!(narrow, full);
        assert!(icon < labeled);
        let dot = view.debug_bounds("batch-running").unwrap();
        assert!(
            view.debug_bounds("side-tabs")
                .unwrap()
                .contains(&dot.center())
        );
    };
    check(SideTab::Settings, "defaults", view);
    check(SideTab::History, "clear-history", view);
    check(SideTab::Batch, "clear-batch", view);
    app.update(view, NQueensApp::step);
    check(SideTab::Settings, "settings-locked", view);
    finish_batch(&app, view);
    settle(view);
    assert!(view.debug_bounds("batch-running").is_none());
    assert_eq!(view.debug_bounds("side-tabs").unwrap().size, full);
    header(360.0, SideTab::Batch, "clear-batch", view);
    let clear = view.debug_bounds("clear-batch").unwrap().center();
    view.simulate_click(clear, Modifiers::none());
    view.simulate_prompt_answer("Cancel");
    settle(view);
    assert!(app.read_with(view, |app, _| app.batch.can_clear()));
    view.simulate_click(clear, Modifiers::none());
    view.simulate_prompt_answer("Clear batch");
    settle(view);
    assert!(!app.read_with(view, |app, _| app.batch.can_clear()));
    assert!(view.debug_bounds("batch-distribution").is_none());
}

#[cfg(debug_assertions)]
#[gpui::test]
fn shared_width_fits_the_window_restores_and_resets(cx: &mut TestAppContext) {
    let (app, view) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    let large = gpui::size(px(1400.0), px(1000.0));
    view.simulate_resize(large);
    view.run_until_parked();
    let handle = "sidebar-resize";
    let initial = view.debug_bounds(handle).unwrap().center();
    let wide = initial.x - px(144.0);
    let end = point(wide, initial.y + px(120.0));
    view.simulate_mouse_down(initial, MouseButton::Left, Modifiers::none());
    view.simulate_mouse_move(end, MouseButton::Left, Modifiers::none());
    view.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    settle(view);
    assert_eq!(view.debug_bounds(handle).unwrap().center().x, wide);
    view.dispatch_action(super::keys::actions::ToggleCharts);
    settle(view);
    assert_eq!(view.debug_bounds(handle).unwrap().center().x, wide);
    let saved = app.read_with(view, |app, _| app.saved());
    let (_, restored) =
        cx.add_window_view(move |window, cx| NQueensApp::new_in_window(window, cx, None, &saved));
    restored.simulate_resize(gpui::size(px(1160.0), px(700.0)));
    settle(restored);
    assert!(restored.debug_bounds("charts-panel").is_none());
    assert!(restored.debug_bounds("controls-panel").unwrap().size.width < px(544.0));
    restored.simulate_resize(large);
    settle(restored);
    let position = restored.debug_bounds(handle).unwrap().center();
    assert_eq!(position.x, wide);
    restored.simulate_event(gpui::MouseDownEvent {
        position,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    restored.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
    settle(restored);
    assert_eq!(restored.debug_bounds(handle).unwrap().center(), initial);
    assert!(restored.debug_bounds("charts-panel").is_none());
}

#[cfg(debug_assertions)]
#[gpui::test]
fn a_half_screen_window_opens_panels_in_a_drawer_and_keeps_the_saved_layout(
    cx: &mut TestAppContext,
) {
    use super::keys::actions::{ToggleCharts, ToggleControls};

    let (app, cx) = narrow_window(cx, 700.0);
    let half = gpui::size(px(640.0), px(700.0));
    let saved = app.read_with(cx, |app, _| app.saved().panels);
    cx.simulate_resize(half);
    settle(cx);
    for name in ["controls-panel", "charts-panel", "sidebar-resize", "drawer"] {
        assert!(cx.debug_bounds(name).is_none(), "{name}");
    }
    let board = app.read_with(cx, |app, _| app.board_bounds.get().unwrap());
    assert!(board.size.width > px(400.0));
    let bar = bounds("toolbar", cx);
    let mut right = bar.left();
    for name in [
        "primary",
        "step",
        "stop",
        "reset",
        "speed",
        "panels",
        "more",
        "focus-mode",
    ] {
        let button = bounds(name, cx);
        assert!(
            button.left() >= right && button.right() <= bar.right(),
            "{name}"
        );
        right = button.right();
    }

    // One panel opens at a time, inside the window, without moving the board.
    click("panels", cx);
    click("dropdown-row-0", cx);
    let drawer = bounds("controls-panel", cx);
    assert!(drawer.left() >= px(PADDING) && drawer.right() <= half.width - px(PADDING));
    assert!(drawer.bottom() <= half.height - px(PADDING));
    assert_eq!(
        app.read_with(cx, |app, _| app.board_bounds.get()),
        Some(board)
    );
    cx.dispatch_action(ToggleCharts);
    settle(cx);
    assert!(cx.debug_bounds("controls-panel").is_none());
    let charts = bounds("charts-panel", cx);
    assert!(charts.top() >= bar.bottom() && charts.bottom() <= half.height - px(PADDING));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(cx.debug_bounds("charts-panel").is_none());

    // Picking the second run switches the drawer to their comparison.
    run_two_seeds(&app, cx);
    app.update(cx, |app, cx| app.show_side_tab(SideTab::History, cx));
    cx.dispatch_action(ToggleControls);
    settle(cx);
    click("pick-A-1", cx);
    click("pick-B-2", cx);
    assert!(cx.debug_bounds("controls-panel").is_none());
    assert!(cx.debug_bounds("comparison-A").is_some());
    click("hide-charts", cx);
    assert!(cx.debug_bounds("drawer").is_none());

    assert_eq!(app.read_with(cx, |app, _| app.saved().panels), saved);
    cx.simulate_resize(gpui::size(px(1160.0), px(700.0)));
    settle(cx);
    assert!(cx.debug_bounds("controls-panel").is_some());
    assert!(cx.debug_bounds("charts-panel").is_some());
}

#[cfg(debug_assertions)]
#[gpui::test]
fn toolbar_fits_the_board_and_keeps_playback_in_place(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.bind_keys(key_bindings(CommandKey::Command));
        cx.set_reduce_motion(true);
    });
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    let slots = |cx: &mut VisualTestContext| {
        let bar = cx.debug_bounds("toolbar").unwrap();
        let mut right = bar.left();
        let mut slot = |name| {
            let bounds = cx.debug_bounds(name).expect(name);
            assert!(
                bounds.left() >= right && bounds.right() <= bar.right(),
                "{name}: {bounds:?} in {bar:?}"
            );
            assert_eq!(bounds.center().y, bar.center().y, "{name}");
            right = bounds.right();
            bounds
        };
        let playback = ["primary", "step", "stop", "reset", "speed"].map(&mut slot);
        if bar.size.width < px(540.0) {
            slot("more");
        } else {
            slot("export");
            slot("panels");
            slot("appearance");
            slot("help");
        }
        slot("focus-mode");
        playback
    };
    // Just wide enough for labels, where they are the tightest.
    cx.simulate_resize(gpui::size(px(1356.0), px(1400.0)));
    settle(cx);
    let wide = slots(cx);
    assert_eq!(cx.debug_bounds("toolbar").unwrap().size.width, px(900.0));
    cx.simulate_resize(gpui::size(px(1220.0), px(920.0)));
    settle(cx);
    let compact = slots(cx);
    assert!(compact[1].size.width < wide[1].size.width);
    let click = |name, cx: &mut VisualTestContext| {
        let position = cx.debug_bounds(name).expect(name).center();
        cx.simulate_click(position, Modifiers::none());
        settle(cx);
    };
    click("step", cx);
    assert!(app.read_with(cx, |app, _| app.is_paused()));
    assert_eq!(slots(cx), compact);
    click("primary", cx);
    assert!(app.read_with(cx, |app, _| app.is_playing()));
    assert_eq!(slots(cx), compact);
    click("primary", cx);
    cx.executor().advance_clock(PACE_TICK);
    settle(cx);
    assert!(app.read_with(cx, |app, _| app.is_paused()));
    assert_eq!(slots(cx), compact);
    click("speed", cx);
    cx.simulate_keystrokes("down enter");
    settle(cx);
    assert_eq!(app.read_with(cx, |app, _| app.speed), Speed::Medium);
    assert_eq!(slots(cx), compact);

    click("appearance", cx);
    cx.simulate_resize(gpui::size(px(1160.0), px(540.0)));
    settle(cx);
    slots(cx);
    cx.simulate_keystrokes("right enter");
    settle(cx);
    assert_eq!(
        app.read_with(cx, |app, _| app.theme_choice),
        ThemeChoice::Dark
    );
    click("more", cx);
    click("dropdown-row-3", cx);
    assert!(cx.debug_bounds("controls-panel").is_none());
    click("more", cx);
    cx.simulate_resize(gpui::size(px(1296.0), px(1400.0)));
    settle(cx);
    click("dropdown-row-11", cx);
    assert_eq!(
        app.read_with(cx, |app, _| app.board_theme),
        BoardTheme::Slate
    );
    assert!(cx.debug_bounds("appearance").is_some());
}

/// The run that docs/how-it-works.md walks through.
#[cfg(debug_assertions)]
#[gpui::test]
fn each_step_says_which_queens_it_moved(cx: &mut TestAppContext) {
    use super::explain::Room;

    let (app, cx) = narrow_window(cx, 1000.0);
    app.update(cx, |app, _| {
        app.config = RunConfig::new(Solver::MinConflicts, 8, 138);
    });
    let shown = |cx: &mut VisualTestContext| {
        app.read_with(cx, |app, _| {
            (app.step_explanation(Room::Wide), app.moved_squares())
        })
    };
    let step = |cx: &mut VisualTestContext| {
        app.update(cx, NQueensApp::step);
        settle(cx);
    };
    assert_eq!(shown(cx), (None, Vec::new()));
    assert!(cx.debug_bounds("step-explanation").is_none());

    step(cx);
    let start = Some("Starting board · 3 conflicts".to_owned());
    assert_eq!(shown(cx), (start.clone(), Vec::new()));
    let line = bounds("inspection-status", cx);
    let text = bounds("step-explanation", cx);
    assert!(text.left() >= line.left() && text.right() <= line.right());

    // Columns 2 and 7 trade rows 2 and 6, counting from one.
    step(cx);
    let first = (
        Some("Pass 1: swapped columns 2 and 7 · 3 → 1 conflict".to_owned()),
        vec![(1, 1), (1, 5), (6, 5), (6, 1)],
    );
    assert_eq!(shown(cx), first);

    step(cx);
    let second = (
        Some("Pass 2: swapped columns 2 and 8 · 1 → 0 conflicts".to_owned()),
        vec![(1, 5), (1, 7), (7, 7), (7, 5)],
    );
    assert_eq!(shown(cx), second);
    assert_eq!(status(&app, cx), "Solved");

    // The timeline explains earlier passes too, from the boards it kept.
    for (iteration, expected) in [(1, first.clone()), (0, (start, Vec::new()))] {
        app.update(cx, |app, cx| {
            let sample = app.history[iteration];
            app.inspect_sample(Some(sample), cx);
        });
        settle(cx);
        assert_eq!(shown(cx), expected);
    }
    app.update(cx, |app, cx| app.inspect_sample(None, cx));
    settle(cx);
    assert_eq!(shown(cx), second);

    // A queen's own details take the line while it is selected.
    app.update(cx, |app, cx| app.inspect_column(1, cx));
    settle(cx);
    assert!(cx.debug_bounds("step-explanation").is_none());

    // Once a paused run plays again, its last pass has nothing to say. Look before the
    // driver takes a step, as how far it gets depends on the machine.
    app.update(cx, NQueensApp::reset);
    step(cx);
    step(cx);
    assert_eq!(shown(cx), first);
    app.update(cx, |app, cx| {
        app.run(cx);
        assert!(app.is_playing());
        assert_eq!(app.step_explanation(Room::Wide), None);
        assert_eq!(app.moved_squares(), []);
    });
}

/// The default run, which docs/how-it-works.md lists epoch by epoch.
#[cfg(debug_assertions)]
#[gpui::test]
fn each_step_says_how_the_population_changed(cx: &mut TestAppContext) {
    use super::explain::Room;

    let (app, cx) = narrow_window(cx, 1000.0);
    app.update(cx, |app, _| {
        app.config = RunConfig::new(Solver::Ga, 18, 42);
    });
    let shown = |cx: &mut VisualTestContext| {
        app.read_with(cx, |app, _| {
            assert_eq!(app.moved_squares(), [], "no queen moves, boards are bred");
            app.step_explanation(Room::Wide)
        })
    };
    let expected = [
        "Random starting boards · best 5 conflicts, average 11.7 · 100% distinct",
        "Epoch 1: new best, 5 → 4 conflicts · average 11.0 · 100% distinct boards",
    ];
    for text in expected {
        app.update(cx, NQueensApp::step);
        settle(cx);
        assert_eq!(shown(cx).as_deref(), Some(text));
        let line = bounds("inspection-status", cx);
        let text = bounds("step-explanation", cx);
        assert!(text.left() >= line.left() && text.right() <= line.right());
    }
    app.update(cx, NQueensApp::step);
    settle(cx);
    let flat = shown(cx).unwrap();
    assert!(flat.starts_with("Epoch 2: no new best · "), "{flat}");

    app.update(cx, |app, cx| {
        let sample = app.history[1];
        app.inspect_sample(Some(sample), cx);
    });
    settle(cx);
    assert_eq!(shown(cx).as_deref(), Some(expected[1]));

    app.update(cx, |app, cx| {
        app.inspect_sample(None, cx);
        app.run(cx);
        assert!(app.is_playing());
        assert_eq!(app.step_explanation(Room::Wide), None);
    });
}

/// Only a browser is this narrow. Every button stays, inside the bar and on screen.
#[cfg(debug_assertions)]
#[gpui::test]
fn the_toolbar_fits_a_phone(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 844.0);
    for width in [360.0, 375.0, 390.0, 412.0, 430.0] {
        cx.simulate_resize(gpui::size(px(width), px(844.0)));
        settle(cx);
        let bar = bounds("toolbar", cx);
        let mut right = bar.left().max(px(0.0));
        let end = bar.right().min(px(width));
        for name in [
            "primary",
            "step",
            "stop",
            "reset",
            "speed",
            "panels",
            "more",
            "focus-mode",
        ] {
            let button = bounds(name, cx);
            assert!(
                button.left() >= right && button.right() <= end,
                "{name} at {width}: {button:?} in {bar:?}"
            );
            right = button.right();
        }
    }
    cx.simulate_resize(gpui::size(px(360.0), px(844.0)));
    settle(cx);
    click("primary", cx);
    assert!(app.read_with(cx, |app, _| app.progress.is_some()));
}

#[cfg(debug_assertions)]
#[gpui::test]
fn help_opens_the_guides_from_the_toolbar_the_menu_and_f1(cx: &mut TestAppContext) {
    use crate::gui::help::{HOW_IT_WORKS, USER_GUIDE};
    use keys::actions::{OpenHowItWorks, OpenUserGuide};

    cx.update(|cx| {
        cx.bind_keys(key_bindings(CommandKey::Command));
        cx.set_reduce_motion(true);
    });
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    let click = |name, cx: &mut VisualTestContext| {
        let position = cx.debug_bounds(name).expect(name).center();
        cx.simulate_click(position, Modifiers::none());
        settle(cx);
    };
    // Opening the other page first shows that each way opens the user guide itself.
    let other = |cx: &mut VisualTestContext| {
        cx.dispatch_action(OpenHowItWorks);
        assert_eq!(cx.opened_url().as_deref(), Some(HOW_IT_WORKS));
    };
    let opened = |cx: &VisualTestContext| cx.opened_url().as_deref() == Some(USER_GUIDE);

    cx.simulate_resize(gpui::size(px(1220.0), px(920.0)));
    settle(cx);
    click("help", cx);
    assert!(opened(cx), "the button");
    other(cx);
    cx.dispatch_action(OpenUserGuide);
    assert!(opened(cx), "the menu");
    other(cx);
    cx.simulate_keystrokes("f1");
    assert!(opened(cx), "F1");

    // A run in Focus mode hides the button but not the shortcut.
    app.update(cx, |app, cx| {
        app.select_speed(Speed::Slow, cx);
        app.run(cx);
    });
    cx.simulate_keystrokes("f");
    settle(cx);
    assert!(cx.debug_bounds("help").is_none());
    other(cx);
    cx.simulate_keystrokes("f1");
    assert!(opened(cx), "F1 in Focus mode");
    cx.simulate_keystrokes("f");

    // A narrow toolbar moves it into More.
    cx.simulate_resize(gpui::size(px(1160.0), px(540.0)));
    settle(cx);
    assert!(cx.debug_bounds("help").is_none());
    other(cx);
    click("more", cx);
    click("dropdown-row-5", cx);
    assert!(opened(cx), "the row in More");
}

#[gpui::test]
fn dropdowns_take_the_arrows_and_close_on_esc_or_a_click_away(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(key_bindings(CommandKey::Command)));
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
    open(Dropdown::Tools(Menu::Appearance), cx);
    assert_eq!(highlight(cx), Some(0));
    cx.simulate_keystrokes("right enter");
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

    // Solver shortcuts are inactive inside a menu, then work alongside the segments.
    open(Dropdown::Strategy, cx);
    cx.simulate_keystrokes("m escape");
    assert_eq!(app.read_with(cx, |app, _| app.config.solver), Solver::Ga);
    cx.simulate_keystrokes("m");
    assert_eq!(
        app.read_with(cx, |app, _| app.config.solver),
        Solver::MinConflicts
    );

    // With no run to export, the export menu opens on Copy link, and ↑ does not reach
    // the dimmed Export CSV.
    open(Dropdown::Tools(Menu::Export), cx);
    assert_eq!(highlight(cx), Some(1));
    cx.simulate_keystrokes("up enter");
    assert_eq!(highlight(cx), None);
    let copied = |cx: &VisualTestContext| cx.read_from_clipboard().and_then(|item| item.text());
    let expected = app.read_with(cx, |app, _| crate::gui::link::to_run(&app.config));
    assert_eq!(copied(cx), Some(expected));
    open(Dropdown::Tools(Menu::Export), cx);
    cx.simulate_keystrokes("down enter");
    let expected = app.read_with(cx, |app, _| crate::gui::export::cli_command(&app.config));
    assert_eq!(copied(cx), Some(expected));

    // A click elsewhere in the window closes a list too.
    open(Dropdown::Speed, cx);
    cx.simulate_click(point(px(1.0), px(1.0)), Modifiers::none());
    assert_eq!(highlight(cx), None);
    assert_eq!(app.read_with(cx, |app, _| app.speed), Speed::Fast);

    // Once a stepped run can be exported, the export menu opens on Export CSV.
    app.update(cx, NQueensApp::step);
    cx.run_until_parked();
    assert!(app.read_with(cx, |app, _| app.can_export()));
    open(Dropdown::Tools(Menu::Export), cx);
    assert_eq!(highlight(cx), Some(0));
}

#[gpui::test]
fn a_focused_tab_strip_takes_the_arrows_and_leaves_the_other_shortcuts(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(key_bindings(CommandKey::Command)));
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

#[cfg(debug_assertions)]
#[gpui::test]
fn chart_readings_and_controls_fit_at_minimum_size(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 700.0);
    cx.update(|window, _| window.activate_window());
    settle(cx);
    assert!(cx.debug_bounds("charts-empty").is_some());
    assert!(cx.debug_bounds("chart-footer").is_none());
    app.update(cx, NQueensApp::run);
    settle(cx);
    let last = app.read_with(cx, |app, _| app.history.last().unwrap().iteration);
    let panel = bounds("charts-panel", cx);
    let plot = bounds("chart-conflicts", cx);
    let lower = bounds("chart-diversity", cx);
    let footer = bounds("chart-footer", cx);
    let average = bounds("readout-Average", cx);
    let diversity = bounds("readout-Diversity", cx);
    assert_eq!(
        app.read_with(cx, |app, _| app.displayed_iteration()),
        Some(last)
    );
    assert_eq!((plot.left(), plot.right()), (lower.left(), lower.right()));
    assert!(plot.bottom() < lower.top() && lower.bottom() < footer.top());
    assert!(footer.bottom() <= panel.bottom() - px(PADDING));
    assert!(bounds("hide-charts", cx).right() <= panel.right() - px(PADDING));
    assert!(diversity.right() <= panel.right() - px(PADDING));
    assert!(bounds("chart-restarts", cx).right() <= panel.right() - px(PADDING));
    let first = point(lower.left() + px(1.0), lower.center().y);
    cx.simulate_mouse_move(first, None, Modifiers::none());
    settle(cx);
    assert_eq!(
        app.read_with(cx, |app, _| app.displayed_iteration()),
        Some(0)
    );
    assert_eq!(bounds("readout-Average", cx), average);
    assert_eq!(bounds("readout-Diversity", cx), diversity);
    let label = bounds("chart-cursor-label", cx);
    let axis = bounds("chart-axis", cx);
    assert!(label.left() >= axis.left() && label.right() <= axis.right());
    assert!(label.top() >= axis.top() && label.bottom() <= axis.bottom());
    assert!(axis.bottom() <= footer.top());
    cx.simulate_click(first, Modifiers::none());
    settle(cx);
    assert_eq!(bounds("chart-conflicts", cx), plot);
    assert_eq!(bounds("chart-footer", cx), footer);
    click("chart-zoom-in", cx);
    assert!(app.read_with(cx, |app, _| app.chart_span.unwrap().start == 0.0));
    click("chart-zoom-out", cx);
    assert!(app.read_with(cx, |app, _| app.chart_span.is_none()));
    click("chart-zoom-in", cx);
    click("chart-zoom-reset", cx);
    assert!(app.read_with(cx, |app, _| app.chart_span.is_none()
        && app.timeline.pinned()));
    click("timeline-latest", cx);
    click("legend-average", cx);
    click("log-scale", cx);
    app.read_with(cx, |app, _| {
        assert!(!app.chart_view.shown.average && app.chart_view.shown.best);
        assert!(!app.saved().log_scale);
    });
    click("diversity-toggle", cx);
    assert!(cx.debug_bounds("chart-diversity").is_none());
    assert!(bounds("chart-conflicts", cx).size.height > plot.size.height);
}

#[cfg(debug_assertions)]
#[gpui::test]
fn min_conflicts_charts_and_their_comparison_fit_at_minimum_size(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 700.0);
    app.update(cx, NQueensApp::run);
    settle(cx);
    let first_run = app.read_with(cx, |app, _| app.shown_entry.unwrap());
    app.update(cx, |app, cx| {
        app.config = RunConfig::new(Solver::MinConflicts, 12, 72);
        app.run(cx);
    });
    settle(cx);
    assert!(cx.debug_bounds("readout-Current").is_some());
    assert!(cx.debug_bounds("readout-Diversity").is_none());
    let marker = "chart-conflicts-restart-2";
    assert!(cx.debug_bounds(marker).is_some());
    click("chart-restarts", cx);
    assert!(cx.debug_bounds(marker).is_none());
    click("chart-restarts", cx);
    assert!(cx.debug_bounds(marker).is_some());
    let second = app.read_with(cx, |app, _| app.shown_entry.unwrap());
    app.update(cx, |app, cx| {
        app.pick_run(Slot::A, first_run, cx);
        app.pick_run(Slot::B, second, cx);
    });
    settle(cx);
    let compare = bounds("chart-conflicts", cx);
    let panel = bounds("charts-panel", cx);
    assert!(bounds("comparison-settings", cx).bottom() <= panel.bottom() - px(PADDING));
    assert!(cx.debug_bounds("comparison-size-warning").is_some());
    assert!(cx.debug_bounds("comparison-solver-warning").is_some());
    cx.simulate_mouse_move(compare.center(), None, Modifiers::none());
    settle(cx);
    assert!(cx.debug_bounds("comparison-best-A").is_some());
    assert!(cx.debug_bounds("comparison-best-B").is_some());
    assert_eq!(bounds("chart-conflicts", cx), compare);
    click("legend-a", cx);
    click("comparison-disclosure", cx);
    app.read_with(cx, |app, _| {
        assert_eq!(app.chart_view.shown_runs, [false, true]);
        assert_eq!(app.shown_entry, Some(second));
        assert!(!app.timeline.inspecting());
    });
    assert!(cx.debug_bounds("comparison-rows").is_none());
    assert!(bounds("chart-conflicts", cx).size.height > compare.size.height);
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
    cx.update(|cx| cx.bind_keys(key_bindings(CommandKey::Command)));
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
    cx.update(|cx| cx.bind_keys(key_bindings(CommandKey::Command)));
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.run_until_parked();

    cx.update(|window, cx| app.update(cx, |app, cx| app.start_edit(Field::Seed, window, cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("1 2 x 3 backspace 4 space");
    app.read_with(cx, |app, cx| {
        assert_eq!(app.field_input.read(cx).text(), "124");
        assert_eq!(app.speed, Speed::Slow, "digits are not speed shortcuts");
        assert!(app.is_idle(), "space does not start a run");
    });
    // The arrows move the caret instead of stepping a run.
    cx.simulate_keystrokes("left left 5 right");
    app.read_with(cx, |app, cx| {
        assert_eq!(app.field_input.read(cx).text(), "1524");
        assert!(app.progress.is_none(), "→ does not step");
    });
    assert!(
        key_bindings(CommandKey::Control)
            .iter()
            .flat_map(gpui::KeyBinding::keystrokes)
            .all(|key| !key.modifiers().platform),
        "no shortcut needs ⌘ off a Mac"
    );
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
    cx.simulate_keystrokes("4");
    assert_eq!(app.read_with(cx, |app, _| app.speed), Speed::Max);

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
        app.select_board_theme(BoardTheme::Midnight, cx);
        app.board_options = BoardOptions {
            style: crate::gui::theme::QueenStyle::Outline,
            coordinates: false,
            guides: true,
            badges: false,
        };
    });
    assert!(!path.exists(), "nothing is written before the save delay");
    // Changes are written together once the save delay has passed.
    cx.executor().advance_clock(SAVE_DELAY);
    cx.run_until_parked();

    let saved = Store::new(path.clone()).load();
    assert_eq!(saved.speed, "fast");
    assert_eq!(saved.theme, "light");
    assert_eq!(saved.board_theme, "midnight");
    assert_eq!(
        saved.board_options,
        app.read_with(cx, |app, _| app.board_options)
    );
    assert!(saved.window_width.is_some());
    let expected = app.read_with(cx, |app, _| app.config);
    assert_eq!(saved.run.config(MIN_BOARD_SIZE..=MAX_BOARD_SIZE), expected);

    let restored = cx.update(|_, cx| cx.new(|cx| NQueensApp::from_saved(cx, &saved)));
    restored.read_with(cx, |app, _| {
        assert_eq!(app.config, expected);
        assert_eq!(app.speed, Speed::Fast);
        assert_eq!(app.theme_choice, ThemeChoice::Light);
        assert_eq!(app.board_theme, BoardTheme::Midnight);
        assert_eq!(app.board_options, saved.board_options);
        assert!(app.store.is_none(), "an app without a store saves nothing");
    });

    // Closing the window saves state that changed without saving at once.
    assert!(saved.log_scale);
    app.update(cx, |app, _| app.chart_view.log_scale = false);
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
            speed: Speed::Max.name().to_owned(),
            ..Saved::default()
        };
        NQueensApp::new_in_window(window, cx, Some(Store::new(path)), &saved)
    })
}

#[gpui::test]
fn a_link_opens_its_run_without_replacing_the_saved_settings(cx: &mut TestAppContext) {
    let directory = std::env::temp_dir().join(format!("n_queens_link_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let path = directory.join("settings.json");
    let (app, cx) = open_with_store(cx, &path);
    let own = app.read_with(cx, |app, _| app.config);
    let saved_run = || {
        Store::new(path.clone())
            .load()
            .run
            .config(MIN_BOARD_SIZE..=MAX_BOARD_SIZE)
    };

    // `with_link` consumes the app, as at startup, so build a second one to move in.
    let linked = cx.update(|_, cx| {
        let saved = app.read(cx).saved();
        cx.new(|cx| {
            let mut app = NQueensApp::from_saved(cx, &saved)
                .with_link("https://example.com/?solver=ga&size=8&seed=138");
            app.store = Some(Store::new(path.clone()));
            app
        })
    });
    let expected = RunConfig::new(Solver::Ga, 8, 138);
    linked.read_with(cx, |app, _| {
        assert_eq!(app.config, expected);
        assert!(app.is_idle(), "a link does not start its run");
    });

    // Running it and changing another preference save the reader's own settings.
    linked.update(cx, |app, cx| {
        app.run(cx);
        app.select_speed(Speed::Fast, cx);
    });
    cx.executor().advance_clock(SAVE_DELAY);
    cx.run_until_parked();
    assert_eq!(saved_run(), own);
    assert_eq!(Store::new(path.clone()).load().speed, Speed::Fast.name());

    // Changing the run makes the linked settings the reader's own.
    linked.update(cx, |app, cx| app.resize(Direction::Up, cx));
    cx.executor().advance_clock(SAVE_DELAY);
    cx.run_until_parked();
    let changed = saved_run();
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(changed, RunConfig::new(Solver::Ga, 9, 138));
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

    window_cx.update(|window, cx| {
        reopened.update(cx, |app, cx| app.confirm_history_removal(None, window, cx));
    });
    window_cx.simulate_prompt_answer("Clear history");
    window_cx.run_until_parked();
    let (cleared, window_cx) = open_with_store(cx, &path);
    let runs = cleared.read_with(window_cx, |app, _| app.runs.len());
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(runs, 0, "clearing the history clears the file");
}

#[cfg(debug_assertions)]
#[gpui::test]
fn history_actions_target_the_row_without_replacing_the_board(cx: &mut TestAppContext) {
    use crate::gui::{export, link};

    let (app, cx) = narrow_window(cx, 1000.0);
    app.update(cx, |app, cx| app.show_side_tab(SideTab::History, cx));
    settle(cx);
    assert!(cx.debug_bounds("empty-history").is_some());
    assert!(cx.debug_bounds("comparison-strip").is_none());
    let first = run_two_seeds(&app, cx);
    let board = app.read_with(cx, |app, _| app.progress.clone().unwrap());
    click("hide-charts", cx);
    click("pick-A-1", cx);
    assert!(cx.debug_bounds("charts-panel").is_none());
    click("pick-B-2", cx);
    assert!(cx.debug_bounds("charts-panel").is_some());
    click("swap-comparison", cx);
    app.read_with(cx, |app, _| {
        assert_eq!(app.runs.pair().unwrap().map(|entry| entry.id), [2, 1]);
        assert_eq!(app.chart_tab, ChartTab::Compare);
    });
    click("compare-A", cx);
    app.read_with(cx, |app, _| {
        assert_eq!(app.runs.picked(Slot::A), None);
        assert_eq!(app.runs.picked(Slot::B), Some(1));
        assert_eq!(app.chart_tab, ChartTab::Run);
    });
    click("reset-comparison", cx);
    assert_eq!(app.read_with(cx, |app, _| app.runs.picked(Slot::B)), None);

    let clipboard = |cx: &VisualTestContext| cx.read_from_clipboard().unwrap().text().unwrap();
    click("more-1", cx);
    click("dropdown-row-2", cx);
    assert_eq!(clipboard(cx), u64::MAX.to_string());
    click("more-1", cx);
    click("dropdown-row-3", cx);
    assert_eq!(clipboard(cx), link::to_run(&first));
    click("more-1", cx);
    click("dropdown-row-4", cx);
    assert_eq!(clipboard(cx), export::cli_command(&first));
    click("more-1", cx);
    click("dropdown-row-5", cx);
    let path = std::env::temp_dir().join(format!(
        "n_queens_history_export_{}.csv",
        std::process::id()
    ));
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    settle(cx);
    let csv = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(
        csv.lines().nth(1).unwrap().split(',').nth(1),
        Some("18446744073709551615")
    );
    app.read_with(cx, |app, _| {
        assert_eq!(app.shown_entry, Some(2));
        assert!(Rc::ptr_eq(app.progress.as_ref().unwrap(), &board));
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn deleting_history_asks_first_and_keeps_the_board_and_newer_runs(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 1000.0);
    app.update(cx, |app, cx| app.show_side_tab(SideTab::History, cx));
    let first = run_two_seeds(&app, cx);
    let board = app.read_with(cx, |app, _| app.progress.clone().unwrap());
    click("pick-A-1", cx);
    click("pick-B-2", cx);
    click("more-2", cx);
    click("dropdown-row-6", cx);
    cx.simulate_prompt_answer("Cancel");
    settle(cx);
    assert_eq!(app.read_with(cx, |app, _| app.runs.len()), 2);
    click("more-2", cx);
    click("dropdown-row-6", cx);
    cx.simulate_prompt_answer("Delete");
    settle(cx);
    app.read_with(cx, |app, _| {
        assert_eq!(app.shown_entry, None);
        assert!(Rc::ptr_eq(app.progress.as_ref().unwrap(), &board));
        assert_eq!(app.runs.picked(Slot::A), Some(1));
        assert_eq!(app.runs.picked(Slot::B), None);
        assert_eq!(app.chart_tab, ChartTab::Run);
    });

    click("more-1", cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(app.read_with(cx, |app, _| app.config), first);
    click("clear-history", cx);
    cx.simulate_prompt_answer("Cancel");
    settle(cx);
    assert_eq!(app.read_with(cx, |app, _| app.runs.len()), 1);
    click("clear-history", cx);
    // A run finishing after the question was asked must not get deleted.
    app.update(cx, NQueensApp::run);
    settle(cx);
    cx.simulate_prompt_answer("Clear history");
    settle(cx);
    app.read_with(cx, |app, _| {
        assert_eq!(app.runs.len(), 1);
        assert!(app.runs.get(1).is_none());
        assert_eq!(app.shown_entry, Some(3));
    });
    click("rerun-3", cx);
    assert_eq!(app.read_with(cx, |app, _| app.shown_entry), Some(4));
}

#[cfg(debug_assertions)]
#[gpui::test]
fn history_keeps_comparison_visible_while_runs_scroll(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (app, cx) = cx.add_window_view(|window, cx| {
        let mut saved = Saved::default();
        saved.panels.sidebar_width = Some(360.0);
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    cx.simulate_resize(gpui::size(px(1160.0), px(700.0)));
    app.update(cx, |app, cx| {
        app.show_side_tab(SideTab::History, cx);
        app.speed = Speed::Max;
        app.config = RunConfig::new(Solver::MinConflicts, 12, u64::MAX);
    });
    for _ in 0..10 {
        app.update(cx, NQueensApp::run);
        cx.run_until_parked();
    }
    settle(cx);
    let strip = cx.debug_bounds("comparison-strip").unwrap();
    let panel = cx.debug_bounds("controls-panel").unwrap();
    let row = cx.debug_bounds("history-run-10").unwrap();
    assert!(strip.bottom() <= row.top());
    assert!(cx.debug_bounds("reset-comparison").unwrap().right() <= strip.right());
    assert!(cx.debug_bounds("hide-controls").unwrap().right() <= panel.right());
    for name in ["sparkline-10", "more-10"] {
        let bounds = cx.debug_bounds(name).unwrap();
        assert!(bounds.left() >= row.left() && bounds.right() <= row.right());
    }
    app.update(cx, |app, cx| {
        let max = app.side_scroll.max_offset().y;
        assert!(max > px(0.0));
        app.side_scroll.set_offset(point(px(0.0), -max));
        cx.notify();
    });
    settle(cx);
    assert_eq!(cx.debug_bounds("comparison-strip"), Some(strip));
    let last = cx.debug_bounds("history-run-1").unwrap();
    assert!(last.top() >= strip.bottom());
    assert!(last.bottom() <= panel.bottom());
    cx.simulate_click(last.center(), Modifiers::none());
    settle(cx);
    assert_eq!(app.read_with(cx, |app, _| app.shown_entry), Some(1));
}

/// The app at full speed in a window of the minimum width with its narrowest sidebar.
#[cfg(debug_assertions)]
fn narrow_window(
    cx: &mut TestAppContext,
    height: f32,
) -> (Entity<NQueensApp>, &mut VisualTestContext) {
    cx.update(|cx| {
        cx.bind_keys(key_bindings(CommandKey::Command));
        cx.set_reduce_motion(true);
    });
    let (app, cx) = cx.add_window_view(|window, cx| {
        let mut saved = Saved {
            speed: "max".into(),
            ..Saved::default()
        };
        saved.panels.sidebar_width = Some(360.0);
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    cx.simulate_resize(gpui::size(px(1160.0), px(height)));
    settle(cx);
    (app, cx)
}

#[cfg(debug_assertions)]
fn bounds(name: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(name).expect(name)
}

#[cfg(debug_assertions)]
fn click(name: &'static str, cx: &mut VisualTestContext) {
    let target = bounds(name, cx).center();
    cx.simulate_click(target, Modifiers::none());
    settle(cx);
}

/// Finishes runs 1 and 2, of the largest seed and 42, and returns the first's settings.
#[cfg(debug_assertions)]
fn run_two_seeds(app: &Entity<NQueensApp>, cx: &mut VisualTestContext) -> RunConfig {
    let first = RunConfig::new(Solver::MinConflicts, 12, u64::MAX);
    for seed in [first.seed, 42] {
        app.update(cx, |app, cx| {
            app.config = RunConfig { seed, ..first };
            app.run(cx);
        });
        settle(cx);
    }
    first
}

/// Presses and releases a key, which is what clicks a focused control.
#[cfg(debug_assertions)]
fn press(key: &'static str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse(key).unwrap(),
    });
    settle(cx);
}

/// What assistive technology sees. The window must have accessibility active.
#[cfg(debug_assertions)]
fn accessibility_tree(cx: &mut VisualTestContext) -> serde_json::Value {
    let json = cx.update(|window, _| window.debug_a11y_tree_json());
    serde_json::from_str(&json.unwrap()).unwrap()
}

/// The accessible name of the control with keyboard focus; empty for none.
#[cfg(debug_assertions)]
fn focused_name(cx: &mut VisualTestContext) -> String {
    let tree = accessibility_tree(cx);
    let node = tree["gpui_focus"].as_str().unwrap_or_default();
    let name = &tree["nodes"][node]["aria"]["label"];
    name.as_str().unwrap_or_default().to_owned()
}

/// Presses Tab until the control called `name` has focus.
#[cfg(debug_assertions)]
fn tab_to(name: &str, cx: &mut VisualTestContext) {
    for _ in 0..200 {
        press("tab", cx);
        if focused_name(cx) == name {
            return;
        }
    }
    panic!("Tab never reached {name}");
}

#[cfg(debug_assertions)]
#[gpui::test]
fn tab_reaches_every_control_and_each_has_a_name(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 700.0);
    cx.simulate_accessibility_activation();
    run_two_seeds(&app, cx);
    app.update(cx, |app, cx| {
        app.batch.count = 5;
        app.start_batch(cx);
    });
    finish_batch(&app, cx);
    for tab in [SideTab::Settings, SideTab::History, SideTab::Batch] {
        app.update(cx, |app, cx| app.show_side_tab(tab, cx));
        cx.update(|window, cx| app.read(cx).focus_handle.clone().focus(window, cx));
        settle(cx);
        let mut reached = Vec::new();
        loop {
            press("tab", cx);
            let name = focused_name(cx);
            assert!(!name.is_empty(), "a nameless stop after {reached:?}");
            if reached.first() == Some(&name) {
                break;
            }
            reached.push(name);
        }

        let tree = accessibility_tree(cx);
        for node in tree["nodes"].as_object().unwrap().values() {
            let aria = &node["aria"];
            let actions = aria["on_action"].as_array();
            let takes = |action| actions.is_some_and(|all| all.iter().any(|name| name == action));
            if takes("Click") {
                let name = aria["label"].as_str().unwrap_or_default();
                assert!(!name.is_empty(), "{node}");
                // Rows and tabs are clicked too, but have a menu or a strip for the keys.
                assert!(
                    !takes("Focus") || reached.iter().any(|reached| reached == name),
                    "Tab misses {name}: {reached:?}"
                );
            }
        }
        if tab == SideTab::Batch {
            assert!(
                reached.last().unwrap().starts_with("More actions for seed"),
                "the rows come after the charts: {reached:?}"
            );
        }
    }
}

#[cfg(debug_assertions)]
#[gpui::test]
fn a_focused_control_takes_space_and_gets_focus_back(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 700.0);
    cx.simulate_accessibility_activation();
    // Focus changes reach blur listeners only in the active window.
    cx.update(|window, _| window.activate_window());
    settle(cx);

    // A list closes back to the button that opened it, without starting a run.
    tab_to("Playback speed", cx);
    press("space", cx);
    assert!(app.read_with(cx, |app, _| app.dropdown.is_some()));
    press("escape", cx);
    assert!(app.read_with(cx, |app, _| app.dropdown.is_none()));
    assert_eq!(focused_name(cx), "Playback speed");
    press("space", cx);
    press("tab", cx);
    assert!(app.read_with(cx, |app, _| app.dropdown.is_none()));

    // So does a field after Enter, while Tab applies the value and moves on.
    tab_to("Board size", cx);
    press("enter", cx);
    cx.simulate_keystrokes("2 0 enter");
    settle(cx);
    assert_eq!(app.read_with(cx, |app, _| app.config.size), 20);
    assert_eq!(focused_name(cx), "Board size");
    press("enter", cx);
    cx.simulate_keystrokes("3 0");
    press("tab", cx);
    assert_eq!(app.read_with(cx, |app, _| app.config.size), 30);
    assert_eq!(focused_name(cx), "Increase Board size");
    press("space", cx);
    app.read_with(cx, |app, _| {
        assert_eq!(app.config.size, 31);
        assert!(app.is_idle() && app.progress.is_none(), "Space did not run");
    });

    // A dialog keeps Tab inside it.
    tab_to("Save preset", cx);
    press("space", cx);
    cx.simulate_keystrokes("x");
    let stops: Vec<_> = (0..4)
        .map(|_| {
            press("tab", cx);
            focused_name(cx)
        })
        .collect();
    assert_eq!(stops, ["Cancel", "Save", "Name", "Cancel"]);
    press("escape", cx);
    assert_eq!(focused_name(cx), "Save preset");

    // After a click the window has the keys, so Space runs.
    click("speed", cx);
    press("escape", cx);
    press("space", cx);
    assert!(app.read_with(cx, |app, _| app.can_replay()));

    // Dismissing the result removes the focused button, but not the shortcuts.
    tab_to("Hide result actions", cx);
    press("space", cx);
    assert!(cx.debug_bounds("run-result").is_none());
    press("f", cx);
    assert!(app.read_with(cx, |app, _| app.focus_mode));
}

#[cfg(debug_assertions)]
#[gpui::test]
fn tab_scrolls_the_focused_control_into_view(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 700.0);
    cx.simulate_accessibility_activation();
    app.update(cx, |app, cx| {
        app.expanded_sections
            .extend(Section::for_solver(Solver::Ga));
        cx.notify();
    });
    settle(cx);
    let view = |app: &Entity<NQueensApp>, cx: &VisualTestContext| {
        app.read_with(cx, |app, _| match app.side_tab {
            SideTab::Batch => app.batch.scroll.bounds(),
            _ => app.side_scroll.bounds(),
        })
    };
    let inside = |control: Bounds<Pixels>, view: Bounds<Pixels>| {
        control.top() >= view.top() && control.bottom() <= view.bottom()
    };
    let last = "increase-Min diversity";
    assert!(!inside(bounds(last, cx), view(&app, cx)));
    tab_to("Increase Min diversity", cx);
    assert!(inside(bounds(last, cx), view(&app, cx)));
    tab_to("General", cx);
    assert!(inside(bounds("General", cx), view(&app, cx)));

    // The batch headings cover the top of the rows, so those need to clear them.
    app.update(cx, |app, cx| {
        app.config = RunConfig::new(Solver::MinConflicts, 12, 1);
        app.start_batch(cx);
        app.show_side_tab(SideTab::Batch, cx);
    });
    finish_batch(&app, cx);
    settle(cx);
    tab_to("More actions for seed 20", cx);
    assert!(inside(bounds("batch-more-20", cx), view(&app, cx)));
    for _ in 0..18 {
        press("shift-tab", cx);
    }
    assert_eq!(focused_name(cx), "More actions for seed 2");
    let headings = bounds("batch-sort-seed", cx);
    assert!(bounds("batch-more-2", cx).top() >= headings.bottom());
}

#[cfg(debug_assertions)]
#[gpui::test]
fn the_focused_board_is_explored_selected_and_panned_by_keyboard(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 700.0);
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.activate_window());
    app.update(cx, NQueensApp::run);
    settle(cx);
    let before = app.read_with(cx, |app, _| (app.config, app.history.len()));
    let cursor = |cx: &VisualTestContext| app.read_with(cx, |app, _| app.cursor());
    let selected = |cx: &VisualTestContext| app.read_with(cx, |app, _| app.selected_queen);

    let board = app.read_with(cx, |app, _| app.board_description());
    tab_to(&board, cx);
    assert_eq!(cursor(cx), (9, 9), "it starts in the middle");
    press("left", cx);
    press("up", cx);
    assert_eq!(cursor(cx), (8, 8));
    let tree = accessibility_tree(cx);
    let node = tree["gpui_focus"].as_str().unwrap();
    let value = tree["nodes"][node]["aria"]["value"].as_str().unwrap();
    assert!(value.starts_with("Column 9, row 9, "), "{value}");

    // The run solved the board, so this queen is safe.
    let row = app.read_with(cx, |app, _| usize::from(app.positions()[8]));
    for _ in 8..row {
        press("down", cx);
    }
    for _ in row..8 {
        press("up", cx);
    }
    assert!(cx.debug_bounds("hover-readout").is_some());
    press("enter", cx);
    assert_eq!(selected(cx), Some(8));
    assert!(
        cx.debug_bounds("hover-readout").is_none(),
        "the selection names the square"
    );
    press("enter", cx);
    assert_eq!(selected(cx), None);
    for _ in 0..20 {
        press("left", cx);
    }
    assert_eq!(cursor(cx), (0, row), "it stops at the edge");
    press("shift-right", cx);
    assert_eq!(cursor(cx), (0, row), "the whole board has nothing to pan");

    press("cmd-=", cx);
    let view = app.read_with(cx, |app, _| app.viewport());
    assert!(!view.is_full());
    press("shift-right", cx);
    press("shift-down", cx);
    app.read_with(cx, |app, _| {
        let half = view.span / 2.0;
        assert_eq!(app.viewport(), view.pan(half, half));
        assert_eq!(app.cursor(), app.viewport().center_square());
    });
    for _ in 0..20 {
        press("left", cx);
        app.read_with(cx, |app, _| {
            let (column, row) = app.cursor();
            assert!(app.viewport().contains_square(column, row));
        });
    }
    assert_eq!(cursor(cx).0, 0);
    let after = app.read_with(cx, |app, _| (app.config, app.history.len()));
    assert_eq!(after, before, "the arrows neither resize nor step");

    press("tab", cx);
    assert_eq!(app.read_with(cx, |app, _| app.pointed_square()), None);
    press("down", cx);
    assert_ne!(app.read_with(cx, |app, _| app.config.size), before.0.size);
}

#[cfg(debug_assertions)]
#[gpui::test]
fn q_steps_through_safe_queens(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 700.0);
    app.update(cx, NQueensApp::run);
    settle(cx);
    assert!(!app.read_with(cx, |app, _| app.has_conflicts()));
    let mut select = |key| {
        press(key, cx);
        app.read_with(cx, |app, _| app.selected_queen)
    };
    assert_eq!(select("a"), None);
    assert_eq!(select("q"), Some(0));
    assert_eq!(select("q"), Some(1));
    assert_eq!(select("shift-q"), Some(0));
    assert_eq!(select("shift-q"), Some(17));
}

#[cfg(debug_assertions)]
#[gpui::test]
fn the_focused_divider_resizes_the_sidebar(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 700.0);
    cx.simulate_accessibility_activation();
    let saved = |cx: &VisualTestContext| app.read_with(cx, |app, _| app.panels.sidebar_width);
    tab_to("Sidebar width", cx);
    press("left", cx);
    assert_eq!(saved(cx), Some(380.0));
    assert_eq!(bounds("controls-panel", cx).size.width, px(380.0));
    press("right", cx);
    press("right", cx);
    assert_eq!(saved(cx), Some(360.0), "no narrower than the smallest");
    press("enter", cx);
    assert_eq!(saved(cx), None);

    // A window too small for the saved width does not replace it.
    app.update(cx, |app, cx| {
        app.panels.sidebar_width = Some(900.0);
        cx.notify();
    });
    settle(cx);
    press("left", cx);
    assert_eq!(saved(cx), Some(900.0));
    assert_eq!(focused_name(cx), "Sidebar width");
    assert!(app.read_with(cx, |app, _| app.progress.is_none()));
}

#[cfg(debug_assertions)]
#[gpui::test]
fn tab_scrolls_a_long_list_of_attackers(cx: &mut TestAppContext) {
    use n_queens_problem::ga::chromosome::Chromosome;

    let (app, cx) = narrow_window(cx, 700.0);
    cx.simulate_accessibility_activation();
    app.update(cx, NQueensApp::run);
    settle(cx);
    app.update(cx, |app, cx| {
        let diagonal = (0..app.config.size).collect();
        Rc::make_mut(app.progress.as_mut().unwrap()).board = Chromosome::new(diagonal);
        app.inspect_column(0, cx);
    });
    settle(cx);
    let scrolled = |cx: &VisualTestContext| {
        app.read_with(cx, |app, _| {
            (
                app.attackers_scroll.offset().x,
                app.attackers_scroll.max_offset().x,
            )
        })
    };
    tab_to("Attacker at column 18, row 18", cx);
    let (offset, max) = scrolled(cx);
    assert!(max > px(0.0));
    assert_eq!(offset, -max);
    tab_to("Attacker at column 2, row 2", cx);
    assert_eq!(scrolled(cx).0, px(0.0));
}

/// The hint that the keys are showing.
fn hint(app: &Entity<NQueensApp>, cx: &VisualTestContext) -> Option<String> {
    app.read_with(cx, |app, cx| Hints::text(app.explained?, cx))
        .map(|text| text.to_string())
}

#[cfg(debug_assertions)]
#[gpui::test]
fn h_shows_every_hint_starting_at_the_focused_control(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 700.0);
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.activate_window());
    settle(cx);

    // A disabled button is no stop for Tab, but says why it is disabled.
    tab_to("Step", cx);
    press("h", cx);
    let step = hint(&app, cx).unwrap();
    assert!(step.contains("Step") || step.contains("step"), "{step}");
    let (button, tooltip) = (bounds("step", cx), bounds("tooltip", cx));
    assert!(tooltip.top() > button.bottom());
    assert_eq!(tooltip.left(), button.left());
    press("h", cx);
    assert_ne!(hint(&app, cx), Some(step.clone()));
    assert_eq!(bounds("tooltip", cx).left(), bounds("stop", cx).left());
    press("shift-h", cx);
    assert_eq!(hint(&app, cx), Some(step));
    press("escape", cx);
    assert_eq!(hint(&app, cx), None);
    assert!(cx.debug_bounds("tooltip").is_none());
    assert_eq!(focused_name(cx), "Step", "focus stays");

    run_two_seeds(&app, cx);
    app.update(cx, |app, cx| app.show_side_tab(SideTab::History, cx));
    settle(cx);
    let window = cx.update(|window, _| window.viewport_size());
    let mut seen = Vec::new();
    let mut first = None;
    loop {
        press("h", cx);
        let shown = app.read_with(cx, |app, _| app.explained);
        if first.is_some() && first == shown {
            break;
        }
        first = first.or(shown);
        let tooltip = bounds("tooltip", cx);
        assert!(tooltip.left() >= px(0.0) && tooltip.right() <= window.width);
        assert!(tooltip.top() >= px(0.0) && tooltip.bottom() <= window.height);
        seen.push(hint(&app, cx).unwrap());
    }
    for part in [
        "Attacking pairs on the displayed board",
        "No attacked queens to inspect",
        "Best conflicts · Start:",
    ] {
        assert!(
            seen.iter().any(|hint| hint.starts_with(part)),
            "no hint starts with {part}: {seen:#?}"
        );
    }

    // Any other key, or the pointer, puts it away.
    press("a", cx);
    assert_eq!(hint(&app, cx), None);
    press("h", cx);
    assert!(hint(&app, cx).is_some());
    cx.simulate_mouse_move(point(px(5.0), px(5.0)), None, Modifiers::none());
    settle(cx);
    assert_eq!(hint(&app, cx), None);
}

#[cfg(debug_assertions)]
#[gpui::test]
fn the_keys_read_out_and_scroll_a_comparison(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 700.0);
    cx.simulate_accessibility_activation();
    app.update(cx, NQueensApp::run);
    settle(cx);
    let first = app.read_with(cx, |app, _| app.shown_entry.unwrap());
    app.update(cx, |app, cx| {
        app.config = RunConfig::new(Solver::MinConflicts, 12, 72);
        app.run(cx);
    });
    settle(cx);
    let second = app.read_with(cx, |app, _| app.shown_entry.unwrap());
    app.update(cx, |app, cx| {
        app.pick_run(Slot::A, first, cx);
        app.pick_run(Slot::B, second, cx);
    });
    settle(cx);
    let cursor = |cx: &VisualTestContext| app.read_with(cx, |app, _| app.compare_cursor());
    let [longest, shortest] = app.read_with(cx, |app, _| {
        let ends = app
            .runs
            .pair()
            .unwrap()
            .map(|run| run.samples.last().unwrap().iteration);
        [ends[0].max(ends[1]), ends[0].min(ends[1])]
    });
    assert!(shortest < longest);

    press(".", cx);
    assert_eq!(cursor(cx), None, "nothing follows the end");
    assert!(cx.debug_bounds("comparison-best-A").is_none());
    press(",", cx);
    assert_eq!(cursor(cx), Some(longest - 1));
    assert!(cx.debug_bounds("comparison-best-A").is_some());
    let tree = accessibility_tree(cx);
    let described = format!("Best conflicts at Epoch / pass {}: run A ", longest - 1);
    assert!(tree["nodes"].as_object().unwrap().values().any(|node| {
        let label = node["aria"]["label"].as_str().unwrap_or_default();
        label.starts_with(&described) && label.ends_with("run B —")
    }));
    press(".", cx);
    assert_eq!(cursor(cx), Some(longest));

    // Zoomed in, the plot follows the cursor.
    app.update(cx, |app, cx| {
        app.chart_span = Some(Span {
            start: 0.0,
            end: 2.0,
        });
        cx.notify();
    });
    press(",", cx);
    app.read_with(cx, |app, _| {
        let span = app.chart_span.unwrap();
        assert!((span.start..=span.end).contains(&f64::from(longest - 1)));
    });
    press("escape", cx);
    assert_eq!(cursor(cx), None);
    assert!(cx.debug_bounds("comparison-best-A").is_none());

    let size = app.read_with(cx, |app, _| app.config.size);
    let offset =
        |cx: &VisualTestContext| app.read_with(cx, |app, _| app.differences_scroll.offset().y);
    tab_to("Settings that differ", cx);
    press("up", cx);
    assert_eq!(offset(cx), px(0.0));
    press("down", cx);
    assert!(offset(cx) < px(0.0));
    assert_eq!(app.read_with(cx, |app, _| app.config.size), size);
}

#[cfg(debug_assertions)]
#[gpui::test]
fn t_steps_through_the_restarts_and_names_them(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 700.0);
    cx.simulate_accessibility_activation();
    app.update(cx, |app, cx| {
        app.config = RunConfig::new(Solver::MinConflicts, 6, 1);
        app.run(cx);
    });
    settle(cx);
    let restarts = app.read_with(cx, |app, _| app.history.restarts().to_vec());
    let [first, second, .., last] = restarts[..] else {
        panic!("too few restarts to step through: {restarts:?}");
    };
    let mut pin = |key| {
        press(key, cx);
        let pin = app.read_with(cx, |app, _| app.timeline.pin.unwrap());
        let kind = if pin.restarted { "Restart" } else { "Pinned" };
        let name = format!("{kind} · {}", group_digits(pin.iteration));
        let tree = accessibility_tree(cx);
        let nodes = tree["nodes"].as_object().unwrap();
        assert!(
            nodes
                .values()
                .any(|node| node["aria"]["label"] == name.as_str()),
            "nothing is named {name}"
        );
        (pin.iteration, pin.restarted)
    };
    assert_eq!(pin("t"), (first, true));
    assert_eq!(pin("t"), (second, true));
    assert_eq!(pin("shift-t"), (first, true));
    assert_eq!(pin("shift-t"), (last, true), "it wraps around");
    assert_eq!(pin("t"), (first, true));
    assert_eq!(pin(","), (first - 1, false));
    assert_eq!(pin("t"), (first, true));

    // Zoomed in, the chart moves to show the restart.
    app.update(cx, |app, cx| {
        app.chart_span = Some(Span {
            start: 0.0,
            end: f64::from(last) - 1.0,
        });
        cx.notify();
    });
    press("shift-t", cx);
    app.read_with(cx, |app, _| {
        let span = app.chart_span.unwrap();
        assert!((span.start..=span.end).contains(&f64::from(last)));
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn comma_and_period_step_the_pinned_sample(cx: &mut TestAppContext) {
    let (app, cx) = narrow_window(cx, 700.0);
    app.update(cx, NQueensApp::run);
    settle(cx);
    let pinned = |cx: &VisualTestContext| {
        app.read_with(cx, |app, _| app.timeline.pin.map(|pin| pin.iteration))
    };
    let last = iteration(&app, cx).unwrap();
    press(".", cx);
    assert_eq!(pinned(cx), None, "nothing follows the latest");
    press(",", cx);
    assert_eq!(pinned(cx), Some(last - 1));
    press(",", cx);
    assert_eq!(pinned(cx), Some(last - 2));
    press(".", cx);
    assert_eq!(pinned(cx), Some(last - 1));
    press("escape", cx);
    assert_eq!(pinned(cx), None);
}

/// Lets a batch's driver poll until the batch ends.
fn finish_batch(app: &Entity<NQueensApp>, cx: &TestAppContext) {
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

#[cfg(debug_assertions)]
#[gpui::test]
fn sorting_a_batch_preserves_the_seed_loaded_from_a_row(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|window, cx| {
        let saved = Saved {
            run: SavedConfig::from(&RunConfig::new(Solver::MinConflicts, 12, 100)),
            ..Saved::default()
        };
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    cx.simulate_resize(gpui::size(px(1220.), px(1500.)));
    app.update(cx, |app, cx| {
        app.show_side_tab(SideTab::Batch, cx);
        app.batch.count = 5;
        app.start_batch(cx);
    });
    finish_batch(&app, cx);
    cx.run_until_parked();
    assert!(cx.debug_bounds("batch-distribution").is_some());
    assert!(cx.debug_bounds("batch-export").is_some());
    let click = |name, cx: &mut VisualTestContext| {
        let button = cx.debug_bounds(name).expect(name);
        cx.simulate_click(button.center(), Modifiers::none());
        cx.run_until_parked();
    };
    click("batch-sort-seed", cx);
    app.read_with(cx, |app, _| {
        assert_eq!(app.batch.results.first().unwrap().seed, 104);
    });
    click("batch-row-104", cx);
    assert_eq!(app.read_with(cx, |app, _| app.config.seed), 104);
    click("batch-sort-elapsed", cx);
    app.read_with(cx, |app, _| {
        assert!(
            app.batch
                .results
                .windows(2)
                .all(|pair| pair[0].elapsed <= pair[1].elapsed)
        );
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn batch_filters_keep_the_original_results_and_row_actions_use_full_seeds(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.bind_keys(key_bindings(CommandKey::Command));
        cx.set_reduce_motion(true);
    });
    let config = RunConfig::new(Solver::MinConflicts, 12, u64::MAX);
    let (app, cx) = cx.add_window_view(|window, cx| {
        let saved = Saved {
            run: SavedConfig::from(&config),
            speed: Speed::Max.name().to_owned(),
            ..Saved::default()
        };
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    cx.simulate_resize(gpui::size(px(1220.), px(1500.)));
    app.update(cx, |app, cx| app.show_side_tab(SideTab::Batch, cx));
    settle(cx);
    let click = |name, cx: &mut VisualTestContext| {
        let button = cx.debug_bounds(name).expect(name);
        cx.simulate_click(button.center(), Modifiers::none());
        settle(cx);
    };
    click("batch-count-10", cx);
    cx.simulate_keystrokes("left left");
    assert_eq!(app.read_with(cx, |app, _| app.batch.count), 5);
    click("batch-run", cx);
    click("batch-count-50", cx);
    assert_eq!(app.read_with(cx, |app, _| app.batch.count), 5);
    finish_batch(&app, cx);
    settle(cx);
    click("batch-disclosure", cx);
    assert!(cx.debug_bounds("batch-distribution").is_none());
    click("batch-disclosure", cx);
    click("batch-bin-0", cx);
    assert!(cx.debug_bounds("batch-range").is_some());
    click("batch-range", cx);
    click("batch-row-2", cx);
    click("batch-filter-Unsolved", cx);
    assert!(cx.debug_bounds("batch-no-matches").is_some());
    assert!(cx.debug_bounds("batch-row-2").is_none());
    assert!(cx.debug_bounds("batch-distribution").is_some());
    click("batch-export", cx);
    let path = std::env::temp_dir().join(format!("n_queens_batch_{}.csv", std::process::id()));
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    settle(cx);
    let csv = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(
        csv.lines()
            .skip(1)
            .map(|row| row.split(',').nth(1).unwrap())
            .collect::<Vec<_>>(),
        ["0", "1", "2", "3", "18446744073709551615"]
    );
    click("batch-filter-Unsolved", cx);
    cx.simulate_keystrokes("left");
    settle(cx);
    let more = "batch-more-18446744073709551615";
    click(more, cx);
    click("dropdown-row-2", cx);
    assert_eq!(
        cx.read_from_clipboard().unwrap().text().unwrap(),
        u64::MAX.to_string()
    );
    click(more, cx);
    click("dropdown-row-3", cx);
    assert_eq!(
        cx.read_from_clipboard().unwrap().text().unwrap(),
        crate::gui::link::to_run(&config)
    );
    click(more, cx);
    click("dropdown-row-4", cx);
    assert_eq!(
        cx.read_from_clipboard().unwrap().text().unwrap(),
        crate::gui::export::cli_command(&config)
    );
    assert_eq!(app.read_with(cx, |app, _| app.config.seed), 2);
    click(more, cx);
    click("dropdown-row-1", cx);
    app.read_with(cx, |app, _| {
        assert_eq!(app.config, config);
        assert_eq!(
            app.progress.as_ref().unwrap().stop_reason,
            Some(StopReason::Solved)
        );
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn batch_headings_and_execution_stay_reachable_at_minimum_size(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (app, cx) = cx.add_window_view(|window, cx| {
        let mut saved = Saved::default();
        saved.panels.sidebar_width = Some(360.0);
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    cx.simulate_resize(gpui::size(px(1160.), px(700.)));
    app.update(cx, |app, cx| {
        app.show_side_tab(SideTab::Batch, cx);
        app.config = RunConfig::new(Solver::MinConflicts, 12, u64::MAX);
        app.batch.count = 100;
        app.start_batch(cx);
    });
    finish_batch(&app, cx);
    settle(cx);
    let execution = cx.debug_bounds("batch-execution").unwrap();
    assert!(cx.debug_bounds("batch-export").unwrap().right() <= execution.right());
    app.update(cx, |app, cx| {
        app.batch.scroll.scroll_to_bottom();
        cx.notify();
    });
    settle(cx);
    assert_eq!(cx.debug_bounds("batch-execution"), Some(execution));
    let heading = cx.debug_bounds("batch-sort-seed").unwrap();
    let last = cx.debug_bounds("batch-row-18446744073709551615").unwrap();
    let panel = cx.debug_bounds("controls-panel").unwrap();
    assert!(execution.bottom() <= heading.top() && heading.bottom() <= last.top());
    assert!(last.bottom() <= panel.bottom() && last.size.height == px(32.0));
    assert!(
        cx.debug_bounds("batch-more-18446744073709551615")
            .unwrap()
            .right()
            <= last.right()
    );
    cx.simulate_click(heading.center(), Modifiers::none());
    settle(cx);
    app.read_with(cx, |app, _| {
        assert_eq!(app.batch.results[0].seed, u64::MAX);
        assert_eq!(app.config.seed, u64::MAX);
        assert!(app.progress.is_none());
    });
    assert!(cx.debug_bounds("charts-panel").unwrap().size.height >= px(360.0));
}

#[cfg(debug_assertions)]
#[gpui::test]
fn failed_batch_without_results_can_be_replaced(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.simulate_resize(gpui::size(px(1160.), px(700.)));
    app.update(cx, |app, cx| {
        app.show_side_tab(SideTab::Batch, cx);
        app.config.ga.population = 0;
        app.start_batch(cx);
    });
    finish_batch(&app, cx);
    settle(cx);
    assert!(cx.debug_bounds("batch-Failed").is_some());
    assert!(cx.debug_bounds("batch-export").is_none());
    app.update(cx, |app, cx| {
        app.config = RunConfig::new(Solver::MinConflicts, 12, 42);
        app.start_batch(cx);
    });
    finish_batch(&app, cx);
    settle(cx);
    assert!(cx.debug_bounds("batch-Complete").is_some());
    assert!(cx.debug_bounds("batch-export").is_some());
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
    app.read_with(cx, NQueensApp::copy_cli_command);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    let expected = app.read_with(cx, |app, _| crate::gui::export::cli_command(&app.config));
    assert_eq!(copied, Some(expected));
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
    cx.update(|cx| cx.bind_keys(key_bindings(CommandKey::Command)));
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
    app.read_with(cx, |app, cx| assert!(app.field_input.read(cx).is_flagged()));
    cx.simulate_keystrokes("backspace 7 5 0 enter");
    app.read_with(cx, |app, _| {
        assert!(app.editing.is_none());
        assert_eq!(app.config.ga.population, 750);
    });
}

#[gpui::test]
fn a_steps_through_the_attacked_queens(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(key_bindings(CommandKey::Command)));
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

    cx.simulate_keystrokes("a");
    assert_eq!(
        app.read_with(cx, |app, _| app.selected_queen),
        Some(attacked[0])
    );
    cx.simulate_keystrokes("a");
    assert_eq!(
        app.read_with(cx, |app, _| app.selected_queen),
        Some(attacked[1])
    );
    cx.simulate_keystrokes("shift-a shift-a");
    assert_eq!(
        app.read_with(cx, |app, _| app.selected_queen),
        attacked.last().copied(),
        "going back from the first wraps around"
    );

    // A zoomed-in board moves to show the queen the key selects.
    app.update(cx, |app, _| {
        app.board_zoom = Some(Viewport::full(app.config.size).zoom(point(0.0, 0.0), 0.0));
    });
    cx.simulate_keystrokes("a");
    app.read_with(cx, |app, _| {
        let column = app.selected_queen.unwrap();
        let row = usize::from(app.positions()[column]);
        let view = app.viewport();
        assert!(!view.is_full());
        assert!(view.contains_square(column, row));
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

#[gpui::test]
fn replay_reconstructs_boards_and_restores_the_original_result(cx: &mut TestAppContext) {
    for solver in Solver::ALL {
        let app = new_app(cx, solver, 18);
        app.update(cx, NQueensApp::run);
        cx.run_until_parked();
        let (original, history, id, config) = app.read_with(cx, |app, _| {
            assert!(app.can_replay());
            (
                app.progress.clone().unwrap(),
                app.history.to_vec(),
                app.shown_entry,
                app.config,
            )
        });
        let mut expected = n_queens_problem::run::Run::start(config).unwrap();
        app.update(cx, NQueensApp::replay);
        cx.run_until_parked();
        app.read_with(cx, |app, _| {
            assert_eq!(app.playback_speed(), Speed::Slow);
            assert_eq!(app.saved().speed, "max");
            assert_eq!(app.positions(), expected.progress().board.get_positions());
            assert!(!app.can_replay());
        });
        assert_eq!(status(&app, cx), "Replaying");
        app.update(cx, NQueensApp::pause);
        cx.executor().advance_clock(PACE_TICK);
        cx.run_until_parked();
        assert_eq!(status(&app, cx), "Paused");
        app.update(cx, NQueensApp::step);
        cx.run_until_parked();
        expected.step();
        app.read_with(cx, |app, _| {
            assert_eq!(app.positions(), expected.progress().board.get_positions());
            assert_eq!(app.history[..], history[..2]);
        });
        app.update(cx, |app, cx| {
            app.select_speed(Speed::Max, cx);
            app.run(cx);
        });
        cx.run_until_parked();
        app.read_with(cx, |app, _| {
            assert!(app.is_idle() && app.replay.is_none());
            assert!(Rc::ptr_eq(app.progress.as_ref().unwrap(), &original));
            assert_eq!(app.history[..], history);
            assert_eq!(app.shown_entry, id);
            assert_eq!(app.runs.len(), 1);
        });
    }
}

#[gpui::test]
fn replay_of_a_stopped_run_ends_at_its_last_step(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::Ga, TEST_SIZE);
    for _ in 0..3 {
        app.update(cx, NQueensApp::step);
        cx.run_until_parked();
    }
    app.update(cx, NQueensApp::stop);
    let id = app.read_with(cx, |app, _| app.shown_entry.unwrap());
    app.update(cx, |app, cx| {
        app.reset(cx);
        app.show_entry(id, cx);
        app.replay(cx);
        app.pause(cx);
    });
    cx.run_until_parked();
    assert_eq!(iteration(&app, cx), Some(0));
    for step in 1..=2 {
        app.update(cx, NQueensApp::step);
        cx.run_until_parked();
        assert_eq!(iteration(&app, cx), Some(step));
    }
    assert_eq!(status(&app, cx), "Stopped");
    app.update(cx, NQueensApp::replay);
    cx.run_until_parked();
    app.update(cx, NQueensApp::stop);
    assert_eq!(iteration(&app, cx), Some(2));
    app.update(cx, NQueensApp::replay);
    cx.run_until_parked();
    app.update(cx, NQueensApp::reset);
    cx.executor().advance_clock(PACE_TICK);
    cx.run_until_parked();
    assert_eq!(status(&app, cx), "Ready");
    assert_eq!(app.read_with(cx, |app, _| app.runs.len()), 1);
}

#[cfg(debug_assertions)]
#[gpui::test]
fn minimap_navigates_without_changing_zoom_or_selection(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(key_bindings(CommandKey::Command)));
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.simulate_resize(gpui::size(px(1160.0), px(700.0)));
    cx.run_until_parked();
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    assert!(cx.debug_bounds("minimap").is_none());
    cx.simulate_keystrokes("a cmd-=");
    let map = cx.debug_bounds("minimap").unwrap();
    let (selected, view) = app.read_with(cx, |app, _| {
        let board = app.board_bounds.get().unwrap();
        assert!(map.right() < board.left());
        (app.selected_queen.unwrap(), app.viewport())
    });
    let far = map.bottom_right() - point(px(1.0), px(1.0));
    let last = usize::from(view.size) - 1;
    let target = if view.contains_square(last, last) {
        map.origin + point(px(1.0), px(1.0))
    } else {
        far
    };
    cx.simulate_click(target, Modifiers::none());
    let after_click = app.read_with(cx, |app, _| app.viewport());
    assert_ne!(after_click, view);
    let end = if target == far { map.origin } else { far };
    cx.simulate_mouse_down(target, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    app.read_with(cx, |app, _| {
        let next = app.viewport();
        assert_ne!(next, after_click);
        let corner = if target == far { 0 } else { last };
        assert_eq!(next, view.centered_on(corner, corner));
        assert_eq!(app.selected_queen, Some(selected));
        assert!(app.map_drag.is_none());
    });
    cx.simulate_keystrokes("cmd-0");
    assert!(cx.debug_bounds("minimap").is_none());
}

#[cfg(debug_assertions)]
#[gpui::test]
fn result_actions_retry_compare_and_dismiss_without_losing_history(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (app, cx) = cx.add_window_view(|window, cx| {
        let mut saved = Saved::default();
        saved.run.max_epochs = 1;
        saved.run.size = TEST_SIZE;
        saved.speed = Speed::Max.name().to_owned();
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    cx.simulate_resize(gpui::size(px(1160.0), px(700.0)));
    let click = |name, cx: &mut VisualTestContext| {
        settle(cx);
        let button = cx.debug_bounds(name).expect(name);
        cx.simulate_click(button.center(), Modifiers::none());
        settle(cx);
    };
    settle(cx);
    let board = app.read_with(cx, |app, _| app.board_bounds.get());
    app.update(cx, NQueensApp::run);
    settle(cx);
    let first = app.read_with(cx, |app, _| {
        assert_eq!(app.status(&Theme::LIGHT).0, "Limit reached");
        assert_eq!(app.board_bounds.get(), board, "the result moved the board");
        app.shown_entry.unwrap()
    });
    // Hovering the board names the square without taking the buttons away.
    let retry = cx.debug_bounds("retry-limit").unwrap();
    let line = cx.debug_bounds("inspection-status").unwrap();
    assert!(retry.top() >= line.top() && retry.bottom() <= line.bottom());
    cx.simulate_mouse_move(board.unwrap().center(), None, Modifiers::none());
    settle(cx);
    assert!(cx.debug_bounds("hover-readout").is_some());
    assert_eq!(cx.debug_bounds("retry-limit"), Some(retry));
    click("retry-limit", cx);
    let second = app.read_with(cx, |app, _| {
        assert_eq!(app.config.ga.max_epochs, 10);
        let original = app.runs.get(first).unwrap();
        assert_eq!(original.config.ga.max_epochs, 1);
        assert_eq!(app.config.seed, original.config.seed);
        app.shown_entry.unwrap()
    });
    app.update(cx, |app, cx| {
        app.pick_run(Slot::A, first, cx);
        app.chart_view.shown_runs = [false; 2];
    });
    click("hide-controls", cx);
    click("hide-charts", cx);
    click("focus-mode", cx);
    click("compare-result", cx);
    assert!(cx.debug_bounds("controls-panel").is_some());
    assert!(cx.debug_bounds("charts-panel").is_some());
    app.read_with(cx, |app, _| {
        assert_eq!(app.side_tab, SideTab::History);
        assert_eq!(app.chart_tab, ChartTab::Compare);
        assert_eq!(
            app.runs.pair().unwrap().map(|entry| entry.id),
            [first, second]
        );
        assert_eq!(app.chart_view.shown_runs, [true; 2]);
        assert!(!app.focus_mode);
    });
    assert!(cx.debug_bounds("run-result").is_none());
    app.update(cx, NQueensApp::run);
    cx.run_until_parked();
    click("dismiss-result", cx);
    assert!(cx.debug_bounds("run-result").is_none());
    app.read_with(cx, |app, _| {
        assert!(app.can_replay());
        assert_eq!(app.runs.len(), 3);
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn inspector_fits_narrow_compact_and_wide_boards_without_moving_on_selection(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    app.update(cx, NQueensApp::step);
    let mut previous_width = px(0.0);
    for (width, height) in [(1160.0, 500.0), (1160.0, 740.0), (1400.0, 1200.0)] {
        cx.simulate_resize(gpui::size(px(width), px(height)));
        settle(cx);
        let bar = cx.debug_bounds("inspection-toolbar").unwrap();
        let status = cx.debug_bounds("inspection-status").unwrap();
        let board = app.read_with(cx, |app, _| app.board_bounds.get().unwrap());
        assert!(status.top() >= bar.bottom() && bar.top() >= board.bottom());
        let mut right = bar.left();
        for name in [
            "all-conflicts",
            "show-threats",
            "previous-conflict",
            "next-conflict",
            "zoom-out",
            "zoom-level",
            "zoom-in",
            "fit-board",
        ] {
            let bounds = cx.debug_bounds(name).expect(name);
            assert!(
                bounds.left() >= right && bounds.right() <= bar.right(),
                "{name}: {bounds:?} in {bar:?}"
            );
            assert_eq!(bounds.center().y, bar.center().y, "{name}");
            right = bounds.right();
        }
        let lines = cx.debug_bounds("all-conflicts").unwrap();
        assert!(lines.size.width > previous_width);
        previous_width = lines.size.width;
        app.update(cx, |app, cx| {
            app.overlays.threats = true;
            app.select_attacked_queen(true, cx);
        });
        settle(cx);
        assert!(cx.debug_bounds("first-attacker").is_some());
        assert!(cx.debug_bounds("threat-key").is_some());
        cx.simulate_mouse_move(board.center(), None, Modifiers::none());
        settle(cx);
        assert!(cx.debug_bounds("hover-readout").is_some());
        assert_eq!(cx.debug_bounds("inspection-status"), Some(status));
        assert_eq!(cx.debug_bounds("inspection-toolbar"), Some(bar));
        assert_eq!(
            app.read_with(cx, |app, _| app.board_bounds.get()),
            Some(board)
        );
        app.update(cx, |app, cx| {
            app.selected_queen = None;
            app.overlays.threats = false;
            cx.notify();
        });
    }
}

#[cfg(debug_assertions)]
#[gpui::test]
fn inspector_counts_distinct_attacked_queens_and_disables_navigation_without_targets(
    cx: &mut TestAppContext,
) {
    use n_queens_problem::ga::chromosome::Chromosome;

    cx.update(|cx| cx.set_reduce_motion(true));
    let (app, cx) = cx.add_window_view(|window, cx| {
        let saved = Saved {
            run: SavedConfig::from(&RunConfig::new(Solver::Ga, 4, 42)),
            ..Saved::default()
        };
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    cx.simulate_resize(gpui::size(px(1220.0), px(920.0)));
    settle(cx);
    let navigate = |name, cx: &mut VisualTestContext| {
        let position = cx.debug_bounds(name).expect(name).center();
        cx.simulate_click(position, Modifiers::none());
        settle(cx);
        app.read_with(cx, |app, _| app.selected_queen)
    };
    assert!(cx.debug_bounds("no-board").is_some());
    assert_eq!(navigate("next-conflict", cx), None);
    app.update(cx, NQueensApp::step);
    cx.run_until_parked();
    let position = |rows, cx: &mut VisualTestContext| {
        app.update(cx, |app, cx| {
            Rc::make_mut(app.progress.as_mut().unwrap()).board = Chromosome::new(rows);
            app.selected_queen = None;
            cx.notify();
        });
        settle(cx);
    };
    // Six attacking pairs, but only four queens.
    position(vec![0, 1, 2, 3], cx);
    assert!(cx.debug_bounds("attacked-4").is_some());
    assert_eq!(navigate("previous-conflict", cx), Some(3));
    assert_eq!(navigate("next-conflict", cx), Some(0));
    position(vec![1, 3, 0, 2], cx);
    assert!(cx.debug_bounds("attacked-0").is_some());
    assert_eq!(navigate("previous-conflict", cx), None);
    assert_eq!(navigate("next-conflict", cx), None);
}

#[cfg(debug_assertions)]
#[gpui::test]
fn inspect_and_zoom_using_the_board_controls(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(key_bindings(CommandKey::Command)));
    let (app, cx) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    cx.simulate_resize(gpui::size(px(1160.0), px(700.0)));
    cx.run_until_parked();
    let click = |name, cx: &mut VisualTestContext| {
        let bounds = cx.debug_bounds(name).expect(name);
        cx.simulate_click(bounds.center(), Modifiers::none());
        cx.run_until_parked();
    };
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    let board = app.read_with(cx, |app, _| app.board_bounds.get().unwrap());
    cx.simulate_mouse_move(
        board.origin + point(px(2.0), px(2.0)),
        None,
        Modifiers::none(),
    );
    assert_eq!(app.read_with(cx, |app, _| app.hovered_square), Some((0, 0)));
    click("next-conflict", cx);
    click("zoom-in", cx);
    app.read_with(cx, |app, _| {
        let col = app.selected_queen.unwrap();
        assert!(app.progress.as_ref().unwrap().board.get_conflicts()[col] > 0);
        let view = app.viewport();
        assert!(!view.is_full());
        assert_eq!(
            view,
            view.centered_on(col, usize::from(app.positions()[col]))
        );
        assert_eq!(app.board_bounds.get(), Some(board));
    });
    let attacker = app.read_with(cx, |app, _| {
        crate::gui::board::attackers(app.positions(), app.selected_queen.unwrap())[0]
    });
    click("first-attacker", cx);
    app.read_with(cx, |app, _| {
        assert_eq!(app.selected_queen, Some(attacker));
        let view = app.viewport();
        assert_eq!(
            view,
            view.centered_on(attacker, usize::from(app.positions()[attacker]))
        );
    });
    click("all-conflicts", cx);
    assert!(app.read_with(cx, |app, _| app.overlays.all_conflicts));
    click("show-threats", cx);
    assert!(app.read_with(cx, |app, _| app.overlays.threats
        && app.overlays.all_conflicts));
    click("all-conflicts", cx);
    assert!(app.read_with(cx, |app, _| app.overlays.threats
        && !app.overlays.all_conflicts));
    click("zoom-level", cx);
    assert!(app.read_with(cx, |app, _| app.viewport().is_full()
        && app.selected_queen == Some(attacker)));
    click("zoom-in", cx);
    click("zoom-out", cx);
    assert!(app.read_with(cx, |app, _| app.viewport().is_full()));
    cx.simulate_keystrokes("cmd-= cmd-=");
    assert!(!app.read_with(cx, |app, _| app.can_zoom_in()));
    click("fit-board", cx);
    assert!(app.read_with(cx, |app, _| app.viewport().is_full()));
    cx.simulate_keystrokes("cmd-= cmd--");
    assert!(app.read_with(cx, |app, _| app.viewport().is_full()));
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert!(app.read_with(cx, |app, _| app.can_replay()));
    cx.simulate_keystrokes("shift-r");
    cx.run_until_parked();
    assert!(app.read_with(cx, |app, _| app.replay.is_some()));
    cx.simulate_keystrokes("escape");
    click("replay", cx);
    assert!(app.read_with(cx, |app, _| app.replay.is_some()));
}

#[gpui::test]
fn the_inspector_follows_a_visible_queen_but_respects_panning(cx: &mut TestAppContext) {
    use n_queens_problem::ga::chromosome::Chromosome;

    let app = new_app(cx, Solver::Ga, TEST_SIZE);
    app.update(cx, NQueensApp::step);
    cx.run_until_parked();
    app.update(cx, |app, cx| {
        let mut next = app.progress.as_deref().unwrap().clone();
        let mut positions = (0..TEST_SIZE).collect::<Vec<_>>();
        next.board = Chromosome::new(positions.clone());
        app.update_board(Rc::new(next.clone()));
        app.click_square((0, 0), cx);
        app.zoom_board(true, cx);
        let start = app.viewport();
        assert!(start.contains_square(0, 0));
        positions.reverse();
        next.board = Chromosome::new(positions.clone());
        app.update_board(Rc::new(next.clone()));
        assert!(
            app.viewport()
                .contains_square(0, usize::from(TEST_SIZE - 1))
        );

        app.set_viewport(start);
        positions.swap(0, 1);
        next.board = Chromosome::new(positions);
        app.update_board(Rc::new(next));
        assert_eq!(app.viewport(), start);
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn the_board_palette_can_change_while_inspecting_a_run(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(key_bindings(CommandKey::Command)));
    let (app, cx) = cx.add_window_view(|window, cx| {
        let saved = Saved {
            board_theme: "unknown".into(),
            ..Saved::default()
        };
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    cx.simulate_resize(gpui::size(px(1220.0), px(920.0)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    cx.simulate_keystrokes("a cmd-=");
    // Let the selection finish fading in before waiting for a quiet frame.
    cx.executor().advance_clock(Duration::from_millis(200));
    let (progress, selected, viewport) = app.read_with(cx, |app, _| {
        assert_eq!(app.board_theme, BoardTheme::Walnut);
        assert!(app.is_paused());
        (
            app.progress.clone().unwrap(),
            app.selected_queen,
            app.viewport(),
        )
    });
    settle(cx);
    let toggle = cx.debug_bounds("appearance").unwrap();
    cx.simulate_click(toggle.center(), Modifiers::none());
    cx.simulate_keystrokes("down right enter");
    app.read_with(cx, |app, _| {
        assert_eq!(app.board_theme, BoardTheme::Sage);
        assert_eq!(app.theme_choice, ThemeChoice::System);
        assert!(Rc::ptr_eq(&progress, app.progress.as_ref().unwrap()));
        assert_eq!(selected, app.selected_queen);
        assert_eq!(viewport, app.viewport());
    });
    cx.simulate_click(toggle.center(), Modifiers::none());
    cx.simulate_keystrokes("down escape");
    assert_eq!(
        app.read_with(cx, |app, _| app.board_theme),
        BoardTheme::Sage
    );
    let original = app.read_with(cx, |app, _| app.board_bounds.get().unwrap());
    for id in [
        "dropdown-row-8",
        "dropdown-row-11",
        "dropdown-row-12",
        "dropdown-row-13",
        "dropdown-row-14",
    ] {
        cx.simulate_click(toggle.center(), Modifiers::none());
        settle(cx);
        let item = cx.debug_bounds(id).expect(id);
        cx.simulate_click(item.center(), Modifiers::none());
        settle(cx);
    }
    app.read_with(cx, |app, _| {
        assert_eq!(app.board_theme, BoardTheme::Midnight);
        assert_eq!(
            app.saved().board_options,
            BoardOptions {
                style: crate::gui::theme::QueenStyle::Outline,
                coordinates: false,
                guides: true,
                badges: false,
            }
        );
        assert!(app.board_bounds.get().unwrap().size.width > original.size.width);
        assert_eq!(app.theme_choice, ThemeChoice::System);
        assert_eq!(selected, app.selected_queen);
        assert_eq!(viewport, app.viewport());
        assert!(Rc::ptr_eq(&progress, app.progress.as_ref().unwrap()));
    });
    cx.dispatch_action(super::keys::actions::BoardSlate);
    app.read_with(cx, |app, _| {
        assert_eq!(app.board_theme, BoardTheme::Slate);
        assert_eq!(app.saved().board_theme, "slate");
        assert!(Rc::ptr_eq(&progress, app.progress.as_ref().unwrap()));
    });
}

#[gpui::test]
fn board_effects_respect_playback_speed_zoom_and_reduced_motion(cx: &mut TestAppContext) {
    use n_queens_problem::ga::chromosome::Chromosome;

    let app = new_app(cx, Solver::Ga, TEST_SIZE);
    app.update(cx, NQueensApp::step);
    cx.run_until_parked();
    app.update(cx, |app, cx| {
        let now = cx.background_executor().now();
        let mut next = app.progress.as_deref().unwrap().clone();
        next.board = Chromosome::new((0..TEST_SIZE).collect());
        let bounds = |width| Bounds::new(point(px(0.0), px(0.0)), gpui::size(px(width), px(width)));
        app.board_bounds.set(Some(bounds(360.0)));
        app.animate_report(&next, cx);
        assert!(!app.board_motion.frame(now).active());

        app.zoom_board(true, cx);
        app.animate_report(&next, cx);
        assert!(app.board_motion.frame(now).slide.is_some(), "manual step");
        app.select_speed(Speed::Fast, cx);
        assert!(!app.board_motion.frame(now).active());
        app.run(cx);
        for speed in [Speed::Max, Speed::Fast, Speed::Medium, Speed::Slow] {
            app.select_speed(speed, cx);
            app.animate_report(&next, cx);
            assert_eq!(
                app.board_motion.frame(now).slide.is_some(),
                speed == Speed::Slow
            );
        }
        app.reset(cx);
        assert!(!app.board_motion.frame(now).active());
    });
    cx.update(|cx| cx.set_reduce_motion(true));
    app.update(cx, |app, cx| {
        app.config.size = 12;
        app.speed = Speed::Max;
        app.run(cx);
    });
    cx.run_until_parked();
    assert_eq!(status(&app, cx), "Solved");
    app.update(cx, |app, cx| {
        assert!(
            !app.board_motion
                .frame(cx.background_executor().now())
                .active()
        );
    });
}

#[gpui::test]
fn timeline_matches_every_step_even_when_the_driver_batches_them(cx: &mut TestAppContext) {
    for solver in Solver::ALL {
        let app = new_app(cx, solver, TEST_SIZE);
        app.update(cx, NQueensApp::run);
        cx.run_until_parked();
        app.update(cx, |app, cx| {
            let finished = app.progress.clone().unwrap();
            let original = app.history.to_vec();
            let mut reference = n_queens_problem::run::Run::start(app.config).unwrap();
            assert!(original.len() > 1);
            for sample in &original {
                app.inspect_sample(Some(*sample), cx);
                assert!(
                    !app.timeline.loading(),
                    "snapshot missing at {}",
                    sample.iteration
                );
                assert_eq!(app.displayed_iteration(), Some(sample.iteration));
                assert_eq!(app.positions(), reference.progress().board.get_positions());
                assert_eq!(app.has_conflicts(), sample.best_conflicts != 0);
                assert!(Rc::ptr_eq(app.progress.as_ref().unwrap(), &finished));
                reference.step();
            }
            app.inspect_sample(None, cx);
            assert!(Rc::ptr_eq(app.displayed().unwrap(), &finished));
            assert_eq!(app.history[..], original);
            assert!(app.can_export() && app.can_replay());
            assert_eq!(app.runs.len(), 1);
        });
    }
}

#[gpui::test]
fn timeline_reconstructs_saved_boards_without_replacing_the_result(cx: &mut TestAppContext) {
    for solver in Solver::ALL {
        let app = new_app(cx, solver, TEST_SIZE);
        app.update(cx, NQueensApp::run);
        cx.run_until_parked();
        let finished = app.update(cx, |app, cx| {
            let id = app.shown_entry.unwrap();
            app.runs = RunHistory::from_saved(app.runs.to_saved(), MIN_BOARD_SIZE..=MAX_BOARD_SIZE);
            app.show_entry(id, cx);
            let start = app.history[0];
            app.timeline.pin = Some(start);
            app.inspect_sample(Some(start), cx);
            assert!(app.timeline.loading());
            app.progress.clone().unwrap()
        });
        cx.run_until_parked();
        app.update(cx, |app, cx| {
            let start = n_queens_problem::run::Run::start(app.config).unwrap();
            assert_eq!(app.positions(), start.progress().board.get_positions());
            assert_eq!(app.status(&Theme::LIGHT).0, "Solved");
            assert_eq!(
                app.iteration_label(),
                if solver == Solver::Ga {
                    "Pinned epoch"
                } else {
                    "Pinned pass"
                }
            );
            assert!(app.has_conflicts());
            app.select_attacked_queen(true, cx);
            assert!(app.selected_queen.is_some());
            app.escape(cx);
            assert!(Rc::ptr_eq(app.displayed().unwrap(), &finished));
            assert_eq!(app.runs.len(), 1);
            app.show_entry(app.shown_entry.unwrap(), cx);
            app.inspect_sample(Some(app.history[0]), cx);
            app.reset(cx);
        });
        cx.run_until_parked();
        app.read_with(cx, |app, _| {
            assert!(app.displayed().is_none());
            assert!(!app.timeline.inspecting());
        });
    }
}

#[cfg(debug_assertions)]
#[gpui::test]
fn hover_drag_pin_and_return_to_the_latest_board(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(key_bindings(CommandKey::Command)));
    let (app, cx) = cx.add_window_view(|window, cx| {
        let saved = Saved {
            speed: "max".into(),
            ..Saved::default()
        };
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    cx.simulate_resize(gpui::size(px(1220.0), px(920.0)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    let (plot, last, outside) = app.read_with(cx, |app, _| {
        (
            app.plot_bounds.get().unwrap(),
            app.history.last().unwrap().iteration,
            app.board_bounds.get().unwrap().center(),
        )
    });
    assert!(last > 8);
    let start = point(plot.left() + px(1.0), plot.center().y);
    let none = Modifiers::none();
    cx.simulate_mouse_move(start, None, none);
    app.read_with(cx, |app, _| {
        assert_eq!(app.displayed_iteration(), Some(0));
        assert_eq!(app.status(&Theme::DARK).0, "Solved");
        assert_eq!(app.iteration_label(), "Preview epoch");
        assert!(app.has_conflicts());
    });
    cx.simulate_mouse_move(outside, None, none);
    assert_eq!(
        app.read_with(cx, |app, _| app.displayed_iteration()),
        Some(last)
    );
    cx.simulate_mouse_down(start, MouseButton::Left, none);
    cx.simulate_mouse_move(plot.center(), MouseButton::Left, none);
    cx.simulate_mouse_up(plot.center(), MouseButton::Left, none);
    cx.simulate_mouse_move(outside, None, none);
    let pinned = app.read_with(cx, |app, _| {
        assert_eq!(app.status(&Theme::DARK).0, "Solved");
        assert_eq!(app.iteration_label(), "Pinned epoch");
        app.displayed_iteration().unwrap()
    });
    assert!(pinned.abs_diff(last / 2) <= 1);
    cx.simulate_mouse_move(start, None, none);
    assert_eq!(
        app.read_with(cx, |app, _| app.displayed_iteration()),
        Some(0)
    );
    cx.simulate_mouse_move(outside, None, none);
    assert_eq!(
        app.read_with(cx, |app, _| app.displayed_iteration()),
        Some(pinned)
    );
    cx.simulate_keystrokes("escape");
    assert_eq!(
        app.read_with(cx, |app, _| app.displayed_iteration()),
        Some(last)
    );
    cx.simulate_click(start, none);
    cx.run_until_parked();
    for (name, expected) in [("timeline-next", 1), ("timeline-prev", 0)] {
        let button = cx.debug_bounds(name).unwrap();
        cx.simulate_click(button.center(), none);
        cx.run_until_parked();
        assert_eq!(
            app.read_with(cx, |app, _| app.displayed_iteration()),
            Some(expected)
        );
    }
    let latest = cx.debug_bounds("timeline-latest").unwrap();
    cx.simulate_click(latest.center(), none);
    assert!(!app.read_with(cx, |app, _| app.timeline.inspecting()));
}

#[gpui::test]
fn timeline_inspection_leaves_the_live_run_and_replay_intact(cx: &mut TestAppContext) {
    let app = new_app(cx, Solver::Ga, TEST_SIZE);
    app.update(cx, |app, cx| {
        app.speed = Speed::Slow;
        app.run(cx);
    });
    cx.run_until_parked();
    app.update(cx, |app, cx| {
        let start = app.history[0];
        app.timeline.pin = Some(start);
        app.inspect_sample(Some(start), cx);
        assert_eq!(app.status(&Theme::DARK).0, "Running");
        assert_eq!(app.iteration_label(), "Pinned epoch");
        assert_eq!(app.displayed_iteration(), Some(0));
        app.select_speed(Speed::Max, cx);
    });
    cx.executor().advance_clock(PACE_TICK);
    cx.run_until_parked();
    let result = app.update(cx, |app, cx| {
        assert!(app.is_idle());
        assert_eq!(app.status(&Theme::DARK).0, "Solved");
        assert_eq!(app.iteration_label(), "Pinned epoch");
        assert_eq!(app.displayed_iteration(), Some(0));
        assert!(app.has_conflicts());
        assert_eq!(app.runs.len(), 1);
        let result = app.progress.clone().unwrap();
        assert_eq!(result.stop_reason, Some(StopReason::Solved));
        app.replay(cx);
        assert!(!app.timeline.inspecting());
        result
    });
    cx.run_until_parked();
    app.update(cx, |app, cx| {
        app.inspect_sample(Some(app.history[0]), cx);
        app.escape(cx);
        assert!(app.replay.is_some());
        assert!(app.is_playing());
        app.stop(cx);
        assert!(Rc::ptr_eq(app.displayed().unwrap(), &result));
        assert_eq!(app.runs.len(), 1);
    });
}

#[gpui::test]
fn zoomed_chart_drag_pans_and_shift_drag_pins(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|window, cx| {
        let saved = Saved {
            speed: "max".into(),
            ..Saved::default()
        };
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    cx.simulate_resize(gpui::size(px(1220.0), px(920.0)));
    app.update(cx, NQueensApp::run);
    cx.run_until_parked();
    let span = Span {
        start: 5.0,
        end: 15.0,
    };
    let plot = app.update(cx, |app, cx| {
        app.chart_span = Some(span);
        cx.notify();
        app.plot_bounds.get().unwrap()
    });
    let drag = |cx: &mut VisualTestContext, modifiers| {
        let start = plot.center();
        let end = start - point(px(40.), px(0.));
        cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
        cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
    };
    drag(cx, Modifiers::none());
    let panned = app.read_with(cx, |app, _| {
        assert!(app.timeline.pin.is_none());
        let next = app.chart_span.unwrap();
        assert!(next.start > span.start);
        next
    });
    drag(
        cx,
        Modifiers {
            shift: true,
            ..Modifiers::none()
        },
    );
    app.read_with(cx, |app, _| {
        assert!(app.timeline.pinned());
        assert_eq!(app.chart_span, Some(panned));
    });
}
