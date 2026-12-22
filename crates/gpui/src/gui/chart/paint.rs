use gpui::{
    Bounds, ContentMask, LineJoin, PathBuilder, PathStyle, Pixels, Point, Rgba, StrokeOptions,
    Window, fill, point, px, rgb, size,
};

use super::{Line, Plot, Series, Span};

pub fn paint(bounds: Bounds<Pixels>, plot: &Plot, window: &mut Window) {
    let theme = plot.theme;
    // The sample on either side of the visible range lets curves cross the edges.
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        paint_grid(bounds, plot, window);
        paint_restarts(bounds, plot, window);
        for line in &plot.lines {
            paint_line(bounds, plot, line, window);
        }
    });

    // Let dots straddle an axis, including a solved run's zero at the bottom right.
    for line in &plot.lines {
        if let Some((iteration, value)) = line.endpoint(plot.span) {
            let center = position(bounds, plot, iteration, value);
            paint_dot(center, px(3.0), line.color, window);
        }
    }
    if let Some(pin) = plot.pinned.filter(|&pin| plot.span.contains(pin)) {
        let x = vertical_x(bounds, plot.span.fraction(pin), px(1.0));
        window.paint_quad(fill(
            Bounds::new(
                point(x - px(1.0), bounds.top()),
                size(px(2.0), bounds.size.height),
            ),
            rgb(theme.running),
        ));
    }
    if let Some(crosshair) = &plot.crosshair
        && plot.span.contains(crosshair.iteration)
    {
        if plot.pinned != Some(crosshair.iteration) {
            let x = vertical_x(bounds, plot.span.fraction(crosshair.iteration), px(0.5));
            let mut path = PathBuilder::stroke(px(1.0)).dash_array(&[px(3.0), px(3.0)]);
            path.move_to(point(x, bounds.top()));
            path.line_to(point(x, bounds.bottom()));
            paint_path(path, rgb(theme.chart_crosshair), window);
        }
        for &(value, color) in &crosshair.dots {
            let center = position(bounds, plot, crosshair.iteration, value);
            paint_dot(center, px(6.0), theme.panel, window);
            paint_dot(center, px(4.0), color, window);
        }
    }
}

impl Span {
    fn contains(self, iteration: u32) -> bool {
        (self.start..=self.end).contains(&f64::from(iteration))
    }
}

fn vertical_x(bounds: Bounds<Pixels>, fraction: f32, inset: Pixels) -> Pixels {
    (bounds.left() + bounds.size.width * fraction)
        .max(bounds.left() + inset)
        .min(bounds.right() - inset)
}

fn paint_grid(bounds: Bounds<Pixels>, plot: &Plot, window: &mut Window) {
    let mut grid = PathBuilder::stroke(px(1.0)).dash_array(&[px(3.0), px(4.0)]);
    for (fraction, _) in plot.scale.gridlines() {
        let y = (bounds.bottom() - bounds.size.height * fraction)
            .max(bounds.top() + px(0.5))
            .min(bounds.bottom() - px(0.5));
        grid.move_to(point(bounds.left(), y));
        grid.line_to(point(bounds.right(), y));
    }
    paint_path(grid, rgb(plot.theme.chart_grid).alpha(0.85), window);
}

fn paint_restarts(bounds: Bounds<Pixels>, plot: &Plot, window: &mut Window) {
    if plot.markers.is_empty() {
        return;
    }
    let mut lines = PathBuilder::stroke(px(1.0)).dash_array(&[px(4.0), px(4.0)]);
    let mut flags = PathBuilder::fill();
    let top = bounds.top();
    for &iteration in &plot.markers {
        let fraction = plot.span.fraction(iteration);
        let x = vertical_x(bounds, fraction, px(0.5));
        lines.move_to(point(x, top));
        lines.line_to(point(x, bounds.bottom()));
        // Keep the full base inside the plot, with the tip pointing at the restart.
        let center = vertical_x(bounds, fraction, px(4.0));
        flags.move_to(point(center - px(4.0), top));
        flags.line_to(point(center + px(4.0), top));
        flags.line_to(point(x, top + px(6.0)));
        flags.close();
    }
    let warning = rgb(plot.theme.warning);
    paint_path(lines, warning.alpha(0.65), window);
    paint_path(flags, warning, window);
}

impl Line {
    /// `visible` keeps the first sample past the right edge, and `downsample`
    /// retains its iteration. Only a run that really ends in view gets a dot.
    fn endpoint(&self, span: Span) -> Option<(u32, f32)> {
        self.points
            .last()
            .copied()
            .filter(|&(iteration, _)| span.contains(iteration))
    }

