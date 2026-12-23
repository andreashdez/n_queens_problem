//! The board on screen: hovering names a square, clicking a queen inspects it, A
//! jumps between attacked queens, scrolling zooms around the pointer, dragging pans,
//! and double-clicking shows the whole board again.

use std::{cell::Cell, rc::Rc};

use gpui::{
    Bounds, BoxShadow, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, Role, ScrollEvent, Size, Window, canvas, div, fill, point, prelude::*, px, rgb,
    rgba, size,
};
use n_queens_problem::{ga::StopReason, run::Progress};

use super::{
    NQueensApp, SCROLL_LINE, Speed, ZOOM_PER_PIXEL, inspector::INSPECTOR_HEIGHT, solver_label,
    toolbar::TOOLBAR_HEIGHT,
};
use crate::gui::{
    board::{self, BoardView, Viewport},
    theme::Theme,
    widgets::board_size,
};

/// The smallest side the board shrinks to in a short window; it grows to fill a
/// larger one.
const MIN_FRAMED_PIXELS: f32 = 366.0;
const BORDER: f32 = 5.0;
const FRAME_RADIUS: f32 = 10.0;
const LABEL_WIDTH: f32 = 34.0;
const LABEL_HEIGHT: f32 = 20.0;
/// The gap between the stats stack and the board beside it.
pub(super) const STACK_GAP: f32 = 16.0;
/// The gap between the control bar, the board, and a stats row under it.
pub(super) const GAP: f32 = 16.0;
/// How far the pointer may move with the button down and still click a square.
const DRAG_THRESHOLD: f32 = 4.0;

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
        self.displayed()
            .map_or(&[], |progress| progress.board.get_positions())
    }

    /// The part of the board in view. A zoom made for another board size shows the
    /// whole board instead.
    pub(super) fn viewport(&self) -> Viewport {
        self.board_zoom
            .filter(|zoom| zoom.size == self.config.size)
            .unwrap_or_else(|| Viewport::full(self.config.size))
    }

    pub(super) fn set_viewport(&mut self, viewport: Viewport) {
        if viewport.is_full() {
            self.map_drag = None;
        }
        self.board_zoom = (!viewport.is_full()).then_some(viewport);
        self.hovered_square = None;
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

    pub(super) fn leave_board(&mut self, cx: &mut Context<Self>) {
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
        self.set_viewport(Viewport::full(self.config.size));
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

    pub(super) fn select_attacked_queen(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.select_queen(forward, |conflicts| conflicts > 0, cx);
    }

    /// Inspects the next queen `accept` takes, by its number of attackers, to the right
    /// of the selection, or to the left unless `forward`, wrapping around. A zoomed-in
    /// view moves to show it.
    pub(super) fn select_queen(
        &mut self,
        forward: bool,
        accept: impl Fn(u32) -> bool,
        cx: &mut Context<Self>,
    ) {
        let Some(progress) = self.displayed() else {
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
            .find(|column| accept(conflicts[*column]))
        else {
            return;
        };
        self.inspect_column(column, cx);
    }

    /// Single steps and slow playback leave time for a slide. Dense boards
    /// and fast playback only animate the frame on a successful solve.
    pub(super) fn animate_report(&mut self, progress: &Progress, cx: &Context<Self>) {
        if !cx.reduce_motion() {
            let animate_pieces = (!self.is_playing() || self.playback_speed() == Speed::Slow)
                && self
                    .square_side()
                    .is_some_and(|side| side >= board::MIN_QUEEN_SQUARE);
            let now = cx.background_executor().now();
            self.animate_stats(progress, now);
            self.board_motion
                .advance(self.progress.as_ref(), progress, animate_pieces, now);
        }
    }

    fn board_prompt(&self, theme: &Theme) -> Option<Div> {
        let shortcut = |key: &'static str, action: &'static str| {
            div()
                .flex()
                .gap_1()
                .items_center()
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(rgb(theme.button))
                        .border_1()
                        .border_color(rgb(theme.muted_text).alpha(0.35))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(key),
                )
                .child(action)
        };
        let message = if self.timeline.unavailable {
            "Board unavailable".to_owned()
        } else if self.timeline.loading() {
            "Reconstructing board…".to_owned()
        } else if self.progress.is_none() && self.is_idle() && self.error.is_none() {
            format!(
                "{} · {}",
                board_size(self.config.size),
                solver_label(self.config.solver)
            )
        } else {
            return None;
        };
        let colors = self.board_theme.colors();
        let card = div()
            .debug_selector(|| "board-prompt".into())
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .px_5()
            .py_4()
            .rounded_xl()
            .shadow_md()
            .border_1()
            .border_color(rgb(theme.text).alpha(0.12))
            .bg(rgb(theme.panel).alpha(0.95))
            .text_color(rgb(theme.text))
            .text_sm()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(
                        div()
                            .rounded_md()
                            .p_1()
                            .bg(rgb(colors.light))
                            .child(board::queen_preview(self.board_options.style, colors)),
                    )
                    .child(message),
            )
            .child(div().flex().gap_4().items_center().text_xs().map(|row| {
                if self.timeline.inspecting() {
                    row.child(shortcut("Esc", "Return to latest"))
                } else {
                    row.child(shortcut("Space", "Run"))
                        .child(shortcut("→", "Step"))
                }
            }));
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .when(self.board_options.coordinates, |layer| {
                    layer.pl(px(LABEL_WIDTH)).pt(px(LABEL_HEIGHT))
                })
                .flex()
                .items_center()
                .justify_center()
                .child(card),
        )
    }

    fn board_canvas(
        &mut self,
        hovered: Option<(usize, usize)>,
        attackers: Vec<usize>,
        has_keys: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let placeholder = self.board_prompt(theme);
        if cx.reduce_motion() {
            self.reset_motion();
        }
        let now = cx.background_executor().now();
        let animate =
            !cx.reduce_motion() && (!self.is_playing() || self.playback_speed() == Speed::Slow);
        let selected = self.board_motion.focus(self.selected_queen, now, animate);
        let attackers = if selected == self.selected_queen {
            attackers
        } else {
            selected.map_or_else(Vec::new, |column| {
                board::attackers(self.positions(), column)
            })
        };
        let options = self.board_options;
        let viewport = self.viewport();
        let shaded = self.overlays.threats
            && self.displayed().is_some()
            && board::threats::visible(viewport);
        let board = BoardView {
            animation: self.board_motion.frame(now),
            viewport,
            progress: self.displayed().cloned(),
            selected,
            options,
            attackers,
            overlays: self.overlays,
            hovered,
            theme,
            colors: if shaded {
                self.board_theme.colors_over_threats()
            } else {
                self.board_theme.colors()
            },
        };
        let board_bounds = Rc::clone(&self.board_bounds);
        self.bind_board_keys(div().id("board"), cx)
            .debug_selector(|| "board".to_owned())
            .role(Role::Image)
            .aria_label(self.board_description())
            .when_some(hovered.filter(|_| has_keys), |area, square| {
                area.aria_value(self.describe_square(square))
            })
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
                        let frame = board_frame(bounds, options.coordinates);
                        let squares = frame.inset(px(BORDER));
                        board_bounds.set(Some(squares));
                        (frame, squares)
                    },
                    move |_, (frame, squares), window, cx| {
                        paint_board(&board, frame, squares, window, cx);
                        if has_keys {
                            let ring = board::ring(frame, px(2.0), board.theme.changed_text);
                            window.paint_quad(ring.corner_radii(px(FRAME_RADIUS)));
                        }
                    },
                )
                .size_full(),
            )
            .children(placeholder)
    }

    /// The board under its toolbar, as wide as the board, with `stats` beside
    /// or under it. The board is the largest square the area leaves; all stand at the
    /// area's top, centered across it.
    pub(super) fn render_board(
        &mut self,
        stats: Stats,
        theme: &'static Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let has_keys = self.board_has_keys(window);
        let hovered = if has_keys {
            Some(self.cursor())
        } else {
            self.pointed_square()
        };
        let attackers = self.selected_queen.map_or_else(Vec::new, |column| {
            board::attackers(self.positions(), column)
        });
        // Until the area and stats are measured, as in the first frame, the bar and
        // board fill the area and the board narrows to a square in it.
        let layout = self.board_layout.get();
        let beside = matches!(stats, Stats::Beside(_));
        let side = layout.side(beside);
        let bar = self.render_bar(side, theme, cx);
        let (Stats::Beside(stats) | Stats::Below(stats)) = stats;
        let stats = stats
            .relative()
            .child(measure(&self.board_layout, |layout, bounds| {
                layout.stats = Some(bounds.size);
            }));
        let inspector = self.render_inspector(hovered, &attackers, side, has_keys, theme, cx);
        let area = self.board_canvas(hovered, attackers, has_keys, theme, cx);
        let board_column = div().flex().flex_col();
        let column = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(GAP))
            .map(|column| match side {
                Some(side) => column.child(bar.w(side)).child(
                    board_column
                        .w(side)
                        .child(area.size(side).flex_shrink_0())
                        .child(inspector),
                ),
                None => column.flex_1().h_full().child(bar.w_full()).child(
                    board_column
                        .flex_1()
                        .w_full()
                        .child(area.flex_1().w_full())
                        .child(inspector),
                ),
            });
        // Everything stands at the top of the area; a stack beside the board starts
        // level with the board, under the bar, and is as tall as the board.
        let (stack, column) = if beside {
            let stack = match side {
                Some(side) => stats.mt(px(TOOLBAR_HEIGHT + GAP)).h(side),
                None => stats.h_full(),
            };
            (Some(stack), column)
        } else {
            (None, column.child(stats))
        };
        div()
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .flex()
            .justify_center()
            .items_start()
            .gap(px(STACK_GAP))
            .child(measure(&self.board_layout, |layout, bounds| {
                layout.area = Some(bounds.size);
            }))
            .children(stack)
            .child(column)
    }
}

