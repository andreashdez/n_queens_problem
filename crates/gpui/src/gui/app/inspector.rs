//! Board controls and a live readout. Coordinates are one-based from the top left.

use std::rc::Rc;

use gpui::{Context, Div, Pixels, Stateful, div, point, prelude::*, px, rgb};
use n_queens_problem::run::Progress;

use super::NQueensApp;
use crate::gui::{
    board::{self, Viewport, threats},
    theme::Theme,
    widgets::{board_size, compact, compact_button, option_button, tip},
};

/// The controls and readout always take the same space so selecting a queen
/// never moves the square under the pointer.
pub(super) const INSPECTOR_HEIGHT: f32 = 54.0;

impl NQueensApp {
    pub(super) fn has_conflicts(&self) -> bool {
        self.displayed()
            .is_some_and(|p| p.board.get_conflicts_sum() > 0)
    }

    fn selected_square(&self) -> Option<(usize, usize)> {
        let column = self.selected_queen?;
        Some((column, usize::from(*self.positions().get(column)?)))
    }

    /// Both Tab and an attacker link follow the column to its current row.
    pub(super) fn inspect_column(&mut self, column: usize, cx: &mut Context<Self>) {
        let Some(&row) = self.positions().get(column) else {
            return;
        };
        self.selected_queen = Some(column);
        let view = self.viewport();
        if !view.is_full() {
            self.set_viewport(view.centered_on(column, usize::from(row)));
        }
        cx.notify();
    }

    /// Follow a visible queen if a step moves it out of view. Leave the view
    /// alone if the user has panned away or is dragging the board.
    pub(super) fn update_board(&mut self, next: Rc<Progress>) {
        let view = self.viewport();
        if !self.timeline.inspecting()
            && !view.is_full()
            && self.board_drag.is_none()
            && self.map_drag.is_none()
            && let Some((column, row)) = self.selected_square()
            && view.contains_square(column, row)
            && let Some(&next_row) = next.board.get_positions().get(column)
            && !view.contains_square(column, usize::from(next_row))
        {
            self.set_viewport(view.centered_on(column, usize::from(next_row)));
        }
        self.progress = Some(next);
    }

    /// The buttons zoom at the selection, or the center when nothing is selected.
    fn zoom_target(&self, zoom_in: bool) -> Viewport {
        let viewport = self
            .viewport()
            .zoom(point(0.5, 0.5), if zoom_in { 0.5 } else { 2.0 });
        if let Some((column, row)) = self.selected_square() {
            viewport.centered_on(column, row)
        } else {
            viewport
        }
    }

    pub(super) fn can_zoom_in(&self) -> bool {
        self.zoom_target(true).span < self.viewport().span
    }

    pub(super) fn zoom_board(&mut self, zoom_in: bool, cx: &mut Context<Self>) {
        self.set_viewport(self.zoom_target(zoom_in));
        cx.notify();
    }

    fn zoom_button(
        &self,
        zoom_in: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let (id, icon, hint, enabled) = if zoom_in {
            (
                "zoom-in",
                "+",
                "Zoom in on the selected queen or the center (⌘=)",
                self.can_zoom_in(),
            )
        } else {
            ("zoom-out", "−", "Zoom out (⌘−)", !self.viewport().is_full())
        };
        compact_button(theme, id, icon, enabled)
            .debug_selector(|| id.to_owned())
            .tooltip(tip(theme, hint))
            .when(enabled, |button| {
                button.on_click(cx.listener(move |this, _, _, cx| {
                    this.zoom_board(zoom_in, cx);
                }))
            })
    }

