use gpui::{ClipboardItem, TestAppContext};

use super::*;
use crate::gui::{app::key_bindings, command_key::CommandKey, store::Saved};

fn saved_preset(name: &str, config: RunConfig) -> SavedPreset {
    SavedPreset {
        name: name.to_owned(),
        config: SavedConfig::from(&config),
    }
}

#[test]
fn invalid_names_do_not_hide_valid_presets_or_replace_an_earlier_one() {
    let demo = Preset::Demo.config(1);
    let other = Preset::LargeBoard.config(2);
    let saved = [
        saved_preset("  Étude  ", demo),
        saved_preset("ÉTUDE", other),
        saved_preset("custom", other),
        saved_preset("  ", other),
        saved_preset("a\nb", other),
        saved_preset("quick demo", other),
        saved_preset(&"a".repeat(MAX_NAME + 1), other),
        saved_preset("Second", other),
    ];
    let presets = CustomPresets::from_saved(&saved);
    assert_eq!(
        presets.saved(),
        [saved_preset("Étude", demo), saved_preset("Second", other)]
    );
    assert_eq!(presets.name_error("étude", Some(0)), None);
    assert!(presets.name_error("étude", Some(1)).is_some());
}

#[gpui::test]
fn the_name_field_edits_text_without_triggering_shortcuts(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(key_bindings(CommandKey::Command)));
    let (app, view) = cx.add_window_view(|window, cx| {
        NQueensApp::new_in_window(window, cx, None, &Saved::default())
    });
    view.run_until_parked();
    let original = app.read_with(view, |app, _| app.config);
    view.update(|window, cx| app.update(cx, |app, cx| app.name_preset(None, window, cx)));
    view.run_until_parked();
    view.simulate_keystrokes("space enter");
    view.write_to_clipboard(ClipboardItem::new_string("Recommended".to_owned()));
    view.simulate_keystrokes("cmd-a cmd-v enter");
    view.write_to_clipboard(ClipboardItem::new_string("é".repeat(MAX_NAME + 1)));
    view.simulate_keystrokes("cmd-a cmd-v enter");
    app.read_with(view, |app, _| {
        assert!(app.custom_presets.dialog_open());
        assert!(app.custom_presets.items.is_empty());
        assert!(app.is_idle());
    });
    view.write_to_clipboard(ClipboardItem::new_string(" Étude ".to_owned()));
    view.simulate_keystrokes("cmd-a cmd-v f m n 1 4 left backspace g enter");
    app.read_with(view, |app, _| {
        assert!(!app.focus_mode);
        assert_eq!(app.config, original);
        assert_eq!(
            app.custom_presets.saved(),
            [saved_preset("Étude fmng4", original)]
        );
        assert_eq!(app.matching_preset_row(), Some(Preset::ALL.len()));
    });
    view.simulate_keystrokes("up");
    assert_eq!(
        app.read_with(view, |app, _| app.config.size),
        original.size + 1
    );
}

#[cfg(debug_assertions)]
#[gpui::test]
fn save_apply_rename_and_confirm_delete_at_minimum_size(cx: &mut TestAppContext) {
    use gpui::{Modifiers, VisualTestContext, size};
    use n_queens_problem::Solver;

    cx.update(|cx| cx.bind_keys(key_bindings(CommandKey::Command)));
    let mut original = Preset::Hybrid.config(51);
    original.solver = Solver::MinConflicts;
    original.size = 93;
    original.max_passes = 77;
    let (app, view) = cx.add_window_view(move |window, cx| {
        let saved = Saved {
            run: SavedConfig::from(&original),
            ..Saved::default()
        };
        NQueensApp::new_in_window(window, cx, None, &saved)
    });
    view.simulate_resize(size(px(1160.0), px(700.0)));
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let click = |name, view: &mut VisualTestContext| {
        let bounds = view.debug_bounds(name).expect(name);
        view.simulate_click(bounds.center(), Modifiers::none());
        view.run_until_parked();
    };
    click("Save preset", view);
    view.simulate_keystrokes("r u n");
    click("Confirm preset", view);
    let saved = app.read_with(view, |app, _| app.saved());
    let (app, view) =
        cx.add_window_view(move |window, cx| NQueensApp::new_in_window(window, cx, None, &saved));
    view.simulate_resize(size(px(1160.0), px(700.0)));
    view.update(|window, _| window.activate_window());
    app.update(view, |app, cx| {
        app.update_config(|config| *config = Preset::HugeBoard.config(u64::MAX), cx);
    });
    view.run_until_parked();
    click("Preset picker", view);
    click("Manage preset 0", view);
    click("Rename preset 0", view);
    view.simulate_keystrokes("r e p a i r enter");
    app.read_with(view, |app, _| {
        assert_eq!(app.config, Preset::HugeBoard.config(u64::MAX));
        assert_eq!(
            app.saved().custom_presets,
            [saved_preset("repair", original)]
        );
    });
    click("Preset picker", view);
    view.simulate_keystrokes("down enter");
    let applied = RunConfig {
        seed: u64::MAX,
        ..original
    };
    assert_eq!(app.read_with(view, |app, _| app.config), applied);
    click("Preset picker", view);
    view.simulate_keystrokes("right escape right down enter");
    view.run_until_parked();
    assert!(view.debug_bounds("Confirm preset").is_some());
    view.simulate_keystrokes("enter escape");
    app.read_with(view, |app, _| {
        assert!(!app.custom_presets.dialog_open());
        assert_eq!(
            app.saved().custom_presets,
            [saved_preset("repair", original)]
        );
    });
    click("Preset picker", view);
    click("Manage preset 0", view);
    click("Delete preset 0", view);
    click("Confirm preset", view);
    app.read_with(view, |app, _| {
        assert_eq!(app.saved().custom_presets, []);
        assert_eq!(app.config, applied);
        assert_eq!(app.matching_preset_row(), None);
    });
}