    /// A step is justified only when the two recorded iterations are consecutive.
    /// Across a saved or merged gap the improvement could have happened anywhere.
    fn vertices(&self, bounds: Bounds<Pixels>, plot: &Plot) -> impl Iterator<Item = Point<Pixels>> {
        let stepped = matches!(self.series, Series::Best | Series::Comparison);
        let mut previous = None;
        self.points.iter().flat_map(move |&(iteration, value)| {
            let next = position(bounds, plot, iteration, value);
            let corner = previous.replace((iteration, next.y)).and_then(|(last, y)| {
                (stepped && iteration - last == 1 && y != next.y).then_some(point(next.x, y))
            });
            corner.into_iter().chain(std::iter::once(next))
        })
    }
}

fn position(bounds: Bounds<Pixels>, plot: &Plot, iteration: u32, value: f32) -> Point<Pixels> {
    point(
        bounds.left() + bounds.size.width * plot.span.fraction(iteration),
        bounds.bottom() - bounds.size.height * plot.scale.fraction(value).clamp(0.0, 1.0),
    )
}

fn paint_line(bounds: Bounds<Pixels>, plot: &Plot, line: &Line, window: &mut Window) {
    if line.points.len() < 2 {
        return;
    }
    let (line_width, opacity) = match line.series {
        Series::Best => (2.3, Some(0.08)),
        Series::Average => (1.7, None),
        Series::Diversity => (1.8, Some(0.10)),
        Series::Comparison => (2.3, None),
    };
    let mut stroke = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
        line_width,
        line_join: LineJoin::Round,
        ..Default::default()
    }));
    let mut vertices = line.vertices(bounds, plot);
    let first = vertices.next().expect("at least two points");
    stroke.move_to(first);
    let mut area = opacity.map(|alpha| {
        let mut path = PathBuilder::fill();
        path.move_to(point(first.x, bounds.bottom()));
        path.line_to(first);
        (path, alpha)
    });
    let mut last = first;
    for vertex in vertices {
        stroke.line_to(vertex);
        if let Some((path, _)) = &mut area {
            path.line_to(vertex);
        }
        last = vertex;
    }
    let color = rgb(line.color);
    if let Some((mut path, alpha)) = area {
        path.line_to(point(last.x, bounds.bottom()));
        path.close();
        paint_path(path, color.alpha(alpha), window);
    }
    paint_path(stroke, color, window);
}

fn paint_path(builder: PathBuilder, color: Rgba, window: &mut Window) {
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn paint_dot(center: Point<Pixels>, radius: Pixels, color: u32, window: &mut Window) {
    let bounds = Bounds::new(
        point(center.x - radius, center.y - radius),
        size(radius * 2.0, radius * 2.0),
    );
    window.paint_quad(fill(bounds, rgb(color)).corner_radii(radius));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::chart::{Scale, Theme};

    #[test]
    fn only_observed_best_changes_have_step_corners() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(40.0), px(40.0)));
        let plot = Plot {
            span: Span::full(4),
            scale: Scale::Linear { max: 4.0 },
            lines: Vec::new(),
            markers: Vec::new(),
            crosshair: None,
            pinned: None,
            theme: &Theme::DARK,
        };
        let mut line = Line {
            series: Series::Best,
            color: plot.theme.series_best,
            points: vec![(0, 4.0), (1, 3.0), (4, 1.0)],
        };
        let start = point(px(0.0), px(0.0));
        let corner = point(px(10.0), px(0.0));
        let change = point(px(10.0), px(10.0));
        let end = point(px(40.0), px(30.0));
        for series in [Series::Best, Series::Comparison] {
            line.series = series;
            assert!(
                line.vertices(bounds, &plot)
                    .eq([start, corner, change, end])
            );
        }
        line.series = Series::Average;
        assert!(line.vertices(bounds, &plot).eq([start, change, end]));
    }

    #[test]
    fn a_clipped_line_has_no_endpoint_even_when_its_last_pixel_rounds_to_the_edge() {
        let line = Line {
            series: Series::Comparison,
            color: Theme::DARK.series_best,
            points: vec![(0, 1.0), (100_000_001, 0.0)],
        };
        assert!(line.endpoint(Span::full(100_000_000)).is_none());
        assert!(line.endpoint(Span::full(100_000_001)).is_some());
    }
}