fn paint_board(
    board: &BoardView,
    frame: Bounds<Pixels>,
    squares: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut gpui::App,
) {
    let solved = board
        .progress
        .as_deref()
        .is_some_and(|p| p.stop_reason == Some(StopReason::Solved));
    let frame_color = if solved {
        board.colors.solved
    } else {
        board.colors.frame
    };
    if board.animation.active() {
        window.request_animation_frame();
    }
    let radius = px(FRAME_RADIUS);
    let shadow = BoxShadow::new(px(0.0), px(4.0), rgb(board.colors.frame).alpha(0.23).into())
        .blur_radius(px(11.0));
    let contact = BoxShadow::new(px(0.0), px(1.0), rgba(0x0000_0024).into()).blur_radius(px(3.0));
    window.paint_drop_shadows(frame, radius.into(), &[shadow, contact]);
    if solved && let Some(pulse) = board.animation.pulse {
        let glow = BoxShadow::new(
            px(0.0),
            px(0.0),
            rgb(frame_color).alpha(0.38 * pulse).into(),
        )
        .blur_radius(px(10.0))
        .spread_radius(px(3.0 * pulse));
        window.paint_drop_shadows(frame, radius.into(), &[glow]);
    }
    window.paint_quad(fill(frame, rgb(frame_color)).corner_radii(radius));
    board.paint(squares, window, cx);
    // Draw over the clipped board so the inner corners stay round
    // even when a zoomed square or selection reaches an edge.
    window.paint_quad(board::ring(frame, px(BORDER), frame_color).corner_radii(px(FRAME_RADIUS)));
    window.paint_quad(
        board::ring(squares.dilate(px(1.0)), px(1.0), board.colors.light)
            .border_color(rgb(board.colors.light).alpha(0.55))
            .corner_radii(px(FRAME_RADIUS - BORDER + 1.0)),
    );
    window.paint_inset_shadows(
        squares,
        px(FRAME_RADIUS - BORDER).into(),
        &[BoxShadow::new(px(0.0), px(1.0), rgba(0x0000_0033).into())
            .blur_radius(px(3.0))
            .inset()],
    );
}

