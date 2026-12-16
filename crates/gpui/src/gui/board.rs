//! Paints the chessboard and its queens straight onto a canvas, and explains which
//! queens attack the one being inspected.
//!
//! One canvas instead of one element per square keeps large boards cheap, and the
//! dark squares go out as one path: each painted quad costs gpui's scene a sorted
//! insertion, so a 100×100 board's 5,000 dark squares as quads took about 3 ms a frame.
//! Boards too fine for a visible checker pattern skip the dark squares and paint their
//! queens as square markers, one path per color. Boards finer than the screen, up to
//! 5,000×5,000, where markers of every queen would only make noise, paint safe
//! queens as single pixels under a heatmap of where the attacked queens are. A
//! [`Viewport`] zooms in on part of the board, and only the squares in view are painted.

mod connections;
mod motion;
pub(super) mod threats;

pub use motion::{BoardFrame, BoardMotion};
use std::{ops::Range, rc::Rc};

use gpui::{
    App, Background, BorderStyle, Bounds, ContentMask, PathBuilder, Pixels, Point, ShapedLine,
    SharedString, TextAlign, TextRun, TransformationMatrix, Window, fill, point, px, quad, rgb,
    rgba, size, transparent_black,
};
use n_queens_problem::run::Progress;

use super::theme::{BoardColors, Theme};

/// Both the board and the icon generator use the same Bold queen. GPUI
/// caches each SVG alpha mask by name and size, independently of its tint.
const QUEEN: &[u8] = include_bytes!("../../../../assets/queen.svg");
const QUEEN_OUTLINE: &[u8] = concat!(
    r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" stroke="black" stroke-width="2.4">"#,
    include_str!("../../../../assets/queen.svg"),
    "</svg>"
).as_bytes();
/// Below this many pixels per square, a queen is drawn as a dot.
pub const MIN_QUEEN_SQUARE: f32 = 14.0;
/// Below this many pixels per square, attacked queens show no conflict count.
const MIN_BADGE_SQUARE: f32 = 28.0;
/// A queen dot's diameter relative to its square.
const DOT_SCALE: f32 = 0.6;
/// The smallest queen dot, in pixels, that gets a rim.
const MIN_RIMMED_DOT: f32 = 4.0;
/// Below this many pixels per square, the board shows no checker pattern and queens
/// are square markers instead of dots.
const MIN_CHECKER_SQUARE: f32 = 3.0;
/// A queen marker's smallest side in pixels, however fine the board.
const MIN_MARKER: f32 = 2.0;
/// Below this many pixels per square, attacked queens show as a heatmap.
pub const MIN_MARKER_SQUARE: f32 = 1.0;
/// The side of a heatmap cell, in pixels.
const HEAT_CELL: f32 = 8.0;
/// The heatmap's shades of the attacked-queen color, as alpha, from the cells with
/// the fewest attacked queens to the fullest. Each shade is one path.
const HEAT_ALPHAS: [u32; 4] = [0x66, 0x99, 0xcc, 0xff];
/// The smallest box a hover, selection, or attacker ring outlines, in pixels.
const MIN_RING: f32 = 8.0;
/// A conflict-count badge's diameter relative to its square.
const BADGE_SCALE: f32 = 0.29;
const IVORY: u32 = 0xfa_e8_cb;
/// Above this size only the inspected queen's connections are drawn.
pub const MAX_CONNECTION_SIZE: u16 = 64;
/// The fewest squares across a zoomed-in board.
const MIN_SPAN: f32 = 8.0;

/// The part of the board in view: `span` squares across and down, from the square
/// coordinates `left` and `top`. The whole board is in view unless zoomed in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    /// The board size this viewport was made for.
    pub size: u16,
    pub left: f32,
    pub top: f32,
    pub span: f32,
}

impl Viewport {
    pub fn full(size: u16) -> Self {
        Self {
            size,
            left: 0.0,
            top: 0.0,
            span: f32::from(size.max(1)),
        }
    }

    fn squares(self) -> usize {
        usize::from(self.size.max(1))
    }

    pub fn is_full(self) -> bool {
        self.span >= f32::from(self.size.max(1))
    }

