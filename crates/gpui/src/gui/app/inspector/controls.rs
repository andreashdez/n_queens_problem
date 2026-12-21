//! Board overlays, navigation through attacked queens, and zoom.

use gpui::{Context, Div, FontWeight, Stateful, div, prelude::*, px, rgb};

use super::{Density, NQueensApp, Theme, board, board_size, tip};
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
            icons::LINES,
            lines,
            lines && self.overlays.all_conflicts,
        )
        .text_xs()
        .when(labeled, |button| {
            button.child(if wide { "All lines" } else { "Lines" })
        });
        let connections = if lines {
            connections
                .tooltip(tip(
                    theme,
                    "Show or hide lines between all attacking queens",
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.overlays.all_conflicts = !this.overlays.all_conflicts;
                    cx.notify();
                }))
        } else {
            let max = board_size(board::MAX_CONNECTION_SIZE);
            connections.tooltip(tip(
                theme,
                format!("All lines are available up to {max}. Select a queen to see its lines."),
            ))
        };
        let threats = tool_button(theme, "show-threats", icons::THREATS, true, self.overlays.threats)
            .text_xs()
            .when(labeled, |button| button.child("Threats"))
            .tooltip(tip(theme, "Shade squares by how many queens attack them along rows, columns and diagonals. Hover for the exact count. A queen never counts itself."))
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
        // A conflict is a pair. Count each queen only once, including on previews.
        let count = self.displayed().map(|progress| {
            let board = &progress.board;
            if board.get_conflicts_sum() == 0 {
                0
            } else {
                board.get_conflicts().iter().filter(|&&n| n != 0).count()
            }
        });
        let enabled = count.is_some_and(|n| n > 0);
        let arrow = |forward| {
            let (id, icon, hint) = if forward {
                (
                    "next-conflict",
                    icons::NEXT,
                    "Inspect the next attacked queen (Tab)",
                )
            } else {
                (
                    "previous-conflict",
                    icons::PREVIOUS,
                    "Inspect the previous attacked queen (Shift-Tab)",
                )
            };
            tool_button(theme, id, icon, enabled, false)
                .tooltip(tip(
                    theme,
                    if enabled {
                        hint
                    } else {
                        "No attacked queens to inspect"
                    },
                ))
                .when(enabled, |button| {
                    button.on_click(cx.listener(move |this, _, _, cx| {
                        this.select_attacked_queen(forward, cx);
                    }))
                })
        };
        let (color, hint) = match count {
            None => (theme.muted_text, "No board to inspect"),
            Some(0) => (theme.solved, "Solved · no queens are attacked"),
            Some(_) => (
                theme.error,
                "Attacked queens on the displayed board, not attacking pairs",
            ),
        };
        let badge = div()
            .id("attacked-count")
            .debug_selector(move || match count {
                None => "no-board".to_owned(),
                Some(n) => format!("attacked-{n}"),
            })
            .tooltip(tip(theme, hint))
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
                        .when(count == Some(0), |label| {
                            label.text_color(rgb(theme.solved))
                        })
                        .child(if count == Some(0) {
                            "Solved"
                        } else if wide {
                            "Attacked queens"
                        } else {
                            "Attacked"
                        }),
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
            let (id, icon, hint, enabled) = if zoom_in {
                (
                    "zoom-in",
                    icons::PLUS,
                    "Zoom in on the selected queen or the center (⌘=)",
                    self.can_zoom_in(),
                )
            } else {
                ("zoom-out", icons::MINUS, "Zoom out (⌘−)", zoomed)
            };
            tool_button(theme, id, icon, enabled, false)
                .tooltip(tip(theme, hint))
                .when(enabled, |button| {
                    button.on_click(cx.listener(move |this, _, _, cx| this.zoom_board(zoom_in, cx)))
                })
        };
        let reset = |button: Stateful<Div>| {
            button
                .tooltip(tip(theme, "Show the whole board (⌘0 or double-click)"))
                .when(zoomed, |button| {
                    button.on_click(cx.listener(|this, _, _, cx| this.show_whole_board(cx)))
                })
        };
        let magnification = button_base("zoom-level")
            .w(px(56.0))
            .text_xs()
            .when(zoomed, |button| {
                button
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(theme.button_hover)))
            })
            .child(format!("{zoom:.1}×"));
        let fit = tool_button(theme, "fit-board", icons::FIT, zoomed, false)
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