/// Where the stats go: in a stack beside the board, or in a row under it.
pub(super) enum Stats {
    Beside(Div),
    Below(Div),
}

/// What the last frame measured of the area the board shares with its control bar and
/// the stats, to size the board as the largest square left.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct BoardLayout {
    area: Option<Size<Pixels>>,
    pub(super) map: Bounds<Pixels>,
    stats: Option<Size<Pixels>>,
}

impl BoardLayout {
    /// The board's side: the height the bar, and stats under the board, leave, or the
    /// width stats beside it leave if less, and never under the board's smallest.
    /// Whole pixels, as the board is drawn.
    fn side(self, beside: bool) -> Option<Pixels> {
        let (area, bar, stats) = (self.area?, px(TOOLBAR_HEIGHT), self.stats?);
        let (width, height) = if beside {
            (
                area.width - stats.width - px(STACK_GAP),
                area.height - bar - px(GAP),
            )
        } else {
            (area.width, area.height - bar - stats.height - px(2.0 * GAP))
        };
        Some(
            (height - px(INSPECTOR_HEIGHT))
                .min(width)
                .max(px(MIN_FRAMED_PIXELS))
                .floor(),
        )
    }
}

/// An invisible layer over its parent that records the parent's bounds with `record`
/// once laid out, and draws the window again when they changed, so a layout that
/// depends on them settles in the next frame.
fn measure(
    layout: &Rc<Cell<BoardLayout>>,
    record: impl Fn(&mut BoardLayout, Bounds<Pixels>) + 'static,
) -> impl IntoElement {
    let layout = Rc::clone(layout);
    canvas(
        move |bounds, window, _| {
            let mut next = layout.get();
            record(&mut next, bounds);
            if next != layout.get() {
                layout.set(next);
                // refresh() ignores invalidations during layout. Schedule a
                // frame so a paused board also settles without further input.
                window.request_animation_frame();
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_full()
}

/// Reserve the axes before centering. Painting, zooming and hit testing all
/// use the same inset playing surface, never the label gutters.
fn board_frame(mut bounds: Bounds<Pixels>, coordinates: bool) -> Bounds<Pixels> {
    if coordinates {
        bounds.origin += point(px(LABEL_WIDTH), px(LABEL_HEIGHT));
        bounds.size.width -= px(LABEL_WIDTH);
        bounds.size.height -= px(LABEL_HEIGHT);
    }
    let side = bounds.size.width.min(bounds.size.height).floor();
    let origin = point(
        (bounds.left() + (bounds.size.width - side) / 2.0).floor(),
        (bounds.top() + (bounds.size.height - side) / 2.0).floor(),
    );
    Bounds::new(origin, size(side, side))
}
