//! The side panel: presets, the solver, board size, seed, and solver settings; the
//! run history; or batch runs.

use gpui::{Context, Div, Stateful, div, prelude::*, px, rgb};

use super::{
    LOCKED_TIP, NQueensApp, Panel, SideTab,
    panels::HEADER_HEIGHT,
    toolbar::{button_base, icons, tool_button},
};
use crate::gui::{
    hints::Hinted,
    theme::Theme,
    widgets::{scroll_indicator, scroll_to_focus},
};

impl NQueensApp {
    pub(super) fn render_side_panel(
        &self,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let labeled = width >= 440.0;
        let action = self
            .render_side_action(labeled, theme, cx)
            // An icon alone is square, but gives way first if the font is wide.
            .when(!labeled, |action| {
                action.w(px(HEADER_HEIGHT)).min_w(px(0.0)).flex_shrink_1()
            });
        let panel = div()
            .debug_selector(|| "controls-panel".to_owned())
            .flex_shrink_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap_1()
            .p_4()
            .rounded_lg()
            .bg(rgb(theme.panel))
            .child(Self::panel_header(
                Panel::Controls,
                self.render_side_tabs(theme, cx),
                action,
                theme,
                cx,
            ))
            .when(
                self.side_tab == SideTab::History && !self.runs.is_empty(),
                |panel| panel.child(self.comparison_strip(width, theme, cx)),
            );

        // Batch has a separate scroll position and a pinned execution bar.
        if self.side_tab == SideTab::Batch {
            return self.render_batch(panel, width, theme, cx);
        }
        let body = div()
            .id("side-panel")
            .track_scroll(&self.side_scroll)
            .on_action(scroll_to_focus(self.side_scroll.clone(), px(0.0)))
            .overflow_y_scroll()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap_1();
        let body = if self.side_tab == SideTab::Settings {
            self.render_settings(body, width, theme, cx)
        } else {
            self.render_history(body, width, theme, cx)
        };
        panel.child(
            div()
                .relative()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .child(body)
                .child(scroll_indicator(self.side_scroll.clone(), theme)),
        )
    }

    /// The button beside the tabs: Defaults for the settings, Clear otherwise.
    fn render_side_action(
        &self,
        show_label: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        match self.side_tab {
            SideTab::Settings if !self.is_idle() => {
                button_base(theme, "settings-locked", "Settings locked", false)
                    .text_color(rgb(theme.muted_text))
                    .child(icons::LOCK.paint(theme.muted_text))
                    .when(show_label, |action| action.child("Locked"))
                    .hint(theme, LOCKED_TIP)
            }
            SideTab::Settings => {
                let enabled = !self.has_default_settings();
                let color = if enabled {
                    theme.text
                } else {
                    theme.disabled_text
                };
                button_base(theme, "defaults", "Restore default settings", enabled)
                    .text_color(rgb(color))
                    .child(icons::RESET.paint(color))
                    .when(show_label, |action| action.child("Defaults"))
                    .hint(
                        theme,
                        if enabled {
                            "Restore the library defaults, keeping the solver, size, and seed"
                        } else {
                            "The settings are the library defaults"
                        },
                    )
                    .when(enabled, |button| {
                        button
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(theme.button_hover)))
                            .active(move |style| style.bg(rgb(theme.button_active)))
                            .on_click(
                                cx.listener(|this, _, _, cx| this.restore_default_settings(cx)),
                            )
                    })
            }
            SideTab::History => {
                let can_clear = !self.runs.is_empty();
                let name = "Clear history";
                tool_button(theme, "clear-history", name, icons::TRASH, can_clear, false)
                    .when(show_label, |action| action.child("Clear"))
                    .hint(
                        theme,
                        if can_clear {
                            "Clear all saved runs…"
                        } else {
                            "No runs yet"
                        },
                    )
                    .when(can_clear, |button| {
                        button.on_click(cx.listener(|this, _, window, cx| {
                            this.confirm_history_removal(None, window, cx);
                        }))
                    })
            }
            SideTab::Batch => {
                let can_clear = self.batch.can_clear();
                let name = "Clear batch results";
                tool_button(theme, "clear-batch", name, icons::TRASH, can_clear, false)
                    .when(show_label, |action| action.child("Clear"))
                    .hint(
                        theme,
                        if can_clear {
                            "Clear the batch's results…"
                        } else if self.batch.is_running() {
                            "Wait for the batch to finish, or cancel it"
                        } else {
                            "No batch yet"
                        },
                    )
                    .when(can_clear, |button| {
                        button.on_click(
                            cx.listener(|this, _, window, cx| this.confirm_clear_batch(window, cx)),
                        )
                    })
            }
        }
    }
}
