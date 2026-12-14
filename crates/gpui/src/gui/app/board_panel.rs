//! The board on screen: hovering names a square, clicking a queen inspects it, Tab
//! jumps between attacked queens, scrolling zooms around the pointer, dragging pans,
//! and double-clicking shows the whole board again.
//!
//! The one line under the board briefly shows a notice, else explains the inspected
//! queen or the square under the pointer, else lists the main shortcuts.

use std::{cell::Cell, rc::Rc};

use gpui::{
    Bounds, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollEvent, SharedString, Size, canvas, div, point, prelude::*, px, rgb, rgba, size,
};
use n_queens_problem::ga::StopReason;

use super::{NQueensApp, SCROLL_LINE, ZOOM_PER_PIXEL, keys::SHORTCUT_HINT};
use crate::gui::{
    board::{self, BoardView, Viewport},
    theme::Theme,
};

/// The smallest side the board shrinks to in a short window; it grows to fill a
/// larger one.
const MIN_BOARD_PIXELS: f32 = 360.0;
/// The frame drawn around the board, wide enough to read as solved in its color.
const BORDER: f32 = 3.0;
const MIN_FRAMED_PIXELS: f32 = MIN_BOARD_PIXELS + BORDER + BORDER;
/// The gap between the stats stack and the board beside it.
const STACK_GAP: f32 = 16.0;
/// How far the pointer may move with the button down and still click a square.
const DRAG_THRESHOLD: f32 = 4.0;
/// The opacity of the panel color behind the prompt on an empty board.
const PLACEHOLDER_ALPHA: u32 = 0xe6;
/// What the line under a board finer than the screen says while nothing is pointed at.
const HEATMAP_HINT: &str =
    "Red cells hold attacked queens · scroll to zoom in until each queen shows";

/// Where a press on the board started: dragging pans from there, and a press that
/// stays put is a click.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BoardDrag {
    start: Point<Pixels>,
    viewport: Viewport,
    moved: bool,
}

impl NQueensApp {
    /// The queen rows shown on the board, by column.
    pub(super) fn positions(&self) -> &[u16] {
        self.progress
            .as_ref()
            .map_or(&[], |progress| progress.board.get_positions())
    }

    /// The part of the board in view. A zoom made for another board size shows the
    /// whole board instead.
    pub(super) fn viewport(&self) -> Viewport {
        self.board_zoom
            .filter(|zoom| zoom.size == self.config.size)
            .unwrap_or_else(|| Viewport::full(self.config.size))
    }

    fn set_viewport(&mut self, viewport: Viewport) {
        self.board_zoom = (!viewport.is_full()).then_some(viewport);
    }

    fn square_at(&self, position: Point<Pixels>) -> Option<(usize, usize)> {
        let bounds = self.board_bounds.get()?;
        board::square_at(bounds, self.viewport(), position)
    }

    /// A square's side on screen, in pixels.
    fn square_side(&self) -> Option<f32> {
        let bounds = self.board_bounds.get()?;
        Some(f32::from(bounds.size.width) / self.viewport().span)
    }

    /// Pans while the button is down, and tracks the square under the pointer.
    fn move_over_board(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let side = self.square_side();
        let viewport = self.viewport();
        let panned = self
            .board_drag
            .as_mut()
            .filter(|_| event.pressed_button == Some(MouseButton::Left))
            .and_then(|drag| {
                let moved = event.position - drag.start;
                let (dx, dy): (f32, f32) = (moved.x.into(), moved.y.into());
                drag.moved |= dx.abs().max(dy.abs()) > DRAG_THRESHOLD;
                let side = side.filter(|_| drag.moved)?;
                Some(drag.viewport.pan(-dx / side, -dy / side))
            });
        if let Some(panned) = panned {
            self.set_viewport(panned);
        }
        let square = self.square_at(event.position);
        if self.hovered_square != square || self.viewport() != viewport {
            self.hovered_square = square;
            cx.notify();
        }
    }

    fn leave_board(&mut self, cx: &mut Context<Self>) {
        if self.hovered_square.take().is_some() {
            cx.notify();
        }
    }