    /// Scales the span by `factor` around `anchor`, a point on the board as fractions
    /// of its side, so the square under the pointer stays put. A factor below one
    /// zooms in, down to [`MIN_SPAN`] squares across.
    pub fn zoom(self, anchor: Point<f32>, factor: f32) -> Self {
        let whole = f32::from(self.size.max(1));
        let span = (self.span * factor).clamp(MIN_SPAN.min(whole), whole);
        Self {
            left: anchor.x.mul_add(self.span - span, self.left),
            top: anchor.y.mul_add(self.span - span, self.top),
            span,
            ..self
        }
        .clamped()
    }

    /// Moves the view by `columns` and `rows` squares, staying on the board.
    pub fn pan(self, columns: f32, rows: f32) -> Self {
        Self {
            left: self.left + columns,
            top: self.top + rows,
            ..self
        }
        .clamped()
    }

    /// The view moved to center the square at `(column, row)`, as far as the board's
    /// edges allow.
    pub fn centered_on(self, column: usize, row: usize) -> Self {
        let half = self.span / 2.0;
        Self {
            left: as_f32(column) + 0.5 - half,
            top: as_f32(row) + 0.5 - half,
            ..self
        }
        .clamped()
    }

    fn clamped(self) -> Self {
        let last = f32::from(self.size.max(1)) - self.span;
        Self {
            left: self.left.clamp(0.0, last),
            top: self.top.clamp(0.0, last),
            ..self
        }
    }

    /// Whether the whole square is visible, including its inspection ring.
    pub fn contains_square(self, column: usize, row: usize) -> bool {
        let inside = |index, start| {
            let at = as_f32(index);
            at >= start && at + 1.0 <= start + self.span
        };
        inside(column, self.left) && inside(row, self.top)
    }

    /// The squares at least partly in view along one side, from `start`.
    fn visible(self, start: f32) -> Range<usize> {
        let end = floor_index((start + self.span).ceil()).min(self.squares());
        floor_index(start)..end
    }
}

/// Where the edge before square `index` lies, in whole pixels from the view's edge,
/// for a view starting at square `start` with squares `side` pixels wide. Rounding
/// lets neighbouring squares share an edge without gaps or overlaps.
fn edge(index: usize, start: f32, side: f32) -> f32 {
    ((as_f32(index) - start) * side).round()
}

/// Optional layers for the main board. The minimap always uses the plain view.
#[derive(Clone, Copy, Default)]
pub struct Overlays {
    pub all_conflicts: bool,
    pub threats: bool,
}

/// What the board shows: the run's best board, with each queen's conflict count, and
/// what the user is pointing at.
pub struct BoardView {
    pub animation: BoardFrame,
    pub viewport: Viewport,
    /// `None` shows an empty board.
    pub progress: Option<Rc<Progress>>,
    /// The column of the queen being inspected.
    pub selected: Option<usize>,
    /// The inspector's list of attacking columns for the current selection.
    pub attackers: Vec<usize>,
    pub overlays: Overlays,
    /// The square under the pointer, as `(column, row)`.
    pub hovered: Option<(usize, usize)>,
    pub theme: &'static Theme,
    pub colors: BoardColors,
}

impl BoardView {
    /// The queen rows by column.
    fn positions(&self) -> &[u16] {
        self.progress
            .as_deref()
            .map_or(&[], |progress| progress.board.get_positions())
    }

    /// Each queen's conflict count, by column.
    fn conflicts(&self) -> &[u32] {
        self.progress
            .as_deref()
            .map_or(&[], |progress| progress.board.get_conflicts())
    }

