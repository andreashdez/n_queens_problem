//! The preset picker: a button showing the preset the settings match, and the list
//! it drops down, floating over the panel. The list takes ↑ ↓ to move its highlight,
//! Enter or Space to apply the highlighted preset, and Esc to close; a click outside
//! closes it too, since it takes the window's focus back from the list.

use gpui::{
    Anchor, Context, Div, MouseButton, Window, anchored, deferred, div, point, prelude::*, px, rgb,
};

use super::{
    LOCKED_TIP, NQueensApp,
    keys::{
        PRESET_LIST_CONTEXT,
        actions::{ClosePresets, NextPreset, PickPreset, PreviousPreset},
    },
    side::setting_row,
};
use crate::gui::{
    presets::Preset,
    theme::Theme,
    widgets::{button, tip},
};

/// The width of the check mark column, so the labels line up.
const CHECK_WIDTH: f32 = 16.0;

impl NQueensApp {
    /// Opens the preset list with the matching preset highlighted, or closes it.
    pub(super) fn toggle_presets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preset_list.is_some() {
            self.close_presets(window, cx);
            return;
        }
        let matching = Preset::matching(&self.config)
            .and_then(|matching| Preset::ALL.iter().position(|preset| *preset == matching));
        self.preset_list = Some(matching.unwrap_or(0));
        self.preset_focus.focus(window, cx);
        cx.notify();
    }

    /// Closes the preset list, handing the keys back to the window's shortcuts.
    fn close_presets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preset_list = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// Closes the list when it loses focus, as to a click elsewhere in the window.
    pub(super) fn presets_blurred(&mut self, cx: &mut Context<Self>) {
        if self.preset_list.take().is_some() {
            cx.notify();
        }
    }

    /// Moves the highlight by `step` rows, stopping at the first and last.
    fn move_preset_highlight(&mut self, step: isize, cx: &mut Context<Self>) {
        if let Some(highlight) = &mut self.preset_list {
            *highlight = highlight
                .saturating_add_signed(step)
                .min(Preset::ALL.len() - 1);
            cx.notify();
        }
    }

    fn pick_preset(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.close_presets(window, cx);
        self.apply_preset(Preset::ALL[index], cx);
    }

    /// The preset the settings match, or Custom, on a button that drops down the list
    /// of presets while open. Picking one fills in its settings and closes the list.
    pub(super) fn render_preset_picker(
        &self,
        matching: Option<Preset>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let idle = self.is_idle();
        let highlight = self.preset_list.filter(|_| idle);
        let current = matching.map_or("Custom", Preset::label);
        let toggle = button(
            theme,
            "preset-picker",
            format!("{current} {}", if highlight.is_some() { "▴" } else { "▾" }),
            idle,
        )
        .relative()
        .px_2()
        .py_0()
        .text_sm()
        // The open list would sit under the tooltip.
        .when(highlight.is_none(), |button| {
            button.tooltip(tip(
                theme,
                if idle {
                    "Pick a preset: it sets the solver, size, and every setting, and keeps the seed"
                } else {
                    LOCKED_TIP
                },
            ))
        })
        .when(idle, |button| {
            // On press, not click: the window would otherwise take focus from an open
            // list first, closing it, and the click would open it again.
            button.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.toggle_presets(window, cx);
                }),
            )
        })
        .when_some(highlight, |button, highlight| {
            // A zero-size point at the button's bottom right corner, where the list hangs.
            button.child(
                div().absolute().bottom_0().right_0().child(
                    deferred(
                        anchored()
                            .anchor(Anchor::TopRight)
                            .offset(point(px(0.0), px(4.0)))
                            .snap_to_window_with_margin(px(8.0))
                            .child(self.render_preset_list(matching, highlight, theme, cx)),
                    )
                    .priority(1),
                ),
            )
        });

        div()
            .pt_1()
            .child(setting_row(theme, "Preset").child(toggle))
    }

    /// The open list: a check mark beside the matching preset, and the highlighted
    /// row in the accent color.
    fn render_preset_list(
        &self,
        matching: Option<Preset>,
        highlight: usize,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let rows = Preset::ALL.iter().enumerate().map(|(index, preset)| {
            let highlighted = index == highlight;
            div()
                .id(("preset", index))
                .flex()
                .items_center()
                .px_2()
                .py_1()
                .rounded_sm()
                .cursor_pointer()
                .when(highlighted, |row| {
                    row.bg(rgb(theme.accent)).text_color(rgb(theme.on_accent))
                })
                .child(
                    div()
                        .w(px(CHECK_WIDTH))
                        .child(if matching == Some(*preset) { "✓" } else { "" }),
                )
                .child(preset.label())
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if this.preset_list.is_some_and(|highlight| highlight != index) {
                        this.preset_list = Some(index);
                        cx.notify();
                    }
                }))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.pick_preset(index, window, cx)),
                )
        });

        div()
            .id("preset-list")
            .track_focus(&self.preset_focus)
            .key_context(PRESET_LIST_CONTEXT)
            .on_action(cx.listener(|this, _: &PreviousPreset, _, cx| {
                this.move_preset_highlight(-1, cx);
            }))
            .on_action(cx.listener(|this, _: &NextPreset, _, cx| {
                this.move_preset_highlight(1, cx);
            }))
            .on_action(cx.listener(|this, _: &PickPreset, window, cx| {
                if let Some(highlight) = this.preset_list {
                    this.pick_preset(highlight, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ClosePresets, window, cx| {
                this.close_presets(window, cx);
            }))
            // Presses on the list stay with it, instead of reaching the window behind.
            .occlude()
            .flex()
            .flex_col()
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(theme.button))
            .bg(rgb(theme.panel))
            .shadow_lg()
            .text_sm()
            .text_color(rgb(theme.text))
            .children(rows)
    }
}
