//! Paints the chessboard and its queens straight onto a canvas, and explains which
//! queens attack the one being inspected.
//!
//! One canvas instead of one element per square keeps large boards cheap, and the
//! dark squares go out as one path: each painted quad costs gpui's scene a sorted
//! insertion, so a 100×100 board's 5,000 dark squares as quads took about 3 ms a frame.
//! Boards too fine for a visible checker pattern, up to 5,000×5,000, skip the dark
//! squares and paint their queens as square markers, one path per color.

use std::fmt::Write as _;

use gpui::{
    App, BorderStyle, Bounds, Path, Pixels, Point, ShapedLine, SharedString, TextRun, Window, fill,
    point, px, quad, rgb, rgba, size, transparent_black,
};

use super::theme::Theme;

const QUEEN: &str = "♛";
/// Below this many pixels per square, a queen is drawn as a dot instead of a glyph.
const MIN_GLYPH_SQUARE: f32 = 14.0;
/// Below this many pixels per square, attacked queens show no conflict count.
const MIN_BADGE_SQUARE: f32 = 28.0;
/// A queen glyph's font size relative to its square; the glyph draws smaller than its font size.
const GLYPH_SCALE: f32 = 0.85;
/// A queen dot's diameter relative to its square.
const DOT_SCALE: f32 = 0.6;
/// Below this many pixels per square, the board shows no checker pattern and queens
/// are square markers instead of dots.
const MIN_CHECKER_SQUARE: f32 = 3.0;
/// A queen marker's smallest side in pixels, however fine the board.
const MIN_MARKER: f32 = 2.0;
/// The smallest box a hover, selection, or attacker ring outlines, in pixels.
const MIN_RING: f32 = 8.0;
/// A conflict-count badge's diameter relative to its square.
const BADGE_SCALE: f32 = 0.36;
/// The most attackers the inspection text lists by position.
const MAX_LISTED: usize = 6;

/// What the board shows: queen rows by column, each queen's conflict count, and
/// what the user is pointing at.
pub struct BoardView {
    pub size: u16,
    pub positions: Vec<u16>,
    pub conflicts: Vec<u32>,
    /// The column of the queen being inspected.
    pub selected: Option<usize>,
    /// The square under the pointer, as `(column, row)`.
    pub hovered: Option<(usize, usize)>,
    pub theme: &'static Theme,
}

impl BoardView {
    pub fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let squares = usize::from(self.size.max(1));
        let width: f32 = bounds.size.width.into();
        let height: f32 = bounds.size.height.into();
        let edges_x = edges(width, squares);
        let edges_y = edges(height, squares);
        let square = |column: usize, row: usize| {
            Bounds::new(
                point(
                    bounds.left() + px(edges_x[column]),
                    bounds.top() + px(edges_y[row]),
                ),
                size(
                    px(edges_x[column + 1] - edges_x[column]),
                    px(edges_y[row + 1] - edges_y[row]),
                ),
            )
        };
        let theme = self.theme;
        let side = width / as_f32(squares);

        window.paint_quad(fill(bounds, rgb(theme.light_square)));
        if side >= MIN_CHECKER_SQUARE {
            let dark = (0..squares).flat_map(|row| {
                (0..squares)
                    .filter(move |column| (row + column) % 2 == 1)
                    .map(move |column| square(column, row))
            });
            window.paint_path(rects_path(bounds, dark), rgb(theme.dark_square));
        }

        let selected = self.selected.and_then(|column| {
            let row = usize::from(*self.positions.get(column)?);
            (row < squares).then_some((column, row))
        });
        if let Some((column, row)) = selected {
            // At least a pixel each, so the tint shows on boards finer than the screen.
            let tinted = diagonals(squares, column, row)
                .map(|(column, row)| at_least(square(column, row), px(1.0)));
            window.paint_path(rects_path(bounds, tinted), rgba(theme.diagonal));
        }
        if let Some((column, row)) = self.hovered.filter(|(column, row)| {
            *column < squares && *row < squares && selected != Some((*column, *row))
        }) {
            let hovered = at_least(square(column, row), px(MIN_RING));
            window.paint_quad(ring(hovered, px(2.0), theme.hover_ring));
        }

        let queens: Vec<_> = self
            .positions
            .iter()
            .enumerate()
            .filter(|(_, row)| usize::from(**row) < squares)
            .map(|(column, row)| {
                let conflicts = self.conflicts.get(column).copied().unwrap_or(0);
                (column, square(column, usize::from(*row)), conflicts)
            })
            .collect();
        if side >= MIN_GLYPH_SQUARE {
            self.paint_glyphs(&queens, px(side * GLYPH_SCALE), window, cx);
        } else if side >= MIN_CHECKER_SQUARE {
            self.paint_dots(&queens, px(side * DOT_SCALE), window);
        } else {
            self.paint_markers(bounds, &queens, window);
        }