    fn board_controls(&self, narrow: bool, theme: &'static Theme, cx: &Context<Self>) -> Div {
        let view = self.viewport();
        let zoom = f32::from(view.size) / view.span;
        let conflicts = self.has_conflicts();
        let next = if narrow { "Next" } else { "Next conflict" };
        div()
            .flex()
            .items_center()
            .gap_1()
            .ml_auto()
            .child(
                compact_button(theme, "next-conflict", next, conflicts)
                    .when(narrow, Styled::px_1)
                    .debug_selector(|| "next-conflict".to_owned())
                    .tooltip(tip(
                        theme,
                        if conflicts {
                            "Inspect the next attacked queen (Tab)"
                        } else {
                            "No attacked queens to inspect"
                        },
                    ))
                    .when(conflicts, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| {
                            this.select_attacked_queen(true, cx);
                        }))
                    }),
            )
            .child(
                self.zoom_button(false, theme, cx)
                    .when(narrow, Styled::px_1)
                    .ml_1(),
            )
            .child(div().w(px(48.0)).text_center().child(format!("{zoom:.1}×")))
            .child(self.zoom_button(true, theme, cx).when(narrow, Styled::px_1))
            .child(
                compact_button(theme, "fit-board", "Fit", !view.is_full())
                    .when(narrow, Styled::px_1)
                    .debug_selector(|| "fit-board".to_owned())
                    .tooltip(tip(theme, "Show the whole board (⌘0 or double-click)"))
                    .when(!view.is_full(), |button| {
                        button.on_click(cx.listener(|this, _, _, cx| {
                            this.show_whole_board(cx);
                        }))
                    }),
            )
    }

    fn connections_toggle(&self, theme: &'static Theme, cx: &Context<Self>) -> Stateful<Div> {
        let enabled = self.config.size <= board::MAX_CONNECTION_SIZE;
        let button = compact(option_button(
            theme,
            "all-conflicts",
            "All lines",
            enabled && self.overlays.all_conflicts,
            enabled,
        ))
        .debug_selector(|| "all-conflicts".to_owned())
        .text_xs()
        .flex_shrink_0();
        if enabled {
            button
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
            button.tooltip(tip(
                theme,
                format!("All lines are available up to {max}. Select a queen to see its lines."),
            ))
        }
    }

    fn threats_toggle(&self, theme: &'static Theme, cx: &Context<Self>) -> Stateful<Div> {
        compact(option_button(
            theme,
            "show-threats",
            "Threats",
            self.overlays.threats,
            true,
        ))
        .debug_selector(|| "show-threats".to_owned())
        .text_xs()
        .flex_shrink_0()
        .tooltip(tip(
            theme,
            "Shade squares by how many queens attack them along rows, columns and diagonals. \
             Hover for the exact count. A queen never counts itself.",
        ))
        .on_click(cx.listener(|this, _, _, cx| {
            this.overlays.threats = !this.overlays.threats;
            cx.notify();
        }))
    }

    fn threat_key(&self) -> Div {
        if !threats::visible(self.viewport()) {
            return div().child("Zoom in for colors");
        }
        div()
            .flex()
            .items_center()
            .gap_1()
            .child("0")
            .child(
                div()
                    .flex()
                    .children(threats::COLORS.map(|color| div().size(px(11.0)).bg(rgb(color)))),
            )
            .child("5+")
    }

    fn square_readout(&self, column: usize, row: usize, narrow: bool) -> String {
        let (col, line) = (column + 1, row + 1);
        if self.overlays.threats {
            let count = threats::count(self.positions(), column, row);
            let unit = if count == 1 { "threat" } else { "threats" };
            if narrow {
                format!("C{col} R{line} · {count} {unit}")
            } else {
                format!("Col {col} · Row {line} · {count} {unit}")
            }
        } else {
            format!("Col {col} · Row {line}")
        }
    }

    pub(super) fn render_inspector(
        &self,
        hovered: Option<(usize, usize)>,
        attackers: &[usize],
        side: Option<Pixels>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        // At minimum width the hover readout takes the legend's place.
        let narrow = side.is_none_or(|width| width < px(620.0));
        let legend = |color, name: &'static str| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .size(px(10.0))
                        .rounded_full()
                        .bg(rgb(color))
                        .border_1()
                        .border_color(rgb(self.board_theme.colors().light)),
                )
                .child(name)
        };
        div()
            .h(px(INSPECTOR_HEIGHT))
            .flex_shrink_0()
            .pt_2()
            .flex()
            .flex_col()
            .justify_between()
            .text_xs()
            .text_color(rgb(theme.muted_text))
            .whitespace_nowrap()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .when(narrow, Styled::gap_1)
                    .when(!narrow || hovered.is_none(), |row| {
                        if self.overlays.threats {
                            row.child(self.threat_key())
                        } else {
                            row.child(legend(theme.queen, "Safe"))
                                .child(legend(theme.attacked_queen, "Attacked"))
                        }
                    })
                    .when(!narrow || hovered.is_some(), |row| {
                        let location = hovered.map_or_else(
                            || board_size(self.config.size),
                            |(col, row)| self.square_readout(col, row, narrow),
                        );
                        row.child(div().text_color(rgb(theme.text)).child(location))
                    })
                    .child(self.board_controls(narrow, theme, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(narrow, Styled::gap_1)
                    .child(
                        self.connections_toggle(theme, cx)
                            .when(narrow, Styled::px_1),
                    )
                    .child(self.threats_toggle(theme, cx).when(narrow, Styled::px_1))
                    .child(self.inspection_line(attackers, narrow, theme, cx)),
            )
    }

    fn inspection_line(
        &self,
        attackers: &[usize],
        narrow: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let Some((column, row)) = self.selected_square() else {
            let hint = if narrow {
                if self.progress.is_none() {
                    "Step to start · Click a queen to inspect"
                } else {
                    "Click a queen · Tab cycles conflicts"
                }
            } else if self.progress.is_none() {
                "Step shows the starting board · Click a queen to inspect it"
            } else if self.can_zoom_in() || !self.viewport().is_full() {
                "Click a queen to inspect · Tab cycles conflicts · Scroll to zoom · Drag to pan"
            } else {
                "Click a queen to inspect · Tab and Shift-Tab cycle conflicts"
            };
            return div().child(hint);
        };
        let positions = self.positions();
        let count = attackers.len();
        let status = match count {
            0 => "Safe".to_owned(),
            1 => "1 attacker".to_owned(),
            _ => format!("{count} attackers"),
        };
        let queen = if narrow {
            format!("C{} · R{} · {status}", column + 1, row + 1)
        } else {
            format!("Queen · Col {} · Row {}  ·  {status}", column + 1, row + 1)
        };
        // Keep the inspected queen visible even when the list scrolls.
        div()
            .flex()
            .items_center()
            .gap_2()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(rgb(theme.text))
                    .child(queen),
            )
            .child(
                div()
                    .id(("attackers", column))
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .gap_1()
                    .children(attackers.iter().enumerate().map(|(index, &other)| {
                        let row = usize::from(positions[other]);
                        div()
                            .id(("attacker", other))
                            .when(index == 0, |link| {
                                link.debug_selector(|| "first-attacker".to_owned())
                            })
                            .flex_shrink_0()
                            .rounded_sm()
                            .px_1()
                            .cursor_pointer()
                            .text_color(rgb(theme.error))
                            .bg(rgb(theme.button))
                            .hover(move |style| style.bg(rgb(theme.button_hover)))
                            .tooltip(tip(theme, "Inspect this attacker"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.inspect_column(other, cx);
                            }))
                            .child(if narrow {
                                format!("({}, {})", other + 1, row + 1)
                            } else {
                                format!("(C{}, R{})", other + 1, row + 1)
                            })
                    })),
            )
            .when(!narrow, |line| {
                line.child(if self.timeline.inspecting() {
                    "Esc to latest"
                } else if self.is_idle() {
                    "Esc to clear"
                } else {
                    "Click queen to clear"
                })
            })
    }
}