    fn press_board(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if event.click_count >= 2 {
            self.board_drag = None;
            self.show_whole_board(cx);
            self.hovered_square = self.square_at(event.position);
        } else {
            self.board_drag = Some(BoardDrag {
                start: event.position,
                viewport: self.viewport(),
                moved: false,
            });
        }
    }

    pub(super) fn show_whole_board(&mut self, cx: &mut Context<Self>) {
        self.board_zoom = None;
        cx.notify();
    }

    /// A press that did not drag clicks the square it ends on.
    fn release_board(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if let Some(drag) = self.board_drag.take()
            && !drag.moved
            && let Some(square) = self.square_at(event.position)
        {
            self.click_square(square, cx);
        }
    }

    /// Vertical scrolling zooms around the pointer; horizontal scrolling pans.
    fn scroll_board(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let (Some(bounds), Some(side)) = (self.board_bounds.get(), self.square_side()) else {
            return;
        };
        let delta = event.delta.pixel_delta(px(SCROLL_LINE));
        let (dx, dy): (f32, f32) = (delta.x.into(), delta.y.into());
        let viewport = self.viewport();
        let next = if dy.abs() >= dx.abs() {
            let anchor = point(
                ((event.position.x - bounds.left()) / bounds.size.width).clamp(0.0, 1.0),
                ((event.position.y - bounds.top()) / bounds.size.height).clamp(0.0, 1.0),
            );
            viewport.zoom(anchor, (-dy * ZOOM_PER_PIXEL).exp())
        } else {
            viewport.pan(-dx / side, 0.0)
        };
        if next != viewport {
            self.set_viewport(next);
            self.hovered_square = self.square_at(event.position);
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

    /// Inspects the next attacked queen to the right of the selection, or to the left
    /// unless `forward`, wrapping around. A zoomed-in view moves to show it.
    pub(super) fn select_attacked_queen(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(progress) = &self.progress else {
            return;
        };
        let conflicts = progress.board.get_conflicts();
        let count = conflicts.len();
        if count == 0 {
            return;
        }
        let start = match (self.selected_queen, forward) {
            (Some(column), true) => column + 1,
            (None, true) => 0,
            (Some(column), false) => column + count - 1,
            (None, false) => count - 1,
        };
        let Some(column) = (0..count)
            .map(|step| {
                if forward {
                    (start + step) % count
                } else {
                    (start + count - step) % count
                }
            })
            .find(|column| conflicts[*column] > 0)
        else {
            return;
        };
        let row = usize::from(progress.board.get_positions()[column]);
        self.selected_queen = Some(column);
        let viewport = self.viewport();
        if !viewport.is_full() {
            self.set_viewport(viewport.centered_on(column, row));
        }
        cx.notify();
    }

    /// The board and the line under it. With `beside`, the stats stack, the board is
    /// the largest square the area leaves beside the stack, and the stack stands to
    /// its left as tall as it, the two centered together; without, the board fills the
    /// area and centers in it.
    pub(super) fn render_board(
        &self,
        beside: Option<Div>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        // A square hovered before a size change may lie off the board until the pointer moves.
        let size = usize::from(self.config.size);
        let hovered = self
            .hovered_square
            .filter(|(column, row)| *column < size && *row < size);
        let (line, line_color) = match &self.notice {
            Some((text, error)) => (
                text.clone(),
                if *error { theme.error } else { theme.solved },
            ),
            None => {
                let heatmap = self
                    .square_side()
                    .is_some_and(|side| side < board::MIN_MARKER_SQUARE);
                let inspection = board::inspection(self.positions(), self.selected_queen, hovered);
                if inspection.is_empty() {
                    (SharedString::new_static(SHORTCUT_HINT), theme.muted_text)
                } else if heatmap && self.selected_queen.is_none() && hovered.is_none() {
                    (SharedString::new_static(HEATMAP_HINT), theme.muted_text)
                } else {
                    (inspection.into(), theme.muted_text)
                }
            }
        };
        let placeholder =
            (self.progress.is_none() && self.is_idle() && self.error.is_none()).then(|| {
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(rgba((theme.panel << 8) | PLACEHOLDER_ALPHA))
                            .text_color(rgb(theme.text))
                            .child("Press Space or ▶ Run to place the queens"),
                    )
            });
        let board = BoardView {
            viewport: self.viewport(),
            progress: self.progress.clone(),
            selected: self.selected_queen,
            hovered,
            theme,
        };
        let board_bounds = Rc::clone(&self.board_bounds);
        // A solved board's frame turns the solved color, so the outcome shows on the board.
        let solved = self
            .progress
            .as_deref()
            .is_some_and(|progress| progress.stop_reason == Some(StopReason::Solved));
        let frame_color = if solved {
            theme.solved
        } else {
            theme.board_border
        };

        let area = div()
            .id("board")
            .relative()
            .min_h(px(MIN_FRAMED_PIXELS))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.move_over_board(event, cx);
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
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| {
                    this.release_board(event, cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.board_drag = None),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                this.scroll_board(event, cx);
            }))
            .child(
                canvas(
                    move |bounds, _, _| {
                        let frame = centered_square(bounds);
                        let squares = frame.inset(px(BORDER));
                        board_bounds.set(Some(squares));
                        (frame, squares)
                    },
                    move |_, (frame, squares), window, cx| {
                        window.paint_quad(board::ring(frame, px(BORDER), frame_color));
                        board.paint(squares, window, cx);
                    },
                )
                .size_full(),
            )
            .children(placeholder);
        let board = match beside {
            Some(stack) => {
                // Until the row and stack are measured, the first frame after the stack
                // appears, the stack takes the row's height and the board narrows to fit.
                let side = self.beside_layout.get().side();
                let stack =
                    stack
                        .relative()
                        .child(measure(&self.beside_layout, |layout, bounds| {
                            layout.stack_width = Some(bounds.size.width);
                        }));
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .flex()
                    .justify_center()
                    .items_center()
                    .gap(px(STACK_GAP))
                    .child(measure(&self.beside_layout, |layout, bounds| {
                        layout.row = Some(bounds.size);
                    }))
                    .map(|row| match side {
                        Some(side) => row
                            .child(stack.h(side))
                            .child(area.size(side).flex_shrink_0()),
                        None => row
                            .child(stack.h_full())
                            .child(area.h_full().aspect_square().min_w(px(0.0))),
                    })
            }
            None => div()
                .flex_1()
                .min_h(px(0.0))
                .w_full()
                .flex()
                .child(area.flex_1()),
        };

