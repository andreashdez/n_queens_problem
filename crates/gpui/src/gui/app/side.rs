//! The side panel: presets, the solver, board size, seed, and solver settings; the
//! run history; or batch runs.

use gpui::{Context, Div, Stateful, div, prelude::*, px, rgb};

use super::{
    LOCKED_TIP, NQueensApp, Panel, SideTab,
    toolbar::{button_base, icons, tool_button},
};
use crate::gui::{
    theme::Theme,
    widgets::{button, label, scroll_indicator, tip},
};

impl NQueensApp {
    pub(super) fn render_side_panel(
        &self,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        // The panel takes the height its tab needs, leaving the rest to the charts;
        // past what the window allows, the tab's contents scroll under the tabs.
        let body = div()
            .id("side-panel")
            .track_scroll(&self.side_scroll)
            .overflow_y_scroll()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap_1()
            .map(|panel| match self.side_tab {
                SideTab::Settings => self.render_settings(panel, width, theme, cx),
                SideTab::History => self.render_history(panel, width, theme, cx),
                SideTab::Batch => self.render_batch(panel, theme, cx),
            });

        // Drop the action label before compacting the tabs. A running batch
        // needs a little more room for its indicator at both breakpoints.
        let full_tabs_width = if self.batch.is_running() {
            420.0
        } else {
            400.0
        };
        div()
            .debug_selector(|| "controls-panel".to_owned())
            .flex_shrink_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap_1()
            .p_4()
            .rounded_lg()
            .bg(rgb(theme.panel))
            .child(self.panel_header(
                Panel::Controls,
                self.render_side_tabs(width < full_tabs_width, theme, cx),
                self.render_side_action(width >= full_tabs_width + 20.0, theme, cx),
                theme,
                cx,
            ))
            .when(
                self.side_tab == SideTab::History && !self.runs.is_empty(),
                |panel| panel.child(self.comparison_strip(width, theme, cx)),
            )
            .child(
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
            SideTab::Settings if !self.is_idle() => button_base("settings-locked")
                .text_color(rgb(theme.muted_text))
                .child(icons::LOCK.paint(theme.muted_text))
                .when(show_label, |action| action.child("Locked"))
                .tooltip(tip(theme, LOCKED_TIP)),
            SideTab::Settings => {
                let enabled = !self.has_default_settings();
                let color = if enabled {
                    theme.text
                } else {
                    theme.disabled_text
                };
                button_base("defaults")
                    .text_color(rgb(color))
                    .child(icons::RESET.paint(color))
                    .when(show_label, |action| action.child("Defaults"))
                    .tooltip(tip(
                        theme,
                        if enabled {
                            "Restore the library defaults, keeping the solver, size, and seed"
                        } else {
                            "The settings are the library defaults"
                        },
                    ))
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
                tool_button(theme, "clear-history", icons::TRASH, can_clear, false)
                    .when(show_label, |action| action.child("Clear"))
                    .tooltip(tip(
                        theme,
                        if can_clear {
                            "Clear all saved runs…"
                        } else {
                            "No runs yet"
                        },
                    ))
                    .when(can_clear, |button| {
                        button.on_click(cx.listener(|this, _, window, cx| {
                            this.confirm_history_removal(None, window, cx)
                        }))
                    })
            }
            SideTab::Batch => {
                let can_clear = self.batch.can_clear();
                button(theme, "clear-batch", "Clear", can_clear)
                    .tooltip(tip(
                        theme,
                        if can_clear {
                            "Clear the batch's results"
                        } else if self.batch.is_running() {
                            "Wait for the batch to finish, or cancel it"
                        } else {
                            "No batch yet"
                        },
                    ))
                    .when(can_clear, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| this.clear_batch(cx)))
                    })
            }
        }
    }
}

pub(super) fn setting_row(theme: &Theme, name: &'static str) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(label(theme, name))
}