    pub fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        // Squares partly in view, and rings around them, stop at the board's frame.
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.paint_in_view(bounds, window, cx);
        });
    }

    fn paint_in_view(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let view = self.viewport;
        let squares = view.squares();
        let width: f32 = bounds.size.width.into();
        let side = width / view.span;
        let square = |column: usize, row: usize| {
            let (left, right) = (
                edge(column, view.left, side),
                edge(column + 1, view.left, side),
            );
            let (top, bottom) = (edge(row, view.top, side), edge(row + 1, view.top, side));
            Bounds::new(
                point(bounds.left() + px(left), bounds.top() + px(top)),
                size(px(right - left), px(bottom - top)),
            )
        };
        let columns = view.visible(view.left);
        let rows = view.visible(view.top);
        let in_view =
            |(column, row): &(usize, usize)| columns.contains(column) && rows.contains(row);
        let theme = self.theme;

        window.paint_quad(fill(bounds, rgb(self.colors.light)));
        if side >= MIN_CHECKER_SQUARE {
            let dark = rows.clone().flat_map(|row| {
                columns
                    .clone()
                    .filter(move |column| (row + column) % 2 == 1)
                    .map(move |column| square(column, row))
            });
            paint_rects(dark, rgb(self.colors.dark), window);
        }

        let positions = self.positions();
        if self.overlays.threats && !positions.is_empty() && threats::visible(view) {
            threats::paint(positions, view, side, square, window);
        }
        let piece = |column, row| self.piece_bounds(column, row, side, &rows, square);
        let selected = self.selected.and_then(|column| {
            let row = usize::from(*positions.get(column)?);
            (row < squares).then_some((column, row))
        });
        let focus =
            selected.map(|(column, row)| (column, row, focus_bounds(piece(column, row), side)));
        if let Some((column, row, focus)) = focus {
            let tinted = diagonals(squares, column, row)
                .filter(in_view)
                .map(|(x, y)| square(x, y));
            self.paint_diagonals(tinted, side, window);
            if side >= MIN_QUEEN_SQUARE {
                window.paint_quad(
                    fill(focus, rgb(theme.selection).alpha(0.19)).corner_radii(corner(side)),
                );
            }
        }
        connections::paint(
            self,
            bounds,
            |column| piece(column, usize::from(positions[column])).center(),
            window,
        );
        if let Some((column, row)) = self.hovered.filter(|(column, row)| {
            *column < squares && *row < squares && selected != Some((*column, *row))
        }) {
            let hovered = at_least(square(column, row), px(MIN_RING));
            window.paint_quad(ring(hovered, px(2.0), self.colors.frame));
        }

        let conflicts = self.conflicts();
        let queens: Vec<_> = positions
            .iter()
            .enumerate()
            .map(|(column, row)| (column, usize::from(*row)))
            .filter(in_view)
            .map(|(column, row)| {
                let conflicts = conflicts.get(column).copied().unwrap_or(0);
                (column, piece(column, row), conflicts)
            })
            .collect();
        let badge = (side >= MIN_BADGE_SQUARE).then(|| px((side * BADGE_SCALE).clamp(11.0, 32.0)));
        if side >= MIN_QUEEN_SQUARE {
            self.paint_queens(&queens, badge, window, cx);
        } else if side >= MIN_CHECKER_SQUARE {
            self.paint_dots(&queens, px(side * DOT_SCALE), window);
        } else if side >= MIN_MARKER_SQUARE {
            self.paint_markers(&queens, window);
        } else {
            self.paint_heatmap(bounds, &queens, window);
        }

        if let Some((_, _, focus)) = focus {
            self.paint_rings(&queens, focus, side, window);
        }
        if let Some(diameter) = badge {
            paint_badges(&queens, diameter, theme, window, cx);
        }
    }

    fn paint_rings(
        &self,
        queens: &[(usize, Bounds<Pixels>, u32)],
        focus: Bounds<Pixels>,
        side: f32,
        window: &mut Window,
    ) {
        let width = px((side * 0.06).clamp(1.0, 3.0));
        for attacker in &self.attackers {
            // Visible queens retain column order even as they slide between rows.
            if let Ok(index) = queens.binary_search_by_key(attacker, |queen| queen.0) {
                let bounds = focus_bounds(queens[index].1, side);
                window.paint_quad(
                    ring(bounds, width, self.theme.attacked_queen).corner_radii(corner(side)),
                );
            }
        }
        window.paint_quad(ring(focus, width, self.theme.selection).corner_radii(corner(side)));
    }

    /// The badge and attacker outline move with the piece. A zoomed view never
    /// slides a queen in from outside the board.
    fn piece_bounds(
        &self,
        column: usize,
        row: usize,
        side: f32,
        rows: &Range<usize>,
        square: impl Fn(usize, usize) -> Bounds<Pixels>,
    ) -> Bounds<Pixels> {
        let mut bounds = square(column, row);
        if side >= MIN_QUEEN_SQUARE
            && let Some((previous, remaining)) = &self.animation.slide
            && let Some(&from) = previous.board.get_positions().get(column)
            && rows.contains(&row)
            && rows.contains(&usize::from(from))
        {
            let origin = square(column, usize::from(from));
            bounds.origin.y += (origin.top() - bounds.top()) * *remaining;
        }
        bounds
    }

    fn paint_diagonals(
        &self,
        squares: impl Iterator<Item = Bounds<Pixels>>,
        side: f32,
        window: &mut Window,
    ) {
        let tint = rgba(self.theme.diagonal);
        if side < MIN_QUEEN_SQUARE {
            // Keep the single batched path and at least one pixel per square at low zoom.
            paint_rects(squares.map(|rect| at_least(rect, px(1.0))), tint, window);
            return;
        }
        let feather = px((side * 0.04).clamp(1.0, 3.0));
        for rect in squares {
            window.paint_quad(fill(rect, tint.opacity(0.38)).corner_radii(corner(side)));
            window.paint_quad(
                fill(rect.inset(feather), tint.opacity(0.62)).corner_radii(corner(side) - feather),
            );
        }
    }

    /// A small shadow and a continuous ivory outline keep the crown legible
    /// on both square colors. The shape stays the same when a conflict changes.
    fn paint_queens(
        &self,
        queens: &[(usize, Bounds<Pixels>, u32)],
        badge: Option<Pixels>,
        window: &mut Window,
        cx: &App,
    ) {
        for (column, square, conflicts) in queens {
            if let Some((_, opacity)) = self.animation.resolved.iter().find(|(x, _)| x == column) {
                let side = f32::from(square.size.width);
                window.paint_quad(
                    fill(
                        focus_bounds(*square, side),
                        rgb(0x54_ea_95).alpha(0.46 * opacity),
                    )
                    .corner_radii(corner(side))
                    .border_widths(px(1.5))
                    .border_color(rgb(0x0b_74_49).alpha(0.85 * opacity)),
                );
            }
            let ink = if *conflicts > 0 {
                self.theme.attacked_queen
            } else {
                self.theme.queen
            };
            let icon = icon_bounds(*square, *conflicts, badge);
            let drop = (icon.size.height * 0.025).clamp(px(0.5), px(2.0));
            let shadow = icon + point(px(0.0), drop);
            for (bounds, name, svg, color) in [
                (shadow, "queen-outline", QUEEN_OUTLINE, rgba(0x211c_1a38)),
                (icon, "queen-outline", QUEEN_OUTLINE, rgb(IVORY)),
                (icon, "queen", QUEEN, rgb(ink)),
            ] {
                if let Err(error) = window.paint_svg(
                    bounds,
                    name.into(),
                    Some(svg),
                    TransformationMatrix::default(),
                    color.into(),
                    cx,
                ) {
                    log::warn!("could not paint queen: {error}");
                }
            }
        }
    }

    /// Every dot gets the same `diameter`, though rounding makes squares differ by a
    /// pixel. Dots large enough get a rim of the light-square color, for contrast on
    /// dark squares.
    fn paint_dots(
        &self,
        queens: &[(usize, Bounds<Pixels>, u32)],
        diameter: Pixels,
        window: &mut Window,
    ) {
        let rim = if diameter >= px(MIN_RIMMED_DOT) {
            px(1.0)
        } else {
            px(0.0)
        };
        for (_, square, conflicts) in queens {
            let color = if *conflicts > 0 {
                self.theme.attacked_queen
            } else {
                self.theme.queen
            };
            let dot = Bounds::new(
                point(
                    square.left() + (square.size.width - diameter) / 2.0,
                    square.top() + (square.size.height - diameter) / 2.0,
                ),
                size(diameter, diameter),
            );
            window.paint_quad(
                fill(dot, rgb(color))
                    .corner_radii(diameter / 2.0)
                    .border_widths(rim)
                    .border_color(rgb(self.colors.light)),
            );
        }
    }

    /// Queens as squares of at least [`MIN_MARKER`] pixels, one path per color.
    /// Markers can overlap on boards finer than the screen, so attacked queens go
    /// last to keep conflicts visible.
    fn paint_markers(&self, queens: &[(usize, Bounds<Pixels>, u32)], window: &mut Window) {
        for (attacked, color) in [(false, self.theme.queen), (true, self.theme.attacked_queen)] {
            let mut markers = queens
                .iter()
                .filter(|(_, _, conflicts)| (*conflicts > 0) == attacked)
                .map(|(_, square, _)| at_least(*square, px(MIN_MARKER)))
                .peekable();
            if markers.peek().is_some() {
                paint_rects(markers, rgb(color), window);
            }
        }
    }

    /// Safe queens as single pixels, and over them, cells of [`HEAT_CELL`] pixels
    /// shaded by how many attacked queens they hold relative to the fullest cell.
    fn paint_heatmap(
        &self,
        bounds: Bounds<Pixels>,
        queens: &[(usize, Bounds<Pixels>, u32)],
        window: &mut Window,
    ) {
        let mut safe = queens
            .iter()
            .filter(|(_, _, conflicts)| *conflicts == 0)
            .map(|(_, square, _)| at_least(*square, px(1.0)))
            .peekable();
        if safe.peek().is_some() {
            paint_rects(safe, rgb(self.theme.queen), window);
        }

        let width: f32 = bounds.size.width.into();
        let cells_across = floor_index((width / HEAT_CELL).ceil()).max(1);
        let mut counts = vec![0_u32; cells_across * cells_across];
        for (_, square, _) in queens.iter().filter(|(_, _, conflicts)| *conflicts > 0) {
            let center = square.center() - bounds.origin;
            let cell =
                |offset: Pixels| floor_index(f32::from(offset) / HEAT_CELL).min(cells_across - 1);
            counts[cell(center.y) * cells_across + cell(center.x)] += 1;
        }
        let Some(fullest) = counts.iter().copied().max().filter(|max| *max > 0) else {
            return;
        };
        let cell_bounds = |index: usize| {
            let (x, y) = (index % cells_across, index / cells_across);
            Bounds::new(
                point(
                    bounds.left() + px(as_f32(x) * HEAT_CELL),
                    bounds.top() + px(as_f32(y) * HEAT_CELL),
                ),
                size(px(HEAT_CELL), px(HEAT_CELL)),
            )
        };
        for (shade, alpha) in HEAT_ALPHAS.into_iter().enumerate() {
            let mut cells = counts
                .iter()
                .enumerate()
                .filter(|(_, count)| heat_shade(**count, fullest) == Some(shade))
                .map(|(index, _)| cell_bounds(index))
                .peekable();
            if cells.peek().is_some() {
                let color = (self.theme.attacked_queen << 8) | alpha;
                paint_rects(cells, rgba(color), window);
            }
        }
    }
}

