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
mod coordinates;
mod motion;
mod pieces;
pub(super) mod threats;

pub use motion::{BoardFrame, BoardMotion};
pub use pieces::queen_preview;
use std::{ops::Range, rc::Rc};

use gpui::{
    App, Background, BorderStyle, Bounds, ContentMask, PathBuilder, Pixels, Point, Rgba,
    ShapedLine, SharedString, TextAlign, TextRun, Window, fill, point, px, quad, rgb, rgba, size,
    transparent_black,
};
use n_queens_problem::run::Progress;

use super::theme::{BoardColors, BoardOptions, Theme};
/// Below this many pixels per square, a queen is drawn as a dot.
pub const MIN_QUEEN_SQUARE: f32 = 14.0;
/// Below this many pixels per square, attacked queens show no conflict count.
const MIN_BADGE_SQUARE: f32 = 26.0;
/// A queen dot's diameter relative to its square.
const DOT_SCALE: f32 = 0.72;
/// The smallest queen dot, in pixels, that gets a rim.
const MIN_RIMMED_DOT: f32 = 4.0;
/// Below this many pixels per square, the board shows no checker pattern and queens
/// are square markers instead of dots.
const MIN_CHECKER_SQUARE: f32 = 3.0;
/// A safe queen marker's side in pixels, however wide its rounded square is. An
/// attacked queen's is one more.
const MARKER: f32 = 2.0;
/// Below this many pixels per square, attacked queens show as a heatmap.
pub const MIN_MARKER_SQUARE: f32 = 1.0;
/// The side of a heatmap cell, in pixels.
const HEAT_CELL: f32 = 8.0;
/// The heatmap's shades of the attacked-queen color, as alpha, from the cells with
/// the fewest attacked queens to the fullest. Each shade is one path.
const HEAT_ALPHAS: [u32; 5] = [0x70, 0x94, 0xb8, 0xdc, 0xff];
/// The smallest box a hover, selection, or attacker ring outlines, in pixels.
const MIN_RING: f32 = 8.0;
/// A conflict-count badge's diameter relative to its square.
const BADGE_SCALE: f32 = 0.26;
/// Where queens moved from and to in the pass on screen, on every board theme.
const MOVED: u32 = 0x00f2_c230;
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

    /// The view moved just far enough to show the square at `(column, row)`.
    pub fn showing(self, column: usize, row: usize) -> Self {
        let shift = |index, start: f32| {
            let before = as_f32(index) - start;
            before.min(0.0) + (before + 1.0 - self.span).max(0.0)
        };
        self.pan(shift(column, self.left), shift(row, self.top))
    }

    /// The square in the middle of the view.
    pub fn center_square(self) -> (usize, usize) {
        let half = self.span / 2.0;
        (floor_index(self.left + half), floor_index(self.top + half))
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
    /// The squares that the pass on screen moved queens from and to.
    pub moved: Vec<(usize, usize)>,
    pub overlays: Overlays,
    /// The square under the pointer, as `(column, row)`.
    pub hovered: Option<(usize, usize)>,
    pub theme: &'static Theme,
    pub colors: BoardColors,
    pub options: BoardOptions,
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
        if self.options.coordinates {
            coordinates::labels(self, bounds, window, cx);
        }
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
        let focus_alpha = self.animation.focus_alpha;

        window.paint_quad(fill(bounds, rgb(self.colors.light)));
        if side >= MIN_CHECKER_SQUARE {
            self.paint_checker(&columns, &rows, side, &square, window);
        }

        if side >= MIN_QUEEN_SQUARE {
            let moved = self.moved.iter().copied().filter(in_view);
            paint_moved(moved.map(|(column, row)| square(column, row)), window);
        }
        let positions = self.positions();
        if self.overlays.threats && !positions.is_empty() && threats::visible(view) {
            threats::paint(positions, view, side, square, window);
        }
        if self.options.guides {
            coordinates::guides(self, bounds, window);
        }
        let piece = |column, row| {
            if side >= MIN_QUEEN_SQUARE {
                let mut cell = queen_cell(view, bounds.origin, side, column, row);
                if let Some((previous, remaining)) = &self.animation.slide
                    && let Some(&from) = previous.board.get_positions().get(column)
                    && rows.contains(&row)
                    && rows.contains(&usize::from(from))
                {
                    cell.origin.y += px((f32::from(from) - as_f32(row)) * side * remaining);
                }
                cell
            } else {
                square(column, row)
            }
        };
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
                    fill(focus, rgb(self.colors.selection).alpha(0.19 * focus_alpha))
                        .corner_radii(corner(side)),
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
            window.paint_quad(
                ring(hovered, px(1.5), self.colors.selection).corner_radii(corner(side)),
            );
        }

        let conflicts = self.conflicts();
        if positions.is_empty() {
            return;
        }
        let mut queens = Vec::with_capacity(columns.len());
        for column in columns {
            let row = usize::from(positions[column]);
            if rows.contains(&row) {
                queens.push((column, piece(column, row), conflicts[column]));
            }
        }
        self.paint_pieces(bounds, &queens, side, window, cx);
        if let Some((_, _, focus)) = focus {
            self.paint_rings(&queens, focus, side, window);
        }
        if self.options.badges && side >= MIN_BADGE_SQUARE {
            self.paint_badges(&queens, side, window, cx);
        }
    }

    /// Draws the queens in as much detail as a square `side` pixels wide has room for.
    fn paint_pieces(
        &self,
        bounds: Bounds<Pixels>,
        queens: &[(usize, Bounds<Pixels>, u32)],
        side: f32,
        window: &mut Window,
        cx: &App,
    ) {
        if side >= MIN_QUEEN_SQUARE {
            self.paint_queens(queens, side, window, cx);
        } else if side >= MIN_CHECKER_SQUARE {
            self.paint_dots(queens, px(side * DOT_SCALE), window);
        } else if side >= MIN_MARKER_SQUARE {
            self.paint_markers(queens, window);
        } else {
            self.paint_heatmap(bounds, queens, window);
        }
    }

    fn paint_checker(
        &self,
        columns: &Range<usize>,
        rows: &Range<usize>,
        side: f32,
        square: &impl Fn(usize, usize) -> Bounds<Pixels>,
        window: &mut Window,
    ) {
        let dark = rows.clone().flat_map(|row| {
            columns
                .clone()
                .filter(move |column| (row + column) % 2 == 1)
                .map(move |column| square(column, row))
        });
        // Fade out the pattern before it competes with dots and markers.
        let contrast = (side / 18.0).min(1.0) * if self.progress.is_none() { 0.68 } else { 1.0 };
        paint_rects(dark, rgb(self.colors.dark).alpha(contrast), window);
    }

    fn paint_badges(
        &self,
        queens: &[(usize, Bounds<Pixels>, u32)],
        side: f32,
        window: &mut Window,
        cx: &mut App,
    ) {
        let diameter = px((side * BADGE_SCALE).clamp(9.0, 30.0));
        for &(column, square, conflicts) in queens {
            let (count, alpha) = self.animation.attack(column, conflicts);
            if alpha > 0.0 {
                paint_badge(
                    square,
                    count,
                    diameter,
                    alpha * self.emphasis(column),
                    window,
                    cx,
                );
            }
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
        let outline = |bounds, color| {
            ring(bounds, width, color)
                .border_color(rgb(color).alpha(self.animation.focus_alpha))
                .corner_radii(corner(side))
        };
        for attacker in &self.attackers {
            // Visible queens retain column order even as they slide between rows.
            if let Ok(index) = queens.binary_search_by_key(attacker, |queen| queen.0) {
                let bounds = focus_bounds(queens[index].1, side);
                window.paint_quad(outline(bounds, self.colors.attacked));
            }
        }
        window.paint_quad(outline(focus, self.colors.selection));
    }

    fn paint_diagonals(
        &self,
        squares: impl Iterator<Item = Bounds<Pixels>>,
        side: f32,
        window: &mut Window,
    ) {
        let tint = rgb(self.colors.diagonal).alpha(0.27 * self.animation.focus_alpha);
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

    fn emphasis(&self, column: usize) -> f32 {
        if self.selected.is_some_and(|x| x != column)
            && self.attackers.binary_search(&column).is_err()
        {
            0.36_f32.mul_add(-self.animation.focus_alpha, 1.0)
        } else {
            1.0
        }
    }

    fn paint_queens(
        &self,
        queens: &[(usize, Bounds<Pixels>, u32)],
        side: f32,
        window: &mut Window,
        cx: &App,
    ) {
        let safe = rgb(self.colors.queen);
        let attacked = rgb(self.colors.attacked);
        for &(column, square, conflicts) in queens {
            let emphasis = self.emphasis(column);
            let (_, attack) = self.animation.attack(column, conflicts);
            let backdrop =
                |color: Rgba| fill(focus_bounds(square, side), color).corner_radii(corner(side));
            if attack > 0.0 && !self.overlays.threats {
                window.paint_quad(backdrop(attacked.alpha(0.15 * attack * emphasis)));
            }
            if let Some((_, opacity)) = self.animation.resolved.iter().find(|(x, _)| *x == column) {
                window.paint_quad(backdrop(rgb(self.colors.solved).alpha(0.32 * opacity)));
            }
            let ink = safe.blend(attacked.alpha(attack)).alpha(emphasis);
            pieces::paint(
                queen_icon(square, self.options.badges),
                self.options.style,
                ink,
                rgb(self.colors.rim).alpha(emphasis),
                window,
                cx,
            );
        }
    }

    /// Keep a consistent diameter even when rounded squares differ by one pixel.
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
        for (column, square, conflicts) in queens {
            let color = if *conflicts > 0 {
                self.colors.attacked
            } else {
                self.colors.queen
            };
            let emphasis = self.emphasis(*column);
            let dot = Bounds::new(
                point(
                    square.left() + (square.size.width - diameter) / 2.0,
                    square.top() + (square.size.height - diameter) / 2.0,
                ),
                size(diameter, diameter),
            );
            window.paint_quad(
                fill(dot, rgb(color).alpha(emphasis))
                    .corner_radii(diameter / 2.0)
                    .border_widths(rim)
                    .border_color(rgb(self.colors.rim).alpha(emphasis)),
            );
        }
    }

    /// Queens as squares of [`MARKER`] pixels, or one more if attacked, one path per color.
    /// Markers can overlap on boards finer than the screen, so attacked queens go
    /// last to keep conflicts visible.
    fn paint_markers(&self, queens: &[(usize, Bounds<Pixels>, u32)], window: &mut Window) {
        for (attacked, color) in [(false, self.colors.queen), (true, self.colors.attacked)] {
            let side = px(if attacked { MARKER + 1.0 } else { MARKER });
            let scale = window.scale_factor();
            let mut markers = queens
                .iter()
                .filter(|(_, _, conflicts)| (*conflicts > 0) == attacked)
                .map(|(_, square, _)| pixel_marker(*square, side, scale))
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
        let scale = window.scale_factor();
        let mut safe = queens
            .iter()
            .filter(|(_, _, conflicts)| *conflicts == 0)
            .map(|(_, square, _)| pixel_marker(*square, px(1.0), scale))
            .peekable();
        if safe.peek().is_some() {
            paint_rects(safe, rgb(self.colors.queen).alpha(0.82), window);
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
                let color = (self.colors.attacked << 8) | alpha;
                paint_rects(cells, rgba(color), window);
            }
        }
    }
}