        // The board fills the space the controls leave, down to its minimum, staying
        // square inside whatever area it gets.
        div()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(board)
            .child(
                div()
                    .h(px(18.0))
                    .flex_shrink_0()
                    .text_sm()
                    .text_color(rgb(line_color))
                    .child(line),
            )
    }
}

/// What the last frame measured of the row the board shares with the stats stack.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct BesideLayout {
    row: Option<Size<Pixels>>,
    stack_width: Option<Pixels>,
}

impl BesideLayout {
    /// The board's side: the row's height, or the width the stack leaves if less,
    /// and never under the board's smallest. Whole pixels, as the board is drawn.
    fn side(self) -> Option<Pixels> {
        let (row, stack_width) = (self.row?, self.stack_width?);
        let side = row.height.min(row.width - stack_width - px(STACK_GAP));
        Some(side.max(px(MIN_FRAMED_PIXELS)).floor())
    }
}

/// An invisible layer over its parent that records the parent's bounds with `record`
/// once laid out, and draws the window again when they changed, so a layout that
/// depends on them settles in the next frame.
fn measure(
    layout: &Rc<Cell<BesideLayout>>,
    record: impl Fn(&mut BesideLayout, Bounds<Pixels>) + 'static,
) -> impl IntoElement {
    let layout = Rc::clone(layout);
    canvas(
        move |bounds, window, _| {
            let mut next = layout.get();
            record(&mut next, bounds);
            if next != layout.get() {
                layout.set(next);
                window.refresh();
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_full()
}

/// The largest square with whole-pixel sides and corner that fits centered in `bounds`.
fn centered_square(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let side = bounds.size.width.min(bounds.size.height).floor();
    let origin = point(
        (bounds.left() + (bounds.size.width - side) / 2.0).floor(),
        (bounds.top() + (bounds.size.height - side) / 2.0).floor(),
    );
    Bounds::new(origin, size(side, side))
}