/// The index in [`HEAT_ALPHAS`] of a heatmap cell holding `count` attacked queens
/// when the fullest cell holds `fullest`; `None` for an empty cell. A cell with any
/// attacked queen gets at least the lightest shade.
fn heat_shade(count: u32, fullest: u32) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let shades = HEAT_ALPHAS.len();
    let shade = usize::try_from(count)
        .ok()?
        .saturating_mul(shades)
        .div_ceil(usize::try_from(fullest).ok()?.max(1));
    Some(shade.clamp(1, shades) - 1)
}

/// Leave room for the badge above the right crown tip, or above the whole
/// crown for a wide count. Keep the foot on the same baseline as its neighbors.
fn icon_bounds(square: Bounds<Pixels>, conflicts: u32, badge: Option<Pixels>) -> Bounds<Pixels> {
    let Some(diameter) = badge.filter(|_| conflicts > 0) else {
        return square;
    };
    let side = square.size.height;
    // The SVG's foot is at 86% of its height. The right and center tips
    // are 56% and 70% of its height above that foot, respectively.
    let clearance = if conflicts < 10 { 0.56 } else { 0.70 };
    let available = (side * 0.86 - diameter - px(2.0)) / clearance;
    let shrink = (side - available).max(px(0.0));
    square.inset(shrink / 2.0) + point(px(0.0), shrink * 0.36)
}

