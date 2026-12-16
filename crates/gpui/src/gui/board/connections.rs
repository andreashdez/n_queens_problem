//! Conflict strokes sit under the queens and follow their animated centers.

use gpui::{Bounds, PathBuilder, Pixels, Point, Rgba, Window, point, px, rgb};

use super::{BoardView, MAX_CONNECTION_SIZE, share_diagonal};

pub(super) fn paint(
    board: &BoardView,
    bounds: Bounds<Pixels>,
    center: impl Fn(usize) -> Point<Pixels>,
    window: &mut Window,
) {
    let color = rgb(board.theme.attacked_queen);
    if board.overlays.all_conflicts {
        let lines = background_pairs(board.positions(), board.selected)
            .map(|(a, b)| (center(a), center(b)));
        paint_lines(lines, bounds, px(1.0), color.alpha(0.58), window);
    }
    if let Some(column) = board.selected.filter(|_| !board.attackers.is_empty()) {
        let start = center(column);
        let lines = board.attackers.iter().map(|&other| (start, center(other)));
        paint_lines(lines, bounds, px(1.75), color, window);
    }
}

/// Visit each pair once, leaving the selected queen's lines to the stronger stroke.
/// Never start a pairwise scan on a large board, even with the toggle still on.
fn background_pairs(
    positions: &[u16],
    selected: Option<usize>,
) -> impl Iterator<Item = (usize, usize)> + '_ {
    let n = positions.len();
    let end = if n <= usize::from(MAX_CONNECTION_SIZE) {
        n
    } else {
        0
    };
    (0..end)
        .filter(move |&a| Some(a) != selected)
        .flat_map(move |a| {
            (a + 1..n)
                .filter(move |&b| Some(b) != selected && share_diagonal(positions, a, b))
                .map(move |b| (a, b))
        })
}

type Segment = (Point<Pixels>, Point<Pixels>);

fn paint_lines(
    lines: impl Iterator<Item = Segment>,
    bounds: Bounds<Pixels>,
    width: Pixels,
    color: Rgba,
    window: &mut Window,
) {
    // Leave the ends just outside the mask so it cuts the stroke, not its cap.
    let clip = bounds.dilate(width);
    let mut visible = lines.filter_map(|line| clipped(line, clip)).peekable();
    if visible.peek().is_none() {
        return;
    }
    let mut path = PathBuilder::stroke(width);
    for (from, to) in visible {
        path.move_to(from);
        path.line_to(to);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Limit the path itself to the viewport: at maximum zoom the endpoints can be
/// hundreds of thousands of pixels away, even when the line crosses the board.
fn clipped((from, to): Segment, bounds: Bounds<Pixels>) -> Option<Segment> {
    // Nearby queens on a dense board can round to the same pixel.
    if from == to {
        return None;
    }
    let delta = to - from;
    let (mut enter, mut exit) = (0.0_f32, 1.0_f32);
    for (start, step, low, high) in [
        (from.x, delta.x, bounds.left(), bounds.right()),
        (from.y, delta.y, bounds.top(), bounds.bottom()),
    ] {
        if step == px(0.0) {
            if start < low || start > high {
                return None;
            }
        } else {
            let a = (low - start) / step;
            let b = (high - start) / step;
            enter = enter.max(a.min(b));
            exit = exit.min(a.max(b));
        }
    }
    let at = |t| point(from.x + delta.x * t, from.y + delta.y * t);
    (enter < exit).then(|| (at(enter), at(exit)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_lines_skip_selected_pairs_and_large_boards() {
        let rows = [0, 1, 3, 2];
        assert!(background_pairs(&rows, None).eq([(0, 1), (2, 3)]));
        assert!(background_pairs(&rows, Some(1)).eq([(2, 3)]));
        assert!(background_pairs(&rows, Some(2)).eq([(0, 1)]));
        let large: Vec<_> = (0..=MAX_CONNECTION_SIZE).collect();
        assert!(background_pairs(&large, None).next().is_none());
    }

    #[test]
    fn zoom_preserves_crossing_lines_with_both_queens_off_screen() {
        let p = |x, y| point(px(x), px(y));
        let bounds = Bounds::new(p(10.0, 20.0), gpui::size(px(20.0), px(20.0)));
        assert_eq!(
            clipped((p(40.0, 10.0), p(0.0, 50.0)), bounds),
            Some((p(30.0, 20.0), p(10.0, 40.0)))
        );
        // Two sliding queens can momentarily be on the same row.
        assert_eq!(
            clipped((p(20.0, 30.0), p(60.0, 30.0)), bounds),
            Some((p(20.0, 30.0), p(30.0, 30.0)))
        );
        assert_eq!(clipped((p(0.0, 0.0), p(60.0, 0.0)), bounds), None);
        assert_eq!(clipped((p(0.0, 30.0), p(20.0, 60.0)), bounds), None);
    }
}
