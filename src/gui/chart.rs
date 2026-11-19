//! The progress charts: conflicts per epoch or pass, and GA population diversity.
//!
//! Each chart has one y-axis. Diversity is a share, not a conflict count, so it gets
//! its own small chart under the conflicts chart, sharing its x-axis, rather than a
//! second axis.

use gpui::{Bounds, PathBuilder, Pixels, Point, Window, fill, point, px, rgb, size};
use n_queens_problem_gpui::run::Sample;

use super::theme::Theme;

/// About one bucket per horizontal pixel of the chart.
pub const BUCKETS: usize = 320;
const LINE_WIDTH: f32 = 2.0;
const DOT_RADIUS: f32 = 4.0;
const DOT_RING: f32 = 2.0;

/// The samples that fall into one horizontal slot of the chart, merged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bucket {
    /// The last iteration in the bucket, which sets its x-position.
    pub iteration: u32,
    /// The lowest best conflicts in the bucket.
    pub best: f32,
    /// The mean of the bucket's average conflicts.
    pub average: f32,
    /// The mean diversity, for GA runs.
    pub diversity: Option<f32>,
    pub restarted: bool,
}

/// Everything the charts draw, prepared once per frame.
pub struct ChartData {
    pub buckets: Vec<Bucket>,
    pub last_iteration: u32,
    /// The top of the conflicts axis, a round number at or above every value.
    pub y_max: f32,
    /// The sample under the pointer, marked with a crosshair.
    pub hovered: Option<Sample>,
    pub theme: &'static Theme,
}

impl ChartData {
    pub fn new(samples: &[Sample], hovered: Option<Sample>, theme: &'static Theme) -> Self {
        let y_max = samples
            .iter()
            .map(|sample| sample.average_conflicts.max(as_f32(sample.best_conflicts)))
            .fold(0.0, f32::max);
        Self {
            buckets: downsample(samples, BUCKETS),
            last_iteration: samples.last().map_or(0, |sample| sample.iteration),
            y_max: nice_ceiling(y_max),
            hovered,
            theme,
        }
    }

    /// Where an iteration sits across the chart, from 0.0 to 1.0.
    fn x(&self, iteration: u32) -> f32 {
        if self.last_iteration == 0 {
            0.0
        } else {
            as_f32(iteration) / as_f32(self.last_iteration)
        }
    }
}

/// Merges samples into at most `buckets` slots by iteration, keeping each slot's
/// lowest best, mean average and diversity, and any restart.
pub fn downsample(samples: &[Sample], buckets: usize) -> Vec<Bucket> {
    let Some(last) = samples.last() else {
        return Vec::new();
    };
    let span = u64::from(last.iteration) + 1;
    let slots = u64::try_from(buckets.max(1)).unwrap_or(u64::MAX);
    let mut merged: Vec<Bucket> = Vec::with_capacity(buckets.min(samples.len()));
    let mut current_slot = None;
    let mut count = 0.0_f32;

    for sample in samples {
        let slot = u64::from(sample.iteration) * slots / span;
        if current_slot == Some(slot) {
            let bucket = merged.last_mut().expect("a slot was opened");
            count += 1.0;
            bucket.iteration = sample.iteration;
            bucket.best = bucket.best.min(as_f32(sample.best_conflicts));
            bucket.average += (sample.average_conflicts - bucket.average) / count;
            if let (Some(mean), Some(value)) = (&mut bucket.diversity, sample.diversity) {
                *mean += (value - *mean) / count;
            }
            bucket.restarted |= sample.restarted;
        } else {
            current_slot = Some(slot);
            count = 1.0;
            merged.push(Bucket {
                iteration: sample.iteration,
                best: as_f32(sample.best_conflicts),
                average: sample.average_conflicts,
                diversity: sample.diversity,
                restarted: sample.restarted,
            });
        }
    }
    merged
}

/// The smallest round number at or above `value`, and at least 1. Round numbers are
/// 1, 1.2, 1.5, 2, 2.5, 3, 4, 5, 6, or 8 times a power of ten, so the axis top stays
/// close to the data.
pub fn nice_ceiling(value: f32) -> f32 {
    if value <= 1.0 {
        return 1.0;
    }
    let magnitude = 10_f32.powf(value.log10().floor());
    [1.0, 1.2, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0]
        .into_iter()
        .map(|step| step * magnitude)
        .find(|candidate| *candidate >= value)
        .unwrap_or(10.0 * magnitude)
}

