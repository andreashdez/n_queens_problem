//! Paints the chessboard and its queens straight onto a canvas.
//!
//! One canvas instead of one element per square keeps large boards cheap: a 100×100
//! board is 5,000 quads and 100 queens, not 10,000 laid-out elements.

use gpui::{App, Bounds, Pixels, SharedString, TextRun, Window, fill, point, px, rgb, size};

use super::theme::Theme;

const QUEEN: &str = "♛";
/// Below this many pixels per square, a queen is drawn as a dot instead of a glyph.
const MIN_GLYPH_SQUARE: f32 = 14.0;
/// A queen glyph's font size relative to its square; the glyph draws smaller than its font size.
const GLYPH_SCALE: f32 = 0.85;
/// A queen dot's diameter relative to its square.
const DOT_SCALE: f32 = 0.6;

/// What the board shows: queen rows by column, and each queen's conflict count.
pub struct BoardView {
    pub size: u16,
    pub positions: Vec<u16>,
    pub conflicts: Vec<u32>,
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

        window.paint_quad(fill(bounds, rgb(self.theme.light_square)));
        for row in 0..squares {
            for column in (0..squares).filter(|column| (row + column) % 2 == 1) {
                window.paint_quad(fill(square(column, row), rgb(self.theme.dark_square)));
            }
        }

        let queens = self
            .positions
            .iter()
            .enumerate()
            .filter(|(_, row)| usize::from(**row) < squares)
            .map(|(column, row)| {
                let attacked = self.conflicts.get(column).copied().unwrap_or(0) > 0;
                (square(column, usize::from(*row)), attacked)
            });
        let side = width / as_f32(squares);
        if side >= MIN_GLYPH_SQUARE {
            self.paint_glyphs(queens, px(side * GLYPH_SCALE), window, cx);
        } else {
            self.paint_dots(queens, px(side * DOT_SCALE), window);
        }
    }

    fn paint_glyphs(
        &self,
        queens: impl Iterator<Item = (Bounds<Pixels>, bool)>,
        font_size: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) {
        let font = window.text_style().font();
        let shape = |color: u32, window: &Window| {
            let run = TextRun {
                len: QUEEN.len(),
                font: font.clone(),
                color: rgb(color).into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window.text_system().shape_line(
                SharedString::new_static(QUEEN),
                font_size,
                &[run],
                None,
            )
        };
        let safe = shape(self.theme.queen, window);
        let attacked = shape(self.theme.attacked_queen, window);

        for (square, is_attacked) in queens {
            let glyph = if is_attacked { &attacked } else { &safe };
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
        queens: impl Iterator<Item = (Bounds<Pixels>, bool)>,
        diameter: Pixels,
        window: &mut Window,
    ) {
        for (square, is_attacked) in queens {
            let color = if is_attacked {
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
}
