//! Conflict strokes sit under the queens and follow their animated centers.

use gpui::{
    Bounds, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Point, StrokeOptions, Window, point,
    px, rgb,
};

use super::{BoardView, DOT_SCALE, MAX_CONNECTION_SIZE, MIN_QUEEN_SQUARE, share_diagonal};

pub(super) fn paint(
    board: &BoardView,
    bounds: Bounds<Pixels>,
    center: impl Fn(usize) -> Point<Pixels>,
    window: &mut Window,
) {
    let color = rgb(board.colors.attacked);
    let side = f32::from(bounds.size.width) / board.viewport.span;
    let width = (side * 0.055).clamp(1.5, 2.5);
    let radius = if side >= MIN_QUEEN_SQUARE {
        side.mul_add(0.48, width / 2.0)
    } else {
        side * DOT_SCALE / 2.0
    };
    let sliding = board.animation.slide.is_some() && side >= MIN_QUEEN_SQUARE;
    if board.overlays.all_conflicts {
        let clip = bounds.dilate(px(1.0));
        let mut path = None;
        for (a, b) in background_pairs(board.positions(), board.selected, sliding) {
            if let Some((from, to)) =
                trimmed((center(a), center(b)), radius).and_then(|line| clipped(line, clip))
            {
                let path = path.get_or_insert_with(|| stroke(1.0));
                path.move_to(from);
                path.line_to(to);
            }
        }
        if let Some(path) = path
            && let Ok(path) = path.build()
        {
            window.paint_path(path, color.alpha(0.42));
        }
    }

    let Some(column) = board.selected.filter(|_| !board.attackers.is_empty()) else {
        return;
    };
    let mut path = None;
    for (a, b) in selected_pairs(board.positions(), column, &board.attackers, sliding) {
        let Some(line) = trimmed((center(a), center(b)), radius) else {
            continue;
        };
        // Leave room inside the mask for an outward-pointing chevron.
        let outside = !bounds.contains(&line.1);
        let clip = if outside {
            bounds.inset(px(2.0))
        } else {
            bounds
        };
        let Some((from, to)) = clipped(line, clip) else {
            continue;
        };
        let path = path.get_or_insert_with(|| stroke(width));
        path.move_to(from);
        path.line_to(to);
        if outside && let Some((left, right)) = chevron(from, to) {
            path.move_to(left);
            path.line_to(to);
            path.line_to(right);
        }
    }
    if let Some(path) = path
        && let Ok(path) = path.build()
    {
        window.paint_path(path, color.alpha(0.88 * board.animation.focus_alpha));
    }
}

fn stroke(width: f32) -> PathBuilder {
    PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..StrokeOptions::default()
    }))
}

/// Visit each pair once, leaving the selected queen's lines to the stronger stroke.
/// Never start a pairwise scan on a large board, even with the toggle still on.
fn background_pairs(
    positions: &[u16],
    selected: Option<usize>,
    sliding: bool,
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
            // On a stationary diagonal the segments between consecutive
            // queens cover every pair without crossing intermediate artwork.
            let mut seen = [false; 2];
            (a + 1..n)
                .filter(move |&b| {
                    if !share_diagonal(positions, a, b) {
                        return false;
                    }
                    let ray = usize::from(positions[b] > positions[a]);
                    let nearest = !std::mem::replace(&mut seen[ray], true);
                    Some(b) != selected && (sliding || nearest)
                })
                .map(move |b| (a, b))
        })
}

/// Walk the column-sorted attackers outwards, leaving a gap at *every* queen
/// on each ray. During a slide the centers need not be collinear yet.
fn selected_pairs<'a>(
    positions: &'a [u16],
    selected: usize,
    attackers: &'a [usize],
    sliding: bool,
) -> impl Iterator<Item = (usize, usize)> + 'a {
    let (left, right) = attackers.split_at(attackers.partition_point(|&x| x < selected));
    let mut last = [selected; 4];
    left.iter().rev().chain(right).map(move |&other| {
        let from = if sliding {
            selected
        } else {
            let ray = 2 * usize::from(other > selected)
                + usize::from(positions[other] > positions[selected]);
            std::mem::replace(&mut last[ray], other)
        };
        (from, other)
    })
}

type Segment = (Point<Pixels>, Point<Pixels>);

fn trimmed((from, to): Segment, radius: f32) -> Option<Segment> {
    let delta = to - from;
    let length = f32::from(delta.x).hypot(f32::from(delta.y));
    if length <= radius * 2.0 {
        return None;
    }
    let fraction = radius / length;
    let offset = point(delta.x * fraction, delta.y * fraction);
    Some((from + offset, to - offset))
}

fn chevron(from: Point<Pixels>, tip: Point<Pixels>) -> Option<Segment> {
    let delta = tip - from;
    let length = f32::from(delta.x).hypot(f32::from(delta.y));
    if length < 2.0 {
        return None;
    }
    let scale = length.min(5.0) / length;
    let back = point(delta.x * scale, delta.y * scale);
    let wing = point(-back.y * 0.72, back.x * 0.72);
    Some((tip - back + wing, tip - back - wing))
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
        assert!(background_pairs(&rows, None, false).eq([(0, 1), (2, 3)]));
        assert!(background_pairs(&rows, Some(1), false).eq([(2, 3)]));
        assert!(background_pairs(&rows, Some(2), false).eq([(0, 1)]));
        assert!(background_pairs(&[0, 1, 2], None, false).eq([(0, 1), (1, 2)]));
        assert!(background_pairs(&[0, 1, 2], None, true).eq([(0, 1), (0, 2), (1, 2)]));
        let large: Vec<_> = (0..=MAX_CONNECTION_SIZE).collect();
        assert!(background_pairs(&large, None, false).next().is_none());
    }

    #[test]
    fn each_ray_stops_at_intermediate_queens_until_they_move() {
        let rows = [0, 5, 2, 3, 4, 1, 6];
        let attackers = [0, 1, 2, 4, 5, 6];
        assert!(selected_pairs(&rows, 3, &attackers, false).eq([
            (3, 2),
            (3, 1),
            (2, 0),
            (3, 4),
            (3, 5),
            (4, 6)
        ]));
        assert!(selected_pairs(&rows, 3, &attackers, true).all(|(from, _)| from == 3));
    }

    #[test]
    fn shortened_lines_never_reverse_and_zoom_arrows_face_outwards() {
        let p = |x, y| point(px(x), px(y));
        assert_eq!(trimmed((p(0.0, 0.0), p(6.0, 8.0)), 5.0), None);
        let line = trimmed((p(5.0, 5.0), p(105.0, 5.0)), 3.0).unwrap();
        assert_eq!(line, (p(8.0, 5.0), p(102.0, 5.0)));
        let bounds = Bounds::new(p(0.0, 0.0), gpui::size(px(30.0), px(30.0)));
        let (from, tip) = clipped(line, bounds.inset(px(2.0))).unwrap();
        let (left, right) = chevron(from, tip).unwrap();
        assert_eq!(tip, p(28.0, 5.0));
        assert!(left.x < tip.x && right.x < tip.x);
        assert!(left.y > tip.y && right.y < tip.y);
        assert!(bounds.contains(&left) && bounds.contains(&right));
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