fn corner(side: f32) -> Pixels {
    px((side * 0.14).min(8.0))
}

fn focus_bounds(square: Bounds<Pixels>, side: f32) -> Bounds<Pixels> {
    if side >= MIN_QUEEN_SQUARE {
        square.inset(px((side * 0.055).clamp(1.0, 4.0)))
    } else {
        at_least(square, px(MIN_RING))
    }
}

/// Each attacked queen's conflict count at its square's top-right corner,
/// so conflicts read without relying on color.
fn paint_badges(
    queens: &[(usize, Bounds<Pixels>, u32)],
    diameter: Pixels,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) {
    for (_, square, conflicts) in queens.iter().filter(|(_, _, conflicts)| *conflicts > 0) {
        let count = shape(
            &conflicts.to_string(),
            diameter * 0.78,
            theme.on_accent,
            window,
        );
        // Grow into a pill for multi-digit counts, keeping a cream rim on every side.
        let width = diameter
            .max(count.width + diameter * 0.4)
            .min(square.size.width - px(2.0));
        let disc = Bounds::new(
            point(square.right() - width - px(1.0), square.top() + px(1.0)),
            size(width, diameter),
        );
        window.paint_quad(
            fill(disc.dilate(px(1.0)), rgb(IVORY)).corner_radii(diameter / 2.0 + px(1.0)),
        );
        window.paint_quad(fill(disc, rgb(theme.attacked_queen)).corner_radii(diameter / 2.0));
        let origin = point(disc.left() + (width - count.width) / 2.0, disc.top());
        if let Err(error) = count.paint(origin, diameter, TextAlign::Left, None, window, cx) {
            log::warn!("could not paint conflict count: {error}");
        }
    }
}