        if let Some((column, row)) = selected {
            let ring_width = px((side * 0.08).clamp(1.0, 3.0));
            for attacker in attackers(&self.positions, column) {
                if let Some((_, bounds, _)) = queens.iter().find(|(x, ..)| *x == attacker) {
                    let bounds = at_least(*bounds, px(MIN_RING));
                    window.paint_quad(ring(bounds, ring_width, theme.attacked_queen));
                }
            }
            let selected = at_least(square(column, row), px(MIN_RING));
            window.paint_quad(ring(selected, ring_width, theme.selection));
        }
        if side >= MIN_BADGE_SQUARE {
            paint_badges(&queens, px(side * BADGE_SCALE), theme, window, cx);
        }
    }

    fn paint_glyphs(
        &self,
        queens: &[(usize, Bounds<Pixels>, u32)],
        font_size: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) {
        let safe = shape(QUEEN, font_size, self.theme.queen, window);
        let attacked = shape(QUEEN, font_size, self.theme.attacked_queen, window);

        for (_, square, conflicts) in queens {
            let glyph = if *conflicts > 0 { &attacked } else { &safe };
            let origin = point(
                square.left() + (square.size.width - glyph.width) / 2.0,
                square.top(),
            );
            // The line height centers the glyph vertically in its square.
            if let Err(error) = glyph.paint(origin, square.size.height, window, cx) {
                log::warn!("could not paint queen: {error}");
            }
        }
    }

    /// Every dot gets the same `diameter`, though rounding makes squares differ by a pixel.
    fn paint_dots(
        &self,
        queens: &[(usize, Bounds<Pixels>, u32)],
        diameter: Pixels,
        window: &mut Window,
    ) {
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
            window.paint_quad(fill(dot, rgb(color)).corner_radii(diameter / 2.0));
        }
    }

    /// Queens as squares of at least [`MIN_MARKER`] pixels, one path per color.
    /// Markers can overlap on boards finer than the screen, so attacked queens go
    /// last to keep conflicts visible.
    fn paint_markers(
        &self,
        bounds: Bounds<Pixels>,
        queens: &[(usize, Bounds<Pixels>, u32)],
        window: &mut Window,
    ) {
        for (attacked, color) in [(false, self.theme.queen), (true, self.theme.attacked_queen)] {
            let mut markers = queens
                .iter()
                .filter(|(_, _, conflicts)| (*conflicts > 0) == attacked)
                .map(|(_, square, _)| at_least(*square, px(MIN_MARKER)))
                .peekable();
            if markers.peek().is_some() {
                window.paint_path(rects_path(bounds, markers), rgb(color));
            }
        }
    }
}

/// Each attacked queen's conflict count in a disc at its square's top-right corner,
/// so conflicts read without relying on color.
fn paint_badges(
    queens: &[(usize, Bounds<Pixels>, u32)],
    diameter: Pixels,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) {
    for (_, square, conflicts) in queens.iter().filter(|(_, _, conflicts)| *conflicts > 0) {
        let disc = Bounds::new(
            point(square.right() - diameter - px(1.0), square.top() + px(1.0)),
            size(diameter, diameter),
        );
        window.paint_quad(fill(disc, rgb(theme.attacked_queen)).corner_radii(diameter / 2.0));
        let count = shape(
            &conflicts.to_string(),
            diameter * 0.75,
            theme.on_accent,
            window,
        );
        let origin = point(disc.left() + (diameter - count.width) / 2.0, disc.top());
        if let Err(error) = count.paint(origin, diameter, window, cx) {
            log::warn!("could not paint conflict count: {error}");
        }
    }
}

fn shape(text: &str, font_size: Pixels, color: u32, window: &Window) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: window.text_style().font(),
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

