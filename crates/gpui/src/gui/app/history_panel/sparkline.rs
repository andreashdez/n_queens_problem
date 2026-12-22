//! Best conflicts by iteration, scaled independently from zero to the first saved best.

use gpui::{
    Bounds, Context, PathBuilder, Pixels, Rgba, Role, Window, canvas, div, fill, point, prelude::*,
    px, size,
};
use n_queens_problem::run::Sample;

use super::{Entry, Hinted, NQueensApp, Theme, group_digits};
use crate::gui::chart::as_f32;

pub(super) fn sparkline(
    entry: &Entry,
    width: f32,
    color: Rgba,
    theme: &'static Theme,
    cx: &Context<NQueensApp>,
) -> impl IntoElement {
    let id = entry.id;
    let hint = entry.samples.first().map_or_else(
        || "No saved conflict samples".to_owned(),
        |first| {
            let start = if first.iteration == 0 {
                "Start"
            } else {
                "First saved"
            };
            format!(
                "Best conflicts · {start}: {} · Final: {} · Scaled to this run",
                group_digits(first.best_conflicts),
                group_digits(entry.progress.board.get_conflicts_sum())
            )
        },
    );
    // Borrow the samples at paint time instead of copying each run on every frame.
    let app = cx.entity();
    div()
        .id("sparkline")
        .debug_selector(move || format!("sparkline-{id}"))
        .w(px(width))
        .h(px(20.0))
        .flex_shrink_0()
        .role(Role::Image)
        .aria_label(hint.clone())
        .visual_hint(theme, hint)
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, cx| {
                    if let Some(entry) = app.read(cx).runs.get(id) {
                        paint(&entry.samples, bounds, color, window);
                    }
                },
            )
            .size_full(),
        )
}

fn paint(samples: &[Sample], bounds: Bounds<Pixels>, color: Rgba, window: &mut Window) {
    let (Some(first), Some(last)) = (samples.first(), samples.last()) else {
        return;
    };
    let area = bounds.dilate(px(-2.0));
    let span = last.iteration.saturating_sub(first.iteration);
    let y = |count: u32| {
        area.bottom()
            - area.size.height * (as_f32(count) / as_f32(first.best_conflicts.max(1))).min(1.0)
    };
    let mut previous = y(first.best_conflicts);
    if span > 0 {
        let mut path = PathBuilder::stroke(px(1.5));
        path.move_to(point(area.left(), previous));
        for sample in &samples[1..] {
            let next = y(sample.best_conflicts);
            // Skip plateaus, retaining the exact end of the run and its final drop.
            if next != previous {
                let offset = sample.iteration.saturating_sub(first.iteration).min(span);
                let x = area.left() + area.size.width * (as_f32(offset) / as_f32(span));
                path.line_to(point(x, previous));
                path.line_to(point(x, next));
                previous = next;
            }
        }
        path.line_to(point(area.right(), previous));
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }
    let endpoint = Bounds::new(
        point(area.right() - px(2.0), previous - px(2.0)),
        size(px(4.0), px(4.0)),
    );
    window.paint_quad(fill(endpoint, color).corner_radii(px(2.0)));
}