fn shape(text: &str, font_size: Pixels, color: u32, window: &Window) -> ShapedLine {
    let mut font = window.text_style().font();
    font.weight = gpui::FontWeight::SEMIBOLD;
    let run = TextRun {
        len: text.len(),
        font,
        color: rgb(color).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(SharedString::from(text.to_owned()), font_size, &[run], None)
}

/// An outline drawn inside `bounds`.
pub fn ring(bounds: Bounds<Pixels>, width: Pixels, color: u32) -> gpui::PaintQuad {
    quad(
        bounds,
        px(0.0),
        transparent_black(),
        width,
        rgb(color),
        BorderStyle::Solid,
    )
}

/// `bounds` grown around its center to at least `min` a side.
fn at_least(bounds: Bounds<Pixels>, min: Pixels) -> Bounds<Pixels> {
    let grown = size(bounds.size.width.max(min), bounds.size.height.max(min));
    let center = bounds.center();
    Bounds::new(
        point(center.x - grown.width / 2.0, center.y - grown.height / 2.0),
        grown,
    )
}

/// The given rectangles filled as one path.
fn paint_rects(
    rects: impl Iterator<Item = Bounds<Pixels>>,
    color: impl Into<Background>,
    window: &mut Window,
) {
    let mut path = PathBuilder::fill();
    for rect in rects {
        add_rect(&mut path, rect);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn add_rect(path: &mut PathBuilder, rect: Bounds<Pixels>) {
    let (top_left, bottom_right) = (rect.origin, rect.bottom_right());
    path.move_to(top_left);
    path.line_to(point(bottom_right.x, top_left.y));
    path.line_to(bottom_right);
    path.line_to(point(top_left.x, bottom_right.y));
    path.close();
}

/// The other squares on the two diagonals through `(column, row)`.
fn diagonals(squares: usize, column: usize, row: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..squares)
        .filter(move |x| *x != column)
        .flat_map(move |x| {
            let distance = x.abs_diff(column);
            [row.checked_sub(distance), Some(row + distance)]
                .into_iter()
                .flatten()
                .filter(move |y| *y < squares)
                .map(move |y| (x, y))
        })
}

/// The square at `position`, as `(column, row)`, if it is on the board painted in
/// `bounds` with `view` in view.
pub fn square_at(
    bounds: Bounds<Pixels>,
    view: Viewport,
    position: Point<Pixels>,
) -> Option<(usize, usize)> {
    let side = f32::from(bounds.size.width) / view.span;
    let index = |offset: Pixels, length: Pixels, start: f32| {
        let offset: f32 = offset.into();
        if !(0.0..f32::from(length)).contains(&offset) {
            return None;
        }
        let mut index = floor_index(offset.mul_add(1.0 / side, start));
        // Edges are rounded to whole pixels, which can put the pointer in a neighbour.
        if index > 0 && offset < edge(index, start, side) {
            index -= 1;
        } else if offset >= edge(index + 1, start, side) {
            index += 1;
        }
        (index < view.squares()).then_some(index)
    };
    Some((
        index(position.x - bounds.left(), bounds.size.width, view.left)?,
        index(position.y - bounds.top(), bounds.size.height, view.top)?,
    ))
}

fn share_diagonal(positions: &[u16], a: usize, b: usize) -> bool {
    a.abs_diff(b) == usize::from(positions[a].abs_diff(positions[b]))
}

/// The columns of the queens sharing a diagonal with the queen in `column`.
pub fn attackers(positions: &[u16], column: usize) -> Vec<usize> {
    if column >= positions.len() {
        return Vec::new();
    }
    (0..positions.len())
        .filter(|&other| other != column && share_diagonal(positions, column, other))
        .collect()
}

#[allow(
    clippy::cast_precision_loss,
    reason = "Board sizes are at most 5,000 squares, far inside f32's exact integers."
)]
const fn as_f32(value: usize) -> f32 {
    value as f32
}