/// The given rectangles filled as one path, two triangles each.
fn rects_path(bounds: Bounds<Pixels>, rects: impl Iterator<Item = Bounds<Pixels>>) -> Path<Pixels> {
    // Texture coordinates of (0, 1) mark a triangle as fully covered, as for straight lines.
    let solid = (point(0.0, 1.0), point(0.0, 1.0), point(0.0, 1.0));
    let mut path = Path::new(bounds.origin);
    for rect in rects {
        let (top_left, bottom_right) = (rect.origin, rect.bottom_right());
        let top_right = point(bottom_right.x, top_left.y);
        let bottom_left = point(top_left.x, bottom_right.y);
        path.push_triangle((top_left, top_right, bottom_right), solid);
        path.push_triangle((top_left, bottom_right, bottom_left), solid);
    }
    path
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

/// The square at `position`, as `(column, row)`, if it is on a board of `squares`
/// squares a side painted in `bounds`.
pub fn square_at(
    bounds: Bounds<Pixels>,
    squares: u16,
    position: Point<Pixels>,
) -> Option<(usize, usize)> {
    let squares = usize::from(squares.max(1));
    let x: f32 = (position.x - bounds.left()).into();
    let y: f32 = (position.y - bounds.top()).into();
    let index = |offset: f32, length: Pixels| {
        let edges = edges(length.into(), squares);
        (offset >= 0.0 && offset < edges[squares])
            .then(|| edges.partition_point(|edge| *edge <= offset) - 1)
    };
    Some((index(x, bounds.size.width)?, index(y, bounds.size.height)?))
}

/// The columns of the queens sharing a diagonal with the queen in `column`.
pub fn attackers(positions: &[u16], column: usize) -> Vec<usize> {
    let Some(&row) = positions.get(column) else {
        return Vec::new();
    };
    positions
        .iter()
        .enumerate()
        .filter(|(other, other_row)| {
            *other != column && usize::from(row.abs_diff(**other_row)) == other.abs_diff(column)
        })
        .map(|(other, _)| other)
        .collect()
}

/// A line under the board about the inspected queen, or else the square under the
/// pointer. Columns and rows count from 1 at the top left.
pub fn inspection(
    positions: &[u16],
    selected: Option<usize>,
    hovered: Option<(usize, usize)>,
) -> String {
    let at = |column: usize| (column + 1, usize::from(positions[column]) + 1);
    if let Some(column) = selected.filter(|column| *column < positions.len()) {
        let (x, y) = at(column);
        let attackers = attackers(positions, column);
        let mut text = format!("Queen at column {x}, row {y} ");
        if attackers.is_empty() {
            text.push_str("is safe: no queen shares its diagonals.");
            return text;
        }
        let count = attackers.len();
        let noun = if count == 1 { "queen" } else { "queens" };
        let _ = write!(text, "is attacked by {count} {noun}: ");
        let listed: Vec<String> = attackers
            .iter()
            .take(MAX_LISTED)
            .map(|attacker| {
                let (x, y) = at(*attacker);
                format!("({x}, {y})")
            })
            .collect();
        text.push_str(&listed.join(", "));
        if count > MAX_LISTED {
            let _ = write!(text, " and {} more", count - MAX_LISTED);
        }
        text.push_str(" as (column, row).");
        return text;
    }
    match hovered {
        Some((column, row)) => {
            let mut text = format!("Column {}, row {}", column + 1, row + 1);
            if positions
                .get(column)
                .is_some_and(|queen| usize::from(*queen) == row)
            {
                let count = attackers(positions, column).len();
                match count {
                    0 => text.push_str(" · safe queen"),
                    1 => text.push_str(" · queen attacked by 1"),
                    _ => {
                        let _ = write!(text, " · queen attacked by {count}");
                    }
                }
                text.push_str(" · click to inspect");
            }
            text
        }
        None if positions.is_empty() => String::new(),
        None => "Click a queen to see which queens attack it.".to_owned(),
    }
}

/// Square boundaries across `length` pixels, rounded so neighbouring squares share an
/// edge without gaps or overlaps.
fn edges(length: f32, squares: usize) -> Vec<f32> {
    (0..=squares)
        .map(|index| (length * as_f32(index) / as_f32(squares)).round())
        .collect()
}

#[allow(
    clippy::cast_precision_loss,
    reason = "Board sizes are at most a few hundred squares."
)]
const fn as_f32(value: usize) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_span_the_board_without_gaps() {
        for squares in [4, 7, 32, 100] {
            let edges = edges(560.0, squares);
            assert_eq!(edges.len(), squares + 1);
            assert!(edges[0].abs() < f32::EPSILON);
            assert!((edges[squares] - 560.0).abs() < f32::EPSILON);
            assert!(edges.windows(2).all(|pair| pair[1] > pair[0]), "{squares}");
            assert!(
                edges
                    .windows(2)
                    .all(|pair| (pair[1] - pair[0] - 560.0 / as_f32(squares)).abs() <= 1.0),
                "{squares}: squares differ by at most a pixel"
            );
        }
    }

    #[test]
    fn square_at_maps_the_pointer_to_a_square() {
        let bounds = Bounds::new(point(px(100.0), px(50.0)), size(px(400.0), px(400.0)));
        let at = |x: f32, y: f32| square_at(bounds, 8, point(px(x), px(y)));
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
    fn inspection_explains_the_selection_or_the_hovered_square() {
        let positions = [0, 1, 3, 2];
        assert_eq!(
            inspection(&positions, Some(0), None),
            "Queen at column 1, row 1 is attacked by 1 queen: (2, 2) as (column, row)."
        );
        assert_eq!(
            inspection(&[1, 3, 0, 2], Some(2), Some((0, 0))),
            "Queen at column 3, row 1 is safe: no queen shares its diagonals."
        );
        assert_eq!(
            inspection(&positions, None, Some((2, 3))),
            "Column 3, row 4 · queen attacked by 1 · click to inspect"
        );
        assert_eq!(
            inspection(&positions, None, Some((2, 0))),
            "Column 3, row 1"
        );
        assert_eq!(
            inspection(&positions, None, None),
            "Click a queen to see which queens attack it."
        );
        assert_eq!(inspection(&[], None, None), "");
    }

    #[test]
    fn inspection_lists_a_few_attackers_and_counts_the_rest() {
        // Every queen on the main diagonal attacks every other.
        let positions: Vec<u16> = (0..10).collect();
        let text = inspection(&positions, Some(0), None);
        assert!(text.starts_with("Queen at column 1, row 1 is attacked by 9 queens: (2, 2), "));
        assert!(
            text.ends_with("(7, 7) and 3 more as (column, row)."),
            "{text}"
        );
    }
}