fn paint_moved(squares: impl Iterator<Item = Bounds<Pixels>>, window: &mut Window) {
    for square in squares {
        window.paint_quad(fill(square, rgb(MOVED).alpha(0.5)));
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

/// The checker needs shared integer edges; artwork needs the same continuous
/// scale in every column, even when adjacent cells round to different widths.
fn queen_cell(
    view: Viewport,
    origin: Point<Pixels>,
    side: f32,
    column: usize,
    row: usize,
) -> Bounds<Pixels> {
    let x = (as_f32(column) - view.left) * side;
    let y = (as_f32(row) - view.top) * side;
    Bounds::new(origin + point(px(x), px(y)), size(px(side), px(side)))
}

/// Shrink around the cell's center to leave badges room, even when zoom hides them.
fn queen_icon(cell: Bounds<Pixels>, badges: bool) -> Bounds<Pixels> {
    if !badges {
        return cell;
    }
    cell.inset(cell.size.width * 0.08)
}

/// A marker of one size for every queen, in the middle of its square as closely as the
/// screen's pixels allow at `scale` of them per logical pixel.
fn pixel_marker(square: Bounds<Pixels>, side: Pixels, scale: f32) -> Bounds<Pixels> {
    let snap = |center: Pixels| ((center - side / 2.0) * scale).round() / scale;
    let center = square.center();
    Bounds::new(point(snap(center.x), snap(center.y)), size(side, side))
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
fn paint_badge(
    square: Bounds<Pixels>,
    conflicts: u32,
    diameter: Pixels,
    alpha: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let scale = match conflicts {
        1..=9 => 0.76,
        10..=99 => 0.69,
        _ => 0.61,
    };
    let white = rgb(0xff_fa_f1).alpha(alpha);
    let count = shape(conflicts.to_string(), diameter * scale, white, window);
    let width = diameter
        .max(count.width + diameter * 0.4)
        .min(square.size.width - px(2.0));
    let rim = (diameter * 0.08).max(px(0.8));
    let disc = Bounds::new(
        point(square.right() - width - rim, square.top() + rim),
        size(width, diameter),
    );
    window.paint_quad(fill(disc.dilate(rim), white).corner_radii(diameter / 2.0 + rim));
    window.paint_quad(fill(disc, rgb(0x99_21_36).alpha(alpha)).corner_radii(diameter / 2.0));
    let origin = point(disc.left() + (width - count.width) / 2.0, disc.top());
    if let Err(error) = count.paint(origin, diameter, TextAlign::Left, None, window, cx) {
        log::warn!("could not paint conflict count: {error}");
    }
}

fn shape(text: String, font_size: Pixels, color: Rgba, window: &Window) -> ShapedLine {
    let mut font = window.text_style().font();
    font.weight = gpui::FontWeight::SEMIBOLD;
    let run = TextRun {
        len: text.len(),
        font,
        color: color.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(SharedString::from(text), font_size, &[run], None)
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
    fn queens_keep_their_scale_and_anchor_across_the_badge_cutoff() {
        let view = Viewport::full(64).zoom(point(0.37, 0.59), 0.25);
        let origin = point(px(31.0), px(19.0));
        for badges in [false, true] {
            let geometry = |side, column, row| {
                let cell = queen_cell(view, origin, side, column, row);
                let icon = queen_icon(cell, badges);
                let offset = icon.center() - cell.center();
                [
                    icon.size.width / px(side),
                    icon.size.height / px(side),
                    offset.x / px(side),
                    offset.y / px(side),
                ]
            };
            let reference = geometry(50.0, 20, 31);
            assert!(reference[2].abs() < 1e-5 && reference[3].abs() < 1e-5);
            for side in [14.0, 25.49, 25.99, 26.0, 26.01, 26.51, 43.99, 44.01] {
                for (column, row) in [(20, 31), (21, 33), (28, 35)] {
                    for (actual, expected) in geometry(side, column, row).into_iter().zip(reference)
                    {
                        assert!(
                            (actual - expected).abs() < 1e-5,
                            "side {side}, column {column}"
                        );
                    }
                }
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
        assert_eq!(heat_shade(500, 1_000), Some(2));
        assert_eq!(heat_shade(1_000, 1_000), Some(HEAT_ALPHAS.len() - 1));
    }
}
