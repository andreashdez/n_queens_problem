//! Numeric board rulers and the corresponding row and column highlights.

use gpui::{App, Bounds, Pixels, TextAlign, Window, fill, point, px, rgb, size};

use super::{BoardView, Viewport, edge, floor_index, shape};

#[derive(Clone, Copy)]
struct Axis {
    columns: bool,
    start: f32,
    hovered: Option<usize>,
    selected: Option<usize>,
}

fn axes(board: &BoardView) -> [Axis; 2] {
    let selected = board.selected.and_then(|column| {
        let row = usize::from(*board.positions().get(column)?);
        Some((column, row))
    });
    [
        Axis {
            columns: true,
            start: board.viewport.left,
            hovered: board.hovered.map(|(x, _)| x),
            selected: selected.map(|(x, _)| x),
        },
        Axis {
            columns: false,
            start: board.viewport.top,
            hovered: board.hovered.map(|(_, y)| y),
            selected: selected.map(|(_, y)| y),
        },
    ]
}

impl Axis {
    /// Share the checker's rounded edges, but leave at least a pixel for a
    /// guide even on boards with several squares per pixel.
    fn interval(self, index: usize, side: f32, length: f32) -> (f32, f32) {
        let low = edge(index, self.start, side).clamp(0.0, (length - 1.0).max(0.0));
        let high = edge(index + 1, self.start, side).max(low + 1.0).min(length);
        (low, high)
    }

    /// Reserve room for focused numbers before placing regular ticks. Hover
    /// wins if both coordinates would occupy the same space on a dense board.
    fn ticks(self, view: Viewport, length: f32) -> impl Iterator<Item = (usize, f32, bool)> {
        let side = length / view.span;
        let gap: f32 = if self.columns {
            match view.size {
                ..=9 => 16.0,
                10..=99 => 20.0,
                100..=999 => 27.0,
                _ => 34.0,
            }
        } else {
            18.0
        };
        let visible = view.visible(self.start);
        let center = move |index| {
            let (low, high) = self.interval(index, side, length);
            f32::midpoint(low, high)
        };
        let margin = gap.min(length) / 2.0;
        let focus = |index| {
            visible.contains(&index).then(|| {
                let offset = center(index).clamp(margin, length - margin);
                (index + 1, offset, true)
            })
        };
        let hovered = self.hovered.and_then(focus);
        let selected = self
            .selected
            .and_then(focus)
            .filter(|&(_, at, _)| hovered.is_none_or(|(_, other, _)| (at - other).abs() >= gap));
        let active = [hovered, selected];
        // Step directly through absolute, one-based multiples. Panning never
        // renumbers the visible squares or moves the ticks relative to them.
        // Prefer familiar ruler intervals (2, 5, 10, 20, 50, …) over a
        // different, arbitrary divisor on every small resize.
        let minimum = floor_index((gap / side).ceil()).max(1);
        let unit = 10_usize.pow(minimum.ilog10());
        let step = match minimum.div_ceil(unit) {
            1 => unit,
            2 => 2 * unit,
            3..=5 => 5 * unit,
            _ => 10 * unit,
        };
        let first = (visible.start / step + 1) * step - 1;
        let regular = (first..visible.end).step_by(step).filter_map(move |index| {
            let at = center(index);
            (at >= margin
                && at <= length - margin
                && active
                    .into_iter()
                    .flatten()
                    .all(|(_, other, _)| (other - at).abs() >= gap))
            .then_some((index + 1, at, false))
        });
        regular.chain(active.into_iter().flatten())
    }
}

pub(super) fn guides(board: &BoardView, bounds: Bounds<Pixels>, window: &mut Window) {
    let length = f32::from(bounds.size.width);
    let side = length / board.viewport.span;
    for axis in axes(board) {
        let visible = board.viewport.visible(axis.start);
        let selected = axis.selected.filter(|index| Some(*index) != axis.hovered);
        for index in axis.hovered.into_iter().chain(selected) {
            if !visible.contains(&index) {
                continue;
            }
            let (low, high) = axis.interval(index, side, length);
            let mut stripe = bounds;
            if axis.columns {
                stripe.origin.x += px(low);
                stripe.size.width = px(high - low);
            } else {
                stripe.origin.y += px(low);
                stripe.size.height = px(high - low);
            }
            let alpha = if Some(index) == axis.hovered {
                0.13
            } else {
                0.09 * board.animation.focus_alpha
            };
            window.paint_quad(fill(stripe, rgb(board.colors.selection).alpha(alpha)));
        }
    }
}

pub(super) fn labels(board: &BoardView, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let theme = board.theme;
    for axis in axes(board) {
        for (number, offset, active) in axis.ticks(board.viewport, bounds.size.width.into()) {
            // Center the labels in the gutters outside the five-pixel frame, with the
            // rows' far enough out to keep a highlighted four-digit number off it.
            let center = bounds.origin
                + if axis.columns {
                    point(px(offset), px(-15.0))
                } else {
                    point(px(-24.0), px(offset))
                };
            let ink = if active { theme.text } else { theme.muted_text };
            let label = shape(number.to_string(), px(11.0), rgb(ink), window);
            let top = center.y - px(8.0);
            if active {
                let width = (label.width + px(6.0)).max(px(14.0));
                let chip = Bounds::new(point(center.x - width / 2.0, top), size(width, px(16.0)));
                window.paint_quad(fill(chip, rgb(theme.accent).alpha(0.24)).corner_radii(px(4.0)));
            }
            let origin = point(center.x - label.width / 2.0, top);
            if let Err(error) = label.paint(origin, px(16.0), TextAlign::Left, None, window, cx) {
                log::warn!("could not paint coordinate: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_preserves_absolute_numbers_and_clips_partial_guides() {
        let view = Viewport::full(5_000)
            .zoom(point(1.0, 1.0), 0.001)
            .pan(-0.25, 0.0);
        let columns = Axis {
            columns: true,
            start: view.left,
            hovered: Some(4_991),
            selected: Some(4_999),
        };
        assert_eq!(columns.interval(4_991, 50.0, 400.0), (0.0, 13.0));
        assert_eq!(columns.interval(4_999, 50.0, 400.0), (363.0, 400.0));
        let ticks: Vec<_> = columns.ticks(view, 400.0).collect();
        assert!(ticks.contains(&(4_992, 17.0, true)));
        assert!(ticks.contains(&(4_994, 88.0, false)));
        assert!(ticks.contains(&(5_000, 381.5, true)));
    }

    #[test]
    fn dense_rulers_keep_focus_visible_without_overlapping_neighbours() {
        let rows = Axis {
            columns: false,
            start: 0.0,
            hovered: Some(2_501),
            selected: Some(2_502),
        };
        let ticks: Vec<_> = rows.ticks(Viewport::full(5_000), 400.0).collect();
        assert!(ticks.contains(&(2_502, 200.5, true)));
        assert!(!ticks.iter().any(|&(n, _, _)| n == 2_503));
        for (index, &(_, at, _)) in ticks.iter().enumerate() {
            assert!(
                ticks[index + 1..]
                    .iter()
                    .all(|&(_, y, _)| (at - y).abs() >= 18.0)
            );
        }
        assert_eq!(rows.interval(4_999, 0.08, 400.0), (399.0, 400.0));
    }
}
