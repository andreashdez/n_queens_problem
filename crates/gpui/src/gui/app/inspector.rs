//! Board controls and a live readout. Coordinates are one-based from the top left.

use std::rc::Rc;

use gpui::{Context, Div, Stateful, div, point, prelude::*, px, rgb};
use n_queens_problem::run::Progress;

use super::NQueensApp;
use crate::gui::{
    board::{self, Viewport},
    theme::Theme,
    widgets::{board_size, compact_button, tip},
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

    /// Follow a visible queen if a step moves it out of view. Leave the view
    /// alone if the user has panned away or is dragging the board.
    pub(super) fn update_board(&mut self, next: Rc<Progress>) {
        let view = self.viewport();
        if !self.timeline.inspecting()
            && !view.is_full()
            && self.board_drag.is_none()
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

    pub(super) fn render_inspector(
        &self,
        hovered: Option<(usize, usize)>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let view = self.viewport();
        let zoom = f32::from(view.size) / view.span;
        let location = hovered.map_or_else(
            || board_size(view.size),
            |(col, row)| format!("Col {} · Row {}", col + 1, row + 1),
        );
        let conflicts = self.has_conflicts();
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
        let controls = div()
            .flex()
            .items_center()
            .gap_1()
            .ml_auto()
            .child(
                compact_button(theme, "next-conflict", "Next conflict", conflicts)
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
            .child(self.zoom_button(false, theme, cx).ml_1())
            .child(div().w(px(48.0)).text_center().child(format!("{zoom:.1}×")))
            .child(self.zoom_button(true, theme, cx))
            .child(
                compact_button(theme, "fit-board", "Fit", !view.is_full())
                    .debug_selector(|| "fit-board".to_owned())
                    .tooltip(tip(theme, "Show the whole board (⌘0 or double-click)"))
                    .when(!view.is_full(), |button| {
                        button.on_click(cx.listener(|this, _, _, cx| {
                            this.show_whole_board(cx);
                        }))
                    }),
            );
        div()
            .h(px(INSPECTOR_HEIGHT))
            .flex_shrink_0()
            .pt_2()
            .flex()
            .flex_col()
            .justify_between()
            .text_xs()
            .text_color(rgb(theme.muted_text))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(legend(theme.queen, "Safe"))
                    .child(legend(theme.attacked_queen, "Attacked"))
                    .child(div().text_color(rgb(theme.text)).child(location))
                    .child(controls),
            )
            .child(self.inspection_line(theme))
    }

    fn inspection_line(&self, theme: &'static Theme) -> Div {
        let Some((column, row)) = self.selected_square() else {
            let hint = if self.progress.is_none() {
                "Step shows the starting board · Click a queen to inspect it"
            } else if self.can_zoom_in() || !self.viewport().is_full() {
                "Click a queen to inspect · Tab cycles conflicts · Scroll to zoom · Drag to pan"
            } else {
                "Click a queen to inspect · Tab and Shift-Tab cycle conflicts"
            };
            return div().child(hint);
        };
        let positions = self.positions();
        let attackers = board::attackers(positions, column);
        let count = attackers.len();
        let status = match count {
            0 => "Safe".to_owned(),
            1 => "1 attacker".to_owned(),
            _ => format!("{count} attackers"),
        };
        // Keep the inspected queen visible even when the list scrolls.
        div()
            .flex()
            .items_center()
            .gap_2()
            .whitespace_nowrap()
            .child(div().text_color(rgb(theme.text)).child(format!(
                "Queen · Col {} · Row {}  ·  {status}",
                column + 1,
                row + 1
            )))
            .child(
                div()
                    .id(("attackers", column))
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .gap_2()
                    .children(attackers.into_iter().map(|other| {
                        let row = usize::from(positions[other]);
                        div()
                            .flex_shrink_0()
                            .text_color(rgb(theme.error))
                            .child(format!("(C{}, R{})", other + 1, row + 1))
                    })),
            )
            .child(if self.timeline.inspecting() {
                "Esc to latest"
            } else if self.is_idle() {
                "Esc to clear"
            } else {
                "Click queen to clear"
            })
    }
}
