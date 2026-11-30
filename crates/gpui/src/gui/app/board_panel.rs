//! The board on screen: hovering names a square, and clicking a queen inspects it.

use std::rc::Rc;

use gpui::{
    Context, MouseButton, MouseDownEvent, MouseMoveEvent, canvas, div, prelude::*, px, rgb,
};

use super::NQueensApp;
use crate::gui::{
    board::{self, BoardView},
    theme::Theme,
};

const BOARD_PIXELS: f32 = 560.0;

impl NQueensApp {
    /// The queen rows shown on the board, by column.
    pub(super) fn positions(&self) -> &[u16] {
        self.progress
            .as_ref()
            .map_or(&[], |progress| progress.board.get_positions())
    }

    fn hover_board(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let square = self
            .board_bounds
            .get()
            .and_then(|bounds| board::square_at(bounds, self.config.size, event.position));
        if self.hovered_square != square {
            self.hovered_square = square;
            cx.notify();
        }
    }

    fn leave_board(&mut self, cx: &mut Context<Self>) {
        if self.hovered_square.take().is_some() {
            cx.notify();
        }
    }

    /// Inspects the clicked queen; clicking it again or an empty square clears the selection.
    pub(super) fn click_square(&mut self, (column, row): (usize, usize), cx: &mut Context<Self>) {
        let is_queen = self
            .positions()
            .get(column)
            .is_some_and(|queen| usize::from(*queen) == row);
        self.selected_queen = (is_queen && self.selected_queen != Some(column)).then_some(column);
        cx.notify();
    }

    fn press_board(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if let Some(square) = self
            .board_bounds
            .get()
            .and_then(|bounds| board::square_at(bounds, self.config.size, event.position))
        {
            self.click_square(square, cx);
        }
    }

    pub(super) fn render_board(
        &self,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let (positions, conflicts) = self.progress.as_ref().map_or_default(|progress| {
            (
                progress.board.get_positions().to_vec(),
                progress.board.get_conflicts().to_vec(),
            )
        });
        let inspection = board::inspection(&positions, self.selected_queen, self.hovered_square);
        let board = BoardView {
            size: self.config.size,
            positions,
            conflicts,
            selected: self.selected_queen,
            hovered: self.hovered_square,
            theme,
        };
        let board_bounds = Rc::clone(&self.board_bounds);

        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id("board")
                    .border_2()
                    .border_color(rgb(theme.board_border))
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                        this.hover_board(event, cx);
                    }))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !hovered {
                            this.leave_board(cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            this.press_board(event, cx);
                        }),
                    )
                    .child(
                        canvas(
                            move |bounds, _, _| board_bounds.set(Some(bounds)),
                            move |bounds, (), window, cx| board.paint(bounds, window, cx),
                        )
                        .size(px(BOARD_PIXELS)),
                    ),
            )
            .child(
                div()
                    .h(px(18.0))
                    .text_sm()
                    .text_color(rgb(theme.muted_text))
                    .child(inspection),
            )
    }
}
