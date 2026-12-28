//! A whole-board navigator in the stats column, outside the playable squares.

use std::rc::Rc;

use gpui::{
    Bounds, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, canvas, div,
    fill, point, prelude::*, px, rgb, size,
};

use super::{Hinted, NQueensApp, Theme, Viewport};
use crate::gui::board::{self, BoardFrame, BoardView};

/// Even an eight-square view of a 5000-square board needs a visible handle.
fn handle(view: Viewport, map: Bounds<Pixels>) -> Bounds<Pixels> {
    let unit = map.size.width / f32::from(view.size);
    let side = (unit * view.span).max(px(5.0));
    let offset = |start: f32| {
        (unit * (start + view.span / 2.0) - side / 2.0).clamp(px(0.0), map.size.width - side)
    };
    Bounds::new(
        map.origin + point(offset(view.left), offset(view.top)),
        size(side, side),
    )
}

#[derive(Clone, Copy)]
pub(super) struct MapDrag {
    start: Point<Pixels>,
    view: Viewport,
    scale: f32,
}

impl MapDrag {
    fn begin(view: Viewport, map: Bounds<Pixels>, start: Point<Pixels>) -> Self {
        let scale = f32::from(view.size) / f32::from(map.size.width);
        // Grab the rectangle wherever it was pressed. Elsewhere, jump to the
        // pointer first and allow the same press to continue as a drag.
        let view = if handle(view, map).contains(&start) {
            view
        } else {
            let at = start - map.origin;
            view.pan(
                f32::from(at.x).mul_add(scale, -view.span / 2.0) - view.left,
                f32::from(at.y).mul_add(scale, -view.span / 2.0) - view.top,
            )
        };
        Self { start, view, scale }
    }

    fn moved(self, position: Point<Pixels>) -> Viewport {
        let delta = position - self.start;
        self.view.pan(
            f32::from(delta.x) * self.scale,
            f32::from(delta.y) * self.scale,
        )
    }
}

impl NQueensApp {
    pub(super) fn minimap(&self, theme: &'static Theme, cx: &Context<Self>) -> impl IntoElement {
        let view = self.viewport();
        let board = BoardView {
            animation: BoardFrame::default(),
            viewport: Viewport::full(view.size),
            progress: self.displayed().cloned(),
            selected: None,
            attackers: Vec::new(),
            moved: Vec::new(),
            overlays: board::Overlays::default(),
            hovered: None,
            theme,
            colors: self.board_theme.colors(),
            options: super::BoardOptions {
                coordinates: false,
                guides: false,
                badges: false,
                ..self.board_options
            },
        };
        let layout = Rc::clone(&self.board_layout);
        div()
            .id("minimap")
            .debug_selector(|| "minimap".to_owned())
            .size(px(104.0))
            .flex_shrink_0()
            .cursor_crosshair()
            .hint(theme, "Click to center the board or drag the blue outline")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let drag = MapDrag::begin(view, this.board_layout.get().map, event.position);
                    this.set_viewport(drag.view);
                    this.map_drag = Some(drag);
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    move |bounds, _, _| {
                        let mut measured = layout.get();
                        measured.map = bounds;
                        layout.set(measured);
                    },
                    move |bounds, (), window, cx| {
                        board.paint(bounds, window, cx);
                        let frame = handle(view, bounds);
                        window.paint_quad(board::ring(bounds, px(1.0), board.colors.frame));
                        // The outline is as bright as attacked queens, so set it off from them.
                        let rim = frame.dilate(px(1.0)).intersect(&bounds);
                        window.paint_quad(board::ring(rim, px(1.0), board.colors.rim));
                        window.paint_quad(fill(frame, rgb(board.colors.selection).alpha(0.16)));
                        window.paint_quad(board::ring(frame, px(2.0), board.colors.selection));
                    },
                )
                .size_full(),
            )
    }

    /// Continue tracking beyond the map edges, without scrubbing the charts.
    pub(super) fn map_overlay(drag: MapDrag, cx: &Context<Self>) -> Div {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .cursor_crosshair()
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    let next = drag.moved(event.position);
                    if next != this.viewport() {
                        this.set_viewport(next);
                        cx.notify();
                    }
                } else {
                    this.end_map_drag(cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_map_drag(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_map_drag(cx)),
            )
    }

    fn end_map_drag(&mut self, cx: &mut Context<Self>) {
        self.map_drag = None;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiny_view_can_be_grabbed_off_center_and_dragged_to_the_edges() {
        let bounds = Bounds::new(point(px(10.), px(20.)), size(px(100.), px(100.)));
        let view = Viewport::full(5000).zoom(point(0.5, 0.5), 0.001);
        let grip = handle(view, bounds);
        let press = grip.origin + point(px(1.), px(1.));
        let drag = MapDrag::begin(view, bounds, press);
        assert_eq!(drag.moved(press), view);
        let corner = drag.moved(bounds.bottom_right() + point(px(10.), px(10.)));
        assert!(corner.contains_square(4999, 4999));
        assert_eq!(handle(corner, bounds).bottom_right(), bounds.bottom_right());
        let jump = MapDrag::begin(corner, bounds, bounds.origin);
        assert_eq!(jump.view, view.centered_on(0, 0));
    }
}