/// The index of the square at `value`, a non-negative position in squares.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Positions are clamped to the board, at most 5,000 squares."
)]
const fn floor_index(value: f32) -> usize {
    value.max(0.0).floor() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badges_clear_the_crown_and_keep_the_foot_aligned() {
        for side in [28.0_f32, 31.0, 38.0, 80.0] {
            let square = Bounds::new(point(px(0.0), px(0.0)), size(px(side), px(side)));
            let badge = px((side * BADGE_SCALE).clamp(11.0, 32.0));
            assert_eq!(icon_bounds(square, 0, Some(badge)), square);
            assert_eq!(icon_bounds(square, 1, None), square);
            for (count, tip) in [(1, 0.30), (21, 0.16)] {
                let icon = icon_bounds(square, count, Some(badge));
                assert!(icon.top() + icon.size.height * tip >= badge + px(1.99));
                let foot = icon.top() + icon.size.height * 0.86;
                assert!((foot - square.size.height * 0.86).abs() < px(0.01));
            }
        }
    }

    #[test]
    fn edges_span_the_board_without_gaps() {
        for squares in [4, 7, 32, 100] {
            let view = Viewport::full(u16::try_from(squares).unwrap());
            let side = 560.0 / view.span;
            let edges: Vec<f32> = (0..=squares).map(|index| edge(index, 0.0, side)).collect();
            assert!(edges[0].abs() < f32::EPSILON);
            assert!((edges[squares] - 560.0).abs() < f32::EPSILON);
            assert!(edges.windows(2).all(|pair| pair[1] > pair[0]), "{squares}");
            assert!(
                edges
                    .windows(2)
                    .all(|pair| (pair[1] - pair[0] - side).abs() <= 1.0),
                "{squares}: squares differ by at most a pixel"
            );
        }
    }

    #[test]
    fn square_at_maps_the_pointer_to_a_square() {
        let bounds = Bounds::new(point(px(100.0), px(50.0)), size(px(400.0), px(400.0)));
        let at = |x: f32, y: f32| square_at(bounds, Viewport::full(8), point(px(x), px(y)));
        assert_eq!(at(100.0, 50.0), Some((0, 0)));
        assert_eq!(at(499.0, 449.0), Some((7, 7)));
        assert_eq!(at(160.0, 110.0), Some((1, 1)));
        assert_eq!(
            at(150.0, 50.0),
            Some((1, 0)),
            "an edge belongs to the next square"
        );
        assert_eq!(at(99.0, 60.0), None);
        assert_eq!(at(500.0, 60.0), None);
        assert_eq!(at(200.0, 450.0), None);
    }

    #[test]
    fn square_at_follows_the_zoomed_view() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(400.0), px(400.0)));
        let view = Viewport {
            size: 100,
            left: 40.5,
            top: 10.0,
            span: 8.0,
        };
        let at = |x: f32, y: f32| square_at(bounds, view, point(px(x), px(y)));
        assert_eq!(
            at(0.0, 0.0),
            Some((40, 10)),
            "half of square 40 shows at the left"
        );
        assert_eq!(at(25.0, 49.0), Some((41, 10)));
        assert_eq!(at(399.0, 399.0), Some((48, 17)));
    }

    #[test]
    fn zooming_keeps_the_square_under_the_pointer_and_stays_on_the_board() {
        let full = Viewport::full(100);
        assert!(full.is_full());
        let anchor = point(0.25, 0.75);
        let zoomed = full.zoom(anchor, 0.5);
        assert!((zoomed.span - 50.0).abs() < f32::EPSILON);
        // The anchor's square position is the same before and after.
        let before = anchor.x.mul_add(full.span, full.left);
        let after = anchor.x.mul_add(zoomed.span, zoomed.left);
        assert!((before - after).abs() < 1e-3);
        assert!(!zoomed.is_full());

        let deepest = full.zoom(anchor, 0.0001);
        assert!((deepest.span - MIN_SPAN).abs() < f32::EPSILON);
        assert!(full.zoom(anchor, 0.5).zoom(anchor, 10.0).is_full());

        let panned = zoomed.pan(-1_000.0, 1_000.0);
        assert!(panned.left.abs() < f32::EPSILON);
        assert!((panned.top - 50.0).abs() < f32::EPSILON);

        let corner = zoomed.centered_on(99, 0);
        assert!((corner.left - 50.0).abs() < f32::EPSILON);
        assert!(corner.top.abs() < f32::EPSILON);
        let middle = zoomed.centered_on(49, 49);
        assert!((middle.left - 24.5).abs() < f32::EPSILON);
    }

    #[test]
    fn a_zoomed_view_covers_the_squares_partly_in_it() {
        let view = Viewport {
            size: 100,
            left: 40.5,
            top: 92.0,
            span: 8.0,
        };
        assert_eq!(view.visible(view.left), 40..49);
        assert_eq!(view.visible(view.top), 92..100);
        assert_eq!(Viewport::full(8).visible(0.0), 0..8);
    }

    #[test]
    fn attackers_share_a_diagonal() {
        let positions = [0, 1, 3, 2];
        assert_eq!(attackers(&positions, 0), vec![1]);
        assert_eq!(attackers(&positions, 1), vec![0]);
        assert_eq!(attackers(&positions, 2), vec![3]);
        assert_eq!(attackers(&positions, 9), Vec::<usize>::new());
        let solved = [1, 3, 0, 2];
        assert!((0..4).all(|column| attackers(&solved, column).is_empty()));
    }

    #[test]
    fn at_least_grows_small_bounds_around_their_center() {
        let tiny = Bounds::new(point(px(10.0), px(20.0)), size(px(0.0), px(1.0)));
        let grown = at_least(tiny, px(2.0));
        assert_eq!(grown.size, size(px(2.0), px(2.0)));
        assert_eq!(grown.center(), tiny.center());
        let large = Bounds::new(point(px(10.0), px(20.0)), size(px(5.0), px(5.0)));
        assert_eq!(at_least(large, px(2.0)), large);
    }

    #[test]
    fn diagonals_stay_on_the_board_and_skip_the_square_itself() {
        let squares: Vec<_> = diagonals(4, 1, 1).collect();
        assert_eq!(squares.len(), 5);
        for square in [(0, 0), (0, 2), (2, 0), (2, 2), (3, 3)] {
            assert!(squares.contains(&square), "{square:?}");
        }
        assert_eq!(diagonals(4, 0, 0).count(), 3);
    }

    #[test]
    fn heat_shades_scale_to_the_fullest_cell_and_never_hide_one_attacked_queen() {
        assert_eq!(heat_shade(0, 9), None);
        assert_eq!(
            heat_shade(1, 1_000),
            Some(0),
            "one attacked queen still shows"
        );
        assert_eq!(heat_shade(500, 1_000), Some(1));
        assert_eq!(heat_shade(1_000, 1_000), Some(HEAT_ALPHAS.len() - 1));
    }
}
