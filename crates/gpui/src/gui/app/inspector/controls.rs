//! Board overlays, navigation through attacked queens, and zoom.

use gpui::{Context, Div, FontWeight, Role, Stateful, div, prelude::*, px, rgb};

use super::{Density, Hinted, NQueensApp, Theme, board, board_size};
use crate::gui::app::toolbar::{button_base, icons, separator, tool_button, toolbar_row};

impl NQueensApp {
    pub(super) fn inspection_toolbar(
        &self,
        density: Density,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let labeled = density != Density::Narrow;
        let wide = density == Density::Wide;
        let lines = self.config.size <= board::MAX_CONNECTION_SIZE;
        let connections = tool_button(
            theme,
            "all-conflicts",
            "Lines between all attacking queens",
            icons::LINES,
            lines,
            lines && self.overlays.all_conflicts,
        )
        .aria_toggled((lines && self.overlays.all_conflicts).into())
        .text_xs()
        .when(labeled, |button| {
            button.child(if wide { "All lines" } else { "Lines" })
        });
        let connections = if lines {
            connections
                .hint(theme, "Show or hide lines between all attacking queens")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.overlays.all_conflicts = !this.overlays.all_conflicts;
                    cx.notify();
                }))
        } else {
            let max = board_size(board::MAX_CONNECTION_SIZE);
            connections.hint(
                theme,
                format!("All lines are available up to {max}. Select a queen to see its lines."),
            )
        };
        let shaded = self.overlays.threats;
        let threats = tool_button(theme, "show-threats", "Threats", icons::THREATS, true, shaded)
            .aria_toggled(shaded.into())
            .text_xs()
            .when(labeled, |button| button.child("Threats")).hint(theme, "Shade squares by how many queens attack them along rows, columns and diagonals. Hover for the exact count. A queen never counts itself.")
            .on_click(cx.listener(|this, _, _, cx| {
                this.overlays.threats = !this.overlays.threats;
                cx.notify();
            }));
        toolbar_row(theme)
            .debug_selector(|| "inspection-toolbar".to_owned())
            .child(connections)
            .child(threats)
            .child(separator(theme))
            .child(self.conflict_navigation(density, theme, cx))
            .child(div().flex_1())
            .child(self.zoom_controls(wide, theme, cx))
    }

    fn conflict_navigation(
        &self,
        density: Density,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let count = self.attacked_count();
        let enabled = count.is_some_and(|n| n > 0);
        let arrow = |forward| {
            let (id, name, icon, hint) = if forward {
                (
                    "next-conflict",
                    "Next attacked queen",
                    icons::NEXT,
                    "Inspect the next attacked queen (A)",
                )
            } else {
                (
                    "previous-conflict",
                    "Previous attacked queen",
                    icons::PREVIOUS,
                    "Inspect the previous attacked queen (⇧A)",
                )
            };
            tool_button(theme, id, name, icon, enabled, false)
                .hint(
                    theme,
                    if enabled {
                        hint
                    } else {
                        "No attacked queens to inspect"
                    },
                )
                .when(enabled, |button| {
                    button.on_click(cx.listener(move |this, _, _, cx| {
                        this.select_attacked_queen(forward, cx);
                    }))
                })
        };
        let (color, hint) = match count {
            None => (theme.muted_text, "No board to inspect"),
            Some(0) => (theme.solved, "No queens are attacked"),
            Some(_) => (
                theme.error,
                "Attacked queens on the displayed board, not attacking pairs",
            ),
        };
        let badge = div()
            .id("attacked-count")
            .role(Role::Label)
            .aria_label("Attacked queens")
            .aria_value(count.map_or_else(|| "No board".to_owned(), |n| n.to_string()))
            .debug_selector(move || {
                count.map_or_else(|| "no-board".to_owned(), |n| format!("attacked-{n}"))
            })
            .hint(theme, hint)
            .flex()
            .items_center()
            .justify_center()
            .w(px(42.0))
            .h(px(21.0))
            .rounded_full()
            .bg(rgb(color).alpha(0.13))
            .text_color(rgb(color))
            .font_weight(FontWeight::SEMIBOLD)
            .map(|badge| match count {
                None => badge.child("—"),
                Some(0) => badge.child(icons::CHECK.paint(color)),
                Some(n) => badge.child(n.to_string()),
            });
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .text_xs()
            .child(arrow(false))
            .when(density != Density::Narrow, |group| {
                let wide = density == Density::Wide;
                group.child(
                    div()
                        .w(px(if wide { 110.0 } else { 62.0 }))
                        .text_center()
                        .child(if wide { "Attacked queens" } else { "Attacked" }),
                )
            })
            .child(badge)
            .child(arrow(true))
    }

    fn zoom_controls(&self, wide: bool, theme: &'static Theme, cx: &Context<Self>) -> Div {
        let view = self.viewport();
        let zoom = f32::from(view.size) / view.span;
        let zoomed = !view.is_full();
        let step = |zoom_in| {
            let (id, name, icon, hint, enabled) = if zoom_in {
                (
                    "zoom-in",
                    "Zoom in",
                    icons::PLUS,
                    self.command_key.pick(
                        "Zoom in on the selected queen or the center (⌘=)",
                        "Zoom in on the selected queen or the center (Ctrl+=)",
                    ),
                    self.can_zoom_in(),
                )
            } else {
                (
                    "zoom-out",
                    "Zoom out",
                    icons::MINUS,
                    self.command_key.pick("Zoom out (⌘−)", "Zoom out (Ctrl+−)"),
                    zoomed,
                )
            };
            // Round only the corners at the strip's ends.
            tool_button(theme, id, name, icon, enabled, false)
                .rounded_none()
                .map(|button| {
                    if zoom_in {
                        button.rounded_r_md()
                    } else {
                        button.rounded_l_md()
                    }
                })
                .hint(theme, hint)
                .when(enabled, |button| {
                    button.on_click(cx.listener(move |this, _, _, cx| this.zoom_board(zoom_in, cx)))
                })
        };
        let reset = |button: Stateful<Div>| {
            button
                .hint(
                    theme,
                    self.command_key.pick(
                        "Show the whole board (⌘0 or double-click)",
                        "Show the whole board (Ctrl+0 or double-click)",
                    ),
                )
                .when(zoomed, |button| {
                    button.on_click(cx.listener(|this, _, _, cx| this.show_whole_board(cx)))
                })
        };
        // Fit beside it does the same, so Tab stops only there.
        let magnification = button_base(theme, "zoom-level", "Board zoom", false)
            .aria_value(format!("{zoom:.1}×"))
            .w(px(56.0))
            .rounded_none()
            .text_xs()
            .when(zoomed, |button| {
                button
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(theme.button_hover)))
            })
            .child(format!("{zoom:.1}×"));
        let fit = tool_button(theme, "fit-board", "Fit board", icons::FIT, zoomed, false)
            .text_xs()
            .when(wide, |button| button.child("Fit"));
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .rounded_md()
                    .bg(rgb(theme.background))
                    .child(step(false))
                    .child(reset(magnification))
                    .child(step(true)),
            )
            .child(reset(fit))
    }
}