/// The sample nearest a position across the chart, from 0.0 to 1.0.
pub fn sample_at(samples: &[Sample], fraction: f32) -> Option<Sample> {
    let last = samples.last()?.iteration;
    let target = (fraction.clamp(0.0, 1.0) * as_f32(last)).round();
    let index = samples.partition_point(|sample| as_f32(sample.iteration) < target);
    samples.get(index.min(samples.len() - 1)).copied()
}

pub fn paint_conflicts(bounds: Bounds<Pixels>, data: &ChartData, window: &mut Window) {
    paint_grid(bounds, data.theme, window);
    for bucket in data.buckets.iter().filter(|bucket| bucket.restarted) {
        paint_vertical(
            bounds,
            data.x(bucket.iteration),
            data.theme.chart_restart,
            window,
        );
    }
    let y = |value: f32| value / data.y_max;
    paint_line(
        bounds,
        data.buckets
            .iter()
            .map(|bucket| (data.x(bucket.iteration), y(bucket.average))),
        data.theme.series_average,
        data.theme.panel,
        window,
    );
    paint_line(
        bounds,
        data.buckets
            .iter()
            .map(|bucket| (data.x(bucket.iteration), y(bucket.best))),
        data.theme.series_best,
        data.theme.panel,
        window,
    );
    if let Some(sample) = data.hovered {
        let x = data.x(sample.iteration);
        paint_vertical(bounds, x, data.theme.chart_crosshair, window);
        paint_dot(
            bounds,
            (x, y(sample.average_conflicts)),
            data.theme.series_average,
            data.theme.panel,
            window,
        );
        paint_dot(
            bounds,
            (x, y(as_f32(sample.best_conflicts))),
            data.theme.series_best,
            data.theme.panel,
            window,
        );
    }
}

pub fn paint_diversity(bounds: Bounds<Pixels>, data: &ChartData, window: &mut Window) {
    paint_grid(bounds, data.theme, window);
    paint_line(
        bounds,
        data.buckets.iter().filter_map(|bucket| {
            bucket
                .diversity
                .map(|diversity| (data.x(bucket.iteration), diversity))
        }),
        data.theme.series_diversity,
        data.theme.panel,
        window,
    );
    if let Some(sample) = data.hovered {
        let x = data.x(sample.iteration);
        paint_vertical(bounds, x, data.theme.chart_crosshair, window);
        if let Some(diversity) = sample.diversity {
            paint_dot(
                bounds,
                (x, diversity),
                data.theme.series_diversity,
                data.theme.panel,
                window,
            );
        }
    }
}

/// Hairlines at the bottom, middle, and top of the plot.
fn paint_grid(bounds: Bounds<Pixels>, theme: &Theme, window: &mut Window) {
    for fraction in [0.0, 0.5, 1.0] {
        let y = to_pixel(bounds, (0.0, fraction)).y;
        let top = (y - px(0.5)).min(bounds.bottom() - px(1.0));
        window.paint_quad(fill(
            Bounds::new(point(bounds.left(), top), size(bounds.size.width, px(1.0))),
            rgb(theme.chart_grid),
        ));
    }
}

fn paint_vertical(bounds: Bounds<Pixels>, x: f32, color: u32, window: &mut Window) {
    let left = (to_pixel(bounds, (x, 0.0)).x - px(0.5)).min(bounds.right() - px(1.0));
    window.paint_quad(fill(
        Bounds::new(point(left, bounds.top()), size(px(1.0), bounds.size.height)),
        rgb(color),
    ));
}

fn paint_line(
    bounds: Bounds<Pixels>,
    points: impl Iterator<Item = (f32, f32)>,
    color: u32,
    ring: u32,
    window: &mut Window,
) {
    let points: Vec<_> = points.map(|value| to_pixel(bounds, value)).collect();
    match points.as_slice() {
        [] => {}
        [only] => paint_dot_at(*only, color, ring, window),
        [first, rest @ ..] => {
            let mut builder = PathBuilder::stroke(px(LINE_WIDTH));
            builder.move_to(*first);
            for point in rest {
                builder.line_to(*point);
            }
            if let Ok(path) = builder.build() {
                window.paint_path(path, rgb(color));
            }
        }
    }
}

fn paint_dot(
    bounds: Bounds<Pixels>,
    value: (f32, f32),
    color: u32,
    ring: u32,
    window: &mut Window,
) {
    paint_dot_at(to_pixel(bounds, value), color, ring, window);
}

