//! Threats to every visible square, not just conflicts between queens. As in
//! the solver, every queen on a line counts, even behind another queen.

use gpui::{Bounds, PathBuilder, Pixels, Window, px, rgb};

use super::{Viewport, add_rect};

/// One shade per count from zero to five or more. Insets leave the board's
/// checker pattern visible without changing the color key on dark squares.
pub const COLORS: [u32; 6] = [
    0xff_f8_e7, 0xff_e4_92, 0xff_c2_56, 0xff_8c_42, 0xe6_56_58, 0xa2_47_86,
];

/// At least 3.75 pixels per square even on the smallest board. This also
/// bounds the number of rectangles independently of board and window size.
pub const fn visible(view: Viewport) -> bool {
    view.span <= 96.0
}

/// An exact, allocation-free readout even when too far out to paint the map.
pub fn count(positions: &[u16], column: usize, row: usize) -> usize {
    positions
        .iter()
        .enumerate()
        .filter(|&(x, &y)| {
            let (dx, dy) = (x.abs_diff(column), usize::from(y).abs_diff(row));
            (dx != 0 || dy != 0) && (dx == 0 || dy == 0 || dx == dy)
        })
        .count()
}

/// Index both families of diagonals once, including queens outside the view.
/// Each lookup then takes constant time without storing a board of counts.
fn counter(positions: &[u16]) -> impl Fn(usize, usize) -> usize + '_ {
    let n = positions.len();
    let mut diagonals = vec![[0_u16; 2]; 2 * n];
    for (x, &y) in positions.iter().enumerate() {
        let y = usize::from(y);
        diagonals[x + y][0] += 1;
        diagonals[x + n - y][1] += 1;
    }
    move |x, y| {
        let diagonal = usize::from(diagonals[x + y][0]) + usize::from(diagonals[x + n - y][1]);
        // A chromosome is a permutation: on an empty square the row and
        // column contribute one queen each. On an occupied square neither
        // contributes, and both diagonals include the queen itself.
        if usize::from(positions[x]) == y {
            diagonal - 2
        } else {
            diagonal + 2
        }
    }
}

pub(super) fn paint(
    positions: &[u16],
    view: Viewport,
    side: f32,
    square: impl Fn(usize, usize) -> Bounds<Pixels>,
    window: &mut Window,
) {
    let threats = counter(positions);
    let inset = px((side * 0.06).clamp(0.5, 3.0));
    let mut paths = COLORS.map(|_| None);
    for row in view.visible(view.top) {
        for column in view.visible(view.left) {
            let shade = threats(column, row).min(COLORS.len() - 1);
            let path = paths[shade].get_or_insert_with(PathBuilder::fill);
            add_rect(path, square(column, row).inset(inset));
        }
    }
    for (color, path) in COLORS.into_iter().zip(paths) {
        if let Some(path) = path
            && let Ok(path) = path.build()
        {
            window.paint_path(path, rgb(color));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::board::attackers;

    #[test]
    fn hover_counts_rows_columns_and_both_diagonals_but_not_the_queen_itself() {
        assert_eq!(count(&[], 2, 1), 0);
        let solved = [1, 3, 0, 2];
        assert_eq!(count(&solved, 0, 1), 0);
        assert_eq!(count(&solved, 0, 0), 2);
        assert_eq!(count(&[0, 1, 3, 2], 0, 0), 1);
        // The middle square sees five diagonal attackers as well as
        // the queens in its own row and column.
        assert_eq!(count(&[0, 5, 4, 6, 2, 1, 3], 3, 3), 7);
    }

    #[test]
    fn map_matches_hover_and_existing_conflict_counts_on_every_square() {
        for rows in [[1, 3, 0, 2], [0, 1, 3, 2], [0, 1, 2, 3], [3, 2, 1, 0]] {
            let map = counter(&rows);
            for (x, &queen) in rows.iter().enumerate() {
                assert_eq!(map(x, usize::from(queen)), attackers(&rows, x).len());
                for y in 0..rows.len() {
                    assert_eq!(map(x, y), count(&rows, x, y));
                }
            }
        }
    }

    #[test]
    fn large_boards_require_zoom_but_count_even_distant_attackers() {
        let view = Viewport::full(5_000);
        let rows: Vec<_> = (0..view.size).collect();
        assert!(!visible(view));
        assert_eq!(count(&rows, 4_999, 4_999), 4_999);
        let zoom = view.zoom(gpui::point(1.0, 1.0), 0.01);
        assert!(visible(zoom));
        assert!(zoom.contains_square(4_999, 4_999));
        assert_eq!(counter(&rows)(4_999, 4_999), 4_999);
    }
}
