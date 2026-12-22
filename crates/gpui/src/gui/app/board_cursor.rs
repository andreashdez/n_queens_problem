//! The board by keyboard. While the board has focus, the arrows move a cursor that
//! names a square as the pointer does, Enter clicks it, and Shift with an arrow pans.

use gpui::{Context, Div, Stateful, Window, prelude::*};

use super::{
    NQueensApp,
    keys::{InspectSquare, MoveCursor, PanBoard},
};
use crate::gui::board::threats;

/// The key context of the focused board.
pub(super) const BOARD_CONTEXT: &str = "Board";

impl NQueensApp {
    /// Whether the keys move over the board, so it shows its cursor.
    pub(super) fn board_has_keys(&self, window: &Window) -> bool {
        self.board_focus.is_focused(window) && window.last_input_was_keyboard()
    }

    /// The square under the pointer or the cursor. One set before a size change may
    /// lie off the board until either moves.
    pub(super) fn pointed_square(&self) -> Option<(usize, usize)> {
        let squares = usize::from(self.config.size);
        self.hovered_square
            .filter(|(column, row)| *column < squares && *row < squares)
    }

    /// The square the cursor is on. It starts at the selected queen, or in the middle
    /// of the view when no queen in view is selected.
    pub(super) fn cursor(&self) -> (usize, usize) {
        let view = self.viewport();
        self.pointed_square()
            .or_else(|| {
                self.selected_square()
                    .filter(|&(column, row)| view.contains_square(column, row))
            })
            .unwrap_or_else(|| view.center_square())
    }

    /// Moves the cursor, and a zoomed-in view just far enough to show it.
    fn move_cursor(&mut self, columns: isize, rows: isize, cx: &mut Context<Self>) {
        let last = usize::from(self.config.size) - 1;
        let (column, row) = self.cursor();
        let column = column.saturating_add_signed(columns).min(last);
        let row = row.saturating_add_signed(rows).min(last);
        self.set_viewport(self.viewport().showing(column, row));
        self.hovered_square = Some((column, row));
        cx.notify();
    }

    /// Pans by half a view, taking the cursor to the middle of it.
    fn pan_board(&mut self, columns: f32, rows: f32, cx: &mut Context<Self>) {
        let view = self.viewport();
        let half = view.span / 2.0;
        let next = view.pan(columns * half, rows * half);
        if next != view {
            self.set_viewport(next);
            self.hovered_square = Some(next.center_square());
            cx.notify();
        }
    }

    /// A square in words, for assistive technology.
    pub(super) fn describe_square(&self, (column, row): (usize, usize)) -> String {
        let positions = self.positions();
        let content = match positions.get(column) {
            Some(&queen) if usize::from(queen) == row => "queen",
            _ => "empty",
        };
        let threats = threats::count(positions, column, row);
        format!(
            "Column {}, row {}, {content}, {threats} attacking",
            column + 1,
            row + 1
        )
    }

    pub(super) fn bind_board_keys(
        &self,
        board: Stateful<Div>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        board
            .track_focus(&self.board_focus)
            .key_context(BOARD_CONTEXT)
            .on_action(cx.listener(|this, &MoveCursor(columns, rows), _, cx| {
                this.move_cursor(columns, rows, cx);
            }))
            .on_action(cx.listener(|this, &PanBoard(columns, rows), _, cx| {
                this.pan_board(columns.into(), rows.into(), cx);
            }))
            .on_action(cx.listener(|this, _: &InspectSquare, _, cx| {
                this.click_square(this.cursor(), cx);
            }))
    }
}