/// A dot with a ring in the panel color, so it stays legible where it crosses a line.
fn paint_dot_at(center: Point<Pixels>, color: u32, ring: u32, window: &mut Window) {
    for (radius, color) in [(DOT_RADIUS + DOT_RING, ring), (DOT_RADIUS, color)] {
        let radius = px(radius);
        window.paint_quad(
            fill(
                Bounds::new(
                    point(center.x - radius, center.y - radius),
                    size(radius * 2.0, radius * 2.0),
                ),
                rgb(color),
            )
            .corner_radii(radius),
        );
    }
}

/// Maps a chart position, with y measured up from the bottom, to window pixels.
fn to_pixel(bounds: Bounds<Pixels>, (x, y): (f32, f32)) -> Point<Pixels> {
    point(
        bounds.left() + bounds.size.width * x.clamp(0.0, 1.0),
        bounds.bottom() - bounds.size.height * y.clamp(0.0, 1.0),
    )
}

#[allow(
    clippy::cast_precision_loss,
    reason = "Iterations and conflict counts only position marks on screen."
)]
const fn as_f32(value: u32) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(iteration: u32, best: u32, average: f32) -> Sample {
        Sample {
            iteration,
            best_conflicts: best,
            average_conflicts: average,
            diversity: Some(0.5),
            restarted: false,
        }
    }

    fn history(len: u32) -> Vec<Sample> {
        (0..len)
            .map(|iteration| {
                sample(
                    iteration,
                    len - iteration,
                    f32::from(u16::try_from(iteration % 7).unwrap()),
                )
            })
            .collect()
    }

    #[test]
    fn short_histories_keep_every_sample() {
        let samples = history(10);
        let buckets = downsample(&samples, 320);
        assert_eq!(buckets.len(), 10);
        assert_eq!(buckets[3].iteration, 3);
        assert!((buckets[3].best - 7.0).abs() < f32::EPSILON);
    }

    #[test]
    fn long_histories_merge_into_at_most_the_bucket_count() {
        let mut samples = history(10_000);
        samples[5_000].restarted = true;
        let buckets = downsample(&samples, 100);
        assert_eq!(buckets.len(), 100);
        assert_eq!(buckets.last().unwrap().iteration, 9_999);
        assert!((buckets.last().unwrap().best - 1.0).abs() < f32::EPSILON);
        assert_eq!(buckets.iter().filter(|bucket| bucket.restarted).count(), 1);
        // Each bucket averages 100 consecutive samples of 0..7, so means stay in range.
        assert!(
            buckets
                .iter()
                .all(|bucket| (0.0..=6.0).contains(&bucket.average))
        );
    }

    #[test]
    fn merging_keeps_the_lowest_best_and_the_mean_average() {
        let samples = [sample(0, 9, 2.0), sample(1, 4, 4.0), sample(2, 6, 9.0)];
        let buckets = downsample(&samples, 1);
        assert_eq!(buckets.len(), 1);
        assert!((buckets[0].best - 4.0).abs() < f32::EPSILON);
        assert!((buckets[0].average - 5.0).abs() < 1e-5);
        assert_eq!(buckets[0].iteration, 2);
    }

    #[test]
    fn nice_ceiling_rounds_up_to_a_close_round_number() {
        for (value, expected) in [
            (0.0, 1.0),
            (1.3, 1.5),
            (3.0, 3.0),
            (7.0, 8.0),
            (10.0, 10.0),
            (24.0, 25.0),
            (37.0, 40.0),
            (142.0, 150.0),
        ] {
            let actual = nice_ceiling(value);
            assert!((actual - expected).abs() < 1e-3, "{value} -> {actual}");
        }
    }

    #[test]
    fn sample_at_finds_the_nearest_iteration() {
        let samples = history(101);
        assert_eq!(sample_at(&samples, 0.0).unwrap().iteration, 0);
        assert_eq!(sample_at(&samples, 0.5).unwrap().iteration, 50);
        assert_eq!(sample_at(&samples, 1.0).unwrap().iteration, 100);
        assert_eq!(sample_at(&samples, 2.0).unwrap().iteration, 100);
        assert!(sample_at(&[], 0.5).is_none());
    }

    #[test]
    fn y_axis_covers_every_value() {
        let data = ChartData::new(
            &[sample(0, 3, 37.0), sample(1, 1, 12.0)],
            None,
            &Theme::DARK,
        );
        assert!((data.y_max - 40.0).abs() < 1e-4);
        assert_eq!(data.last_iteration, 1);
    }
}
