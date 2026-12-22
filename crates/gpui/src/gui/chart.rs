//! The progress charts: conflicts per epoch or pass, GA population diversity, and two
//! runs' best conflicts side by side.
//!
//! Each chart has one y-axis. Diversity is a share, not a conflict count, so it gets
//! its own small chart under the conflicts chart, sharing its x-axis, rather than a
//! second axis. Every chart shows a [`Span`] of iterations, the whole run unless the
//! user has zoomed in.

use std::{
    cell::RefCell,
    ops::{Deref, RangeInclusive},
    rc::Rc,
};

use n_queens_problem::run::Sample;

use super::theme::Theme;

mod paint;
pub use paint::paint;

/// About one bucket per horizontal pixel of the chart.
pub const BUCKETS: usize = 320;
/// The fewest iterations a zoomed chart shows.
const MIN_SPAN: f64 = 8.0;
/// The smallest gap between two labelled gridlines, as a share of the plot's height,
/// so their labels do not overlap on the shortest plot.
const MIN_LABEL_GAP: f32 = 0.12;
/// A log axis starts at zero while any count it shows is below this. Higher counts
/// raise it, or the empty decades below them would flatten the progress.
const MIN_RAISED: f32 = 10.0;
/// The round numbers in a decade, as multiples of its power of ten.
const STEPS: [f32; 11] = [1.0, 1.2, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0];

/// The iterations a chart shows across its width, from `start` to `end`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub start: f64,
    pub end: f64,
}

impl Span {
    /// A whole run whose last iteration is `last`. It is at least one iteration
    /// wide, so a run with only its starting board still has an x-axis.
    pub fn full(last: u32) -> Self {
        Self {
            start: 0.0,
            end: f64::from(last.max(1)),
        }
    }

    pub fn width(self) -> f64 {
        self.end - self.start
    }

    /// The iteration at a position across the chart, from 0.0 to 1.0.
    pub fn at(self, fraction: f32) -> f64 {
        f64::from(fraction).mul_add(self.width(), self.start)
    }

    /// Where an iteration sits across the chart; 0.0 to 1.0 when it is in the span.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "Positions on screen need far less than f32's precision."
    )]
    pub fn fraction(self, iteration: u32) -> f32 {
        ((f64::from(iteration) - self.start) / self.width()) as f32
    }

    /// Scales the span by `factor` around the iteration at `anchor`, a position
    /// across the chart, so that iteration stays under the pointer. A factor below
    /// one zooms in. Returns `None` once the span covers the whole run.
    pub fn zoom(self, anchor: f32, factor: f64, last: u32) -> Option<Self> {
        let full = Self::full(last);
        let width = (self.width() * factor).clamp(MIN_SPAN.min(full.width()), full.width());
        if width >= full.width() {
            return None;
        }
        let start = f64::from(anchor).mul_add(-width, self.at(anchor));
        Some(
            Self {
                start,
                end: start + width,
            }
            .within(full),
        )
    }

    /// Moves the span by `fraction` of its width, staying within the whole run.
    pub fn pan(self, fraction: f64, last: u32) -> Self {
        let shift = fraction * self.width();
        Self {
            start: self.start + shift,
            end: self.end + shift,
        }
        .within(Self::full(last))
    }

    /// The span shifted, keeping its width, so it lies inside `full`.
    fn within(self, full: Self) -> Self {
        let width = self.width().min(full.width());
        let start = self.start.clamp(full.start, full.end - width);
        Self {
            start,
            end: start + width,
        }
    }
}

/// How conflict counts map to height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scale {
    Linear {
        max: f32,
    },
    /// Logarithmic in one plus the value, so an axis can start at zero and small
    /// counts stay readable next to large ones.
    Log {
        min: f32,
        max: f32,
    },
}

impl Scale {
    /// A conflicts axis whose top is a round number at or above `highest`. A log axis
    /// starts at a round number below `lowest` once that is [`MIN_RAISED`] or more.
    pub fn conflicts(lowest: f32, highest: f32, log: bool) -> Self {
        let max = nice_ceiling(highest);
        if log {
            // With no series shown, `lowest` is above `highest`.
            let raised = (MIN_RAISED..=highest).contains(&lowest);
            let min = if raised { nice_floor(lowest) } else { 0.0 };
            Self::Log { min, max }
        } else {
            Self::Linear { max }
        }
    }

    /// The share axis for diversity, from 0 to 100 %.
    pub const SHARE: Self = Self::Linear { max: 1.0 };

    /// The axis's top; the gridlines label it on screen.
    #[cfg(test)]
    const fn max(self) -> f32 {
        match self {
            Self::Linear { max } | Self::Log { max, .. } => max,
        }
    }

    /// Where a value sits up the chart, from 0.0 at the bottom to 1.0 at the top.
    fn fraction(self, value: f32) -> f32 {
        match self {
            Self::Linear { max } => value / max,
            Self::Log { min, max } => {
                let bottom = min.ln_1p();
                (value.max(0.0).ln_1p() - bottom) / (max.ln_1p() - bottom)
            }
        }
    }

    /// Hairlines across the chart, as fractions up it, each with the value to label it
    /// with, if any. A linear axis labels its bottom and top and halves the height
    /// between them; a log axis also marks each power of ten inside it, labelled where
    /// the label has room. One within a decade marks round numbers that have room.
    pub fn gridlines(self) -> Vec<(f32, Option<f32>)> {
        match self {
            Self::Linear { max } => vec![(0.0, Some(0.0)), (0.5, None), (1.0, Some(max))],
            Self::Log { min, max } => {
                let mut lines = vec![(0.0, Some(min))];
                let mut labelled = 0.0;
                let within_decade = max < 10.0 * min;
                let steps = if within_decade { &STEPS[..] } else { &[1.0] };
                let powers = std::iter::successors(Some(magnitude(min.max(1.0))), |power| {
                    Some(power * 10.0)
                });
                let marks = powers
                    .take_while(|&power| power < max)
                    .flat_map(|power| steps.iter().map(move |step| step * power))
                    .filter(|&mark| mark > min && mark < max);
                for mark in marks {
                    let fraction = self.fraction(mark);
                    let fits =
                        fraction - labelled >= MIN_LABEL_GAP && 1.0 - fraction >= MIN_LABEL_GAP;
                    if fits {
                        labelled = fraction;
                    }
                    if fits || !within_decade {
                        lines.push((fraction, fits.then_some(mark)));
                    }
                }
                lines.push((1.0, Some(max)));
                lines
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Series {
    Best,
    Average,
    Diversity,
    Comparison,
}

/// A series drawn as a line through `(iteration, value)` points.
pub struct Line {
    series: Series,
    pub color: u32,
    pub points: Vec<(u32, f32)>,
}

/// The iteration under the pointer, with a dot on each line there.
pub struct Crosshair {
    pub iteration: u32,
    /// Each dot's value and color.
    pub dots: Vec<(f32, u32)>,
}

/// Everything one chart draws, prepared once per frame.
pub struct Plot {
    pub span: Span,
    pub scale: Scale,
    /// Drawn in order, so later lines lie on top.
    pub lines: Vec<Line>,
    /// Iterations marked with a vertical line, such as restarts.
    pub markers: Vec<u32>,
    pub crosshair: Option<Crosshair>,
    pub pinned: Option<u32>,
    pub theme: &'static Theme,
}

/// What a run's charts draw: the two conflict series, and the restarts both plots mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub best: bool,
    pub average: bool,
    pub restarts: bool,
}

/// A run's best and average conflicts. `buckets` is the run merged for `span`,
/// from [`Samples::buckets`].
pub fn conflicts_plot(
    buckets: &[Sample],
    span: Span,
    hovered: Option<Sample>,
    shown: Shown,
    log: bool,
    theme: &'static Theme,
) -> Plot {
    let (lowest, highest) = extent(buckets.iter().flat_map(|bucket| {
        let best = shown.best.then_some(as_f32(bucket.best_conflicts));
        let average = shown.average.then_some(bucket.average_conflicts);
        best.into_iter().chain(average)
    }));
    let series = |series, color, value: fn(&Sample) -> f32| Line {
        series,
        color,
        points: buckets
            .iter()
            .map(|bucket| (bucket.iteration, value(bucket)))
            .collect(),
    };
    let average = shown.average.then(|| {
        series(Series::Average, theme.series_average, |sample| {
            sample.average_conflicts
        })
    });
    let best = shown.best.then(|| {
        series(Series::Best, theme.series_best, |sample| {
            as_f32(sample.best_conflicts)
        })
    });
    let crosshair = hovered.map(|sample| Crosshair {
        iteration: sample.iteration,
        dots: [
            shown
                .average
                .then_some((sample.average_conflicts, theme.series_average)),
            shown
                .best
                .then_some((as_f32(sample.best_conflicts), theme.series_best)),
        ]
        .into_iter()
        .flatten()
        .collect(),
    });
    Plot {
        pinned: None,
        span,
        scale: Scale::conflicts(lowest, highest, log),
        lines: average.into_iter().chain(best).collect(),
        markers: Vec::new(),
        crosshair,
        theme,
    }
}

/// A GA run's share of distinct boards in its population. `buckets` is the run
/// merged for `span`, from [`Samples::buckets`].
pub fn diversity_plot(
    buckets: &[Sample],
    span: Span,
    hovered: Option<Sample>,
    theme: &'static Theme,
) -> Plot {
    Plot {
        pinned: None,
        span,
        scale: Scale::SHARE,
        lines: vec![Line {
            series: Series::Diversity,
            color: theme.series_diversity,
            points: buckets
                .iter()
                .filter_map(|bucket| bucket.diversity.map(|share| (bucket.iteration, share)))
                .collect(),
        }],
        markers: Vec::new(),
        crosshair: hovered.map(|sample| Crosshair {
            iteration: sample.iteration,
            dots: sample
                .diversity
                .map(|share| (share, theme.series_diversity))
                .into_iter()
                .collect(),
        }),
        theme,
    }
}

/// Two runs' best conflicts on one axis: run A in the best-conflicts color and run B
/// in the average color, a pair checked for color-vision deficiency.
pub fn compare_plot(
    runs: [&[Sample]; 2],
    shown: [bool; 2],
    span: Span,
    hovered: Option<u32>,
    log: bool,
    theme: &'static Theme,
) -> Plot {
    let colors = [theme.series_best, theme.series_average];
    let buckets = runs.map(|samples| downsample(visible(samples, span), BUCKETS));
    let (lowest, highest) = extent(
        buckets
            .iter()
            .zip(shown)
            .filter(|(_, shown)| *shown)
            .flat_map(|(buckets, _)| buckets.iter().map(|bucket| as_f32(bucket.best_conflicts))),
    );
    let lines = buckets
        .iter()
        .zip(colors)
        .zip(shown)
        .filter(|(_, shown)| *shown)
        .map(|((buckets, color), _)| Line {
            series: Series::Comparison,
            color,
            points: buckets
                .iter()
                .map(|bucket| (bucket.iteration, as_f32(bucket.best_conflicts)))
                .collect(),
        })
        .collect();
    let crosshair = hovered.map(|iteration| Crosshair {
        iteration,
        dots: runs
            .iter()
            .zip(colors)
            .zip(shown)
            .filter(|(_, shown)| *shown)
            .filter_map(|((samples, color), _)| {
                sample_near(samples, f64::from(iteration))
                    .map(|sample| (as_f32(sample.best_conflicts), color))
            })
            .collect(),
    });
    Plot {
        pinned: None,
        span,
        scale: Scale::conflicts(lowest, highest, log),
        lines,
        markers: Vec::new(),
        crosshair,
        theme,
    }
}

/// The samples in `span`, plus one on each side so lines run to the chart's edges.
pub fn visible(samples: &[Sample], span: Span) -> &[Sample] {
    let first = samples
        .partition_point(|sample| f64::from(sample.iteration) < span.start)
        .saturating_sub(1);
    let end = (samples.partition_point(|sample| f64::from(sample.iteration) <= span.end) + 1)
        .min(samples.len());
    samples.get(first..end).unwrap_or_default()
}

/// A run's samples, with the buckets last drawn from them.
///
/// Merging a long run is linear in its length, and the panel redraws on every pointer
/// move and every slice of a running search. Frames that add no samples and keep the
/// span reuse the buckets. Samples only change through methods that drop them.
#[derive(Debug, Default)]
pub struct Samples {
    all: Vec<Sample>,
    restarts: Vec<u32>,
    buckets: RefCell<Option<(Span, Rc<[Sample]>)>>,
}

impl Samples {
    pub fn extend(&mut self, samples: impl IntoIterator<Item = Sample>) {
        let before = self.all.len();
        self.all.extend(samples);
        if self.all.len() != before {
            self.restarts.extend(
                self.all[before..]
                    .iter()
                    .filter_map(|sample| sample.restarted.then_some(sample.iteration)),
            );
            self.buckets.get_mut().take();
        }
    }

    pub fn clear(&mut self) {
        self.all.clear();
        self.restarts.clear();
        self.buckets.get_mut().take();
    }

    pub fn replace(&mut self, samples: &[Sample]) {
        self.clear();
        self.extend(samples.iter().copied());
    }

    /// Recorded restart iterations, in the same order as the run's samples.
    pub fn restarts(&self) -> &[u32] {
        &self.restarts
    }

    /// How many iterations the displayed best has gone unchanged. Best counts
    /// only fall, so even a long plateau takes one binary search. In a saved run
    /// the change may have come anywhere between two retained samples.
    pub(super) fn unchanged_at(&self, iteration: u32, best: u32) -> Option<RangeInclusive<u32>> {
        let index = self.partition_point(|sample| sample.best_conflicts > best);
        let latest_change = self.get(index)?.iteration;
        let earliest_change = self[..index].last().map_or(0, |prev| prev.iteration + 1);
        Some(iteration - latest_change..=iteration - earliest_change)
    }

    /// The samples in `span` merged into at most [`BUCKETS`] slots.
    pub fn buckets(&self, span: Span) -> Rc<[Sample]> {
        if let Some((cached_span, buckets)) = &*self.buckets.borrow()
            && *cached_span == span
        {
            return Rc::clone(buckets);
        }
        let buckets: Rc<[Sample]> = downsample(visible(&self.all, span), BUCKETS).into();
        *self.buckets.borrow_mut() = Some((span, Rc::clone(&buckets)));
        buckets
    }
}

impl Deref for Samples {
    type Target = [Sample];

    fn deref(&self) -> &[Sample] {
        &self.all
    }
}

/// Merges samples into at most `buckets` slots by iteration, keeping each slot's
/// last iteration, lowest best, mean average and diversity, and any restart.
/// Keep the starting board in its own slot so even a saved run has a baseline.
pub fn downsample(samples: &[Sample], buckets: usize) -> Vec<Sample> {
    let mut merged = Vec::with_capacity(buckets.min(samples.len()));
    let samples = match samples {
        [start, rest @ ..] if start.iteration == 0 && buckets > 1 => {
            merged.push(*start);
            rest
        }
        _ => samples,
    };
    let (Some(first), Some(last)) = (samples.first(), samples.last()) else {
        return merged;
    };
    let span = u64::from(last.iteration - first.iteration) + 1;
    let slots = u64::try_from((buckets - merged.len()).max(1)).unwrap_or(u64::MAX);
    let mut current_slot = None;
    let mut count = 0.0_f32;

    for sample in samples {
        let slot = u64::from(sample.iteration - first.iteration) * slots / span;
        if current_slot == Some(slot) {
            let bucket = merged.last_mut().expect("a slot was opened");
            count += 1.0;
            bucket.iteration = sample.iteration;
            bucket.best_conflicts = bucket.best_conflicts.min(sample.best_conflicts);
            bucket.average_conflicts +=
                (sample.average_conflicts - bucket.average_conflicts) / count;
            if let (Some(mean), Some(value)) = (&mut bucket.diversity, sample.diversity) {
                *mean += (value - *mean) / count;
            }
            bucket.restarted |= sample.restarted;
        } else {
            current_slot = Some(slot);
            count = 1.0;
            merged.push(*sample);
        }
    }
    merged
}

/// The lowest and highest of some counts; infinity and zero for none.
fn extent(values: impl Iterator<Item = f32>) -> (f32, f32) {
    values.fold((f32::INFINITY, 0.0), |(lowest, highest), value| {
        (lowest.min(value), highest.max(value))
    })
}

/// The power of ten at or below `value`.
fn magnitude(value: f32) -> f32 {
    10_f32.powf(value.log10().floor())
}

/// The largest round number at least 5 % below `value`, so the lowest point stays
/// clear of the axis and the axis never has zero height.
fn nice_floor(value: f32) -> f32 {
    let magnitude = magnitude(value);
    STEPS
        .into_iter()
        .rev()
        .map(|step| step * magnitude)
        .find(|candidate| candidate * 1.05 <= value)
        .unwrap_or(0.8 * magnitude)
}

/// The smallest round number at or above `value`, and at least 1. Round numbers are
/// [`STEPS`] times a power of ten, so the axis top stays close to the data.
pub fn nice_ceiling(value: f32) -> f32 {
    if value <= 1.0 {
        return 1.0;
    }
    let magnitude = magnitude(value);
    STEPS
        .into_iter()
        .map(|step| step * magnitude)
        .find(|candidate| *candidate >= value)
        .unwrap_or(10.0 * magnitude)
}

/// The sample nearest a position across a chart showing `span`, from 0.0 to 1.0.
pub fn sample_at(samples: &[Sample], span: Span, fraction: f32) -> Option<Sample> {
    // At fractional zoom boundaries, snap to a visible marker. Saved runs
    // can have gaps wider than the zoomed span.
    let first = samples.partition_point(|sample| f64::from(sample.iteration) < span.start);
    let end = samples.partition_point(|sample| f64::from(sample.iteration) <= span.end);
    let visible = samples.get(first..end)?;
    let last = visible.last()?;
    let target = span
        .at(fraction.clamp(0.0, 1.0))
        .min(f64::from(last.iteration));
    sample_near(visible, target)
}

/// The sample nearest `iteration`, or `None` past the run's last iteration.
pub fn sample_near(samples: &[Sample], iteration: f64) -> Option<Sample> {
    let last = samples.last()?;
    let target = iteration.round();
    if target > f64::from(last.iteration) {
        return None;
    }
    let index = samples.partition_point(|sample| f64::from(sample.iteration) < iteration);
    let next = samples.get(index).unwrap_or(last);
    if let Some(previous) = index.checked_sub(1).and_then(|i| samples.get(i))
        && iteration - f64::from(previous.iteration) < f64::from(next.iteration) - iteration
    {
        return Some(*previous);
    }
    Some(*next)
}

#[allow(
    clippy::cast_precision_loss,
    reason = "Iterations and conflict counts only position marks on screen."
)]
pub const fn as_f32(value: u32) -> f32 {
    value as f32
}

/// The iteration at `position`, a whole point on a [`Span`].
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "A span lies within its runs' iterations, which fit u32."
)]
pub const fn iteration(position: f64) -> u32 {
    position.max(0.0) as u32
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

    const SHOW_BOTH: Shown = Shown {
        best: true,
        average: true,
        restarts: false,
    };

    #[test]
    fn plateau_age_follows_the_cursor_not_the_latest_board_or_restart() {
        let mut samples = Samples::default();
        samples.extend([
            sample(0, 7, 9.0),
            sample(1, 7, 8.0),
            sample(2, 4, 6.0),
            Sample {
                restarted: true,
                ..sample(3, 4, 8.0)
            },
            sample(4, 1, 4.0),
        ]);
        assert_eq!(samples.unchanged_at(1, 7), Some(1..=1));
        assert_eq!(samples.unchanged_at(2, 4), Some(0..=0));
        assert_eq!(samples.unchanged_at(3, 4), Some(1..=1));
        assert_eq!(samples.unchanged_at(4, 1), Some(0..=0));
    }

    #[test]
    fn saved_run_keeps_the_start_and_bounds_unobserved_improvements() {
        let mut samples = Samples::default();
        let run = [
            sample(0, 7, 9.0),
            sample(1, 4, 6.0),
            sample(2, 4, 5.0),
            sample(3, 4, 5.0),
            sample(4, 4, 5.0),
        ];
        samples.extend(downsample(&run, 3));
        assert_eq!(samples[0], run[0]);
        assert_eq!(samples.unchanged_at(2, 4), Some(0..=1));
        assert_eq!(samples.unchanged_at(4, 4), Some(2..=3));

        // Older saved runs merged the starting board into the first bucket.
        samples.replace(&run[2..]);
        assert_eq!(samples.unchanged_at(4, 4), Some(2..=4));
    }

    #[test]
    fn short_histories_keep_every_sample() {
        let samples = history(10);
        assert_eq!(downsample(&samples, 320), samples);
    }

    #[test]
    fn long_histories_merge_into_at_most_the_bucket_count() {
        let mut samples = history(10_000);
        samples[5_000].restarted = true;
        let buckets = downsample(&samples, 100);
        assert_eq!(buckets.len(), 100);
        assert_eq!(buckets.last().unwrap().iteration, 9_999);
        assert_eq!(buckets.last().unwrap().best_conflicts, 1);
        assert_eq!(buckets.iter().filter(|bucket| bucket.restarted).count(), 1);
        // Each bucket averages 100 consecutive samples of 0..7, so means stay in range.
        assert!(
            buckets
                .iter()
                .all(|bucket| (0.0..=6.0).contains(&bucket.average_conflicts))
        );
    }

    #[test]
    fn merging_keeps_the_lowest_best_and_the_mean_average() {
        let samples = [sample(0, 9, 2.0), sample(1, 4, 4.0), sample(2, 6, 9.0)];
        let buckets = downsample(&samples, 1);
        assert_eq!(buckets.len(), 1);
        assert_eq!(buckets[0].best_conflicts, 4);
        assert!((buckets[0].average_conflicts - 5.0).abs() < 1e-5);
        assert_eq!(buckets[0].iteration, 2);
    }

    #[test]
    fn downsampling_a_slice_spreads_its_own_range_over_the_buckets() {
        let samples = history(10_000);
        let buckets = downsample(&samples[9_000..9_010], 320);
        assert_eq!(buckets.len(), 10, "a narrow slice keeps every sample");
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
    fn sample_at_finds_the_nearest_iteration_in_the_span() {
        let samples = history(101);
        let full = Span::full(100);
        assert_eq!(sample_at(&samples, full, 0.0).unwrap().iteration, 0);
        assert_eq!(sample_at(&samples, full, 0.5).unwrap().iteration, 50);
        assert_eq!(sample_at(&samples, full, 1.0).unwrap().iteration, 100);
        assert_eq!(sample_at(&samples, full, 2.0).unwrap().iteration, 100);
        assert!(sample_at(&[], full, 0.5).is_none());

        let zoomed = Span {
            start: 20.0,
            end: 40.0,
        };
        assert_eq!(sample_at(&samples, zoomed, 0.0).unwrap().iteration, 20);
        assert_eq!(sample_at(&samples, zoomed, 0.5).unwrap().iteration, 30);
    }

    #[test]
    fn sparse_history_snaps_to_the_closer_sample() {
        let samples = [sample(0, 3, 5.0), sample(20, 1, 2.0)];
        assert_eq!(sample_near(&samples, 1.0).unwrap().iteration, 0);
        assert_eq!(sample_near(&samples, 11.0).unwrap().iteration, 20);
        let span = Span {
            start: 0.1,
            end: 20.0,
        };
        assert_eq!(sample_at(&samples, span, 0.0).unwrap().iteration, 20);
    }

    #[test]
    fn sample_near_is_empty_past_the_end_of_a_run() {
        let samples = history(11);
        assert_eq!(sample_near(&samples, 4.4).unwrap().iteration, 4);
        assert_eq!(sample_near(&samples, 10.0).unwrap().iteration, 10);
        assert!(sample_near(&samples, 11.0).is_none());
    }

    #[test]
    fn visible_keeps_the_span_and_one_sample_beyond_each_edge() {
        let samples = history(100);
        let span = Span {
            start: 10.5,
            end: 20.0,
        };
        let shown = visible(&samples, span);
        assert_eq!(shown.first().unwrap().iteration, 10);
        assert_eq!(shown.last().unwrap().iteration, 21);
        assert_eq!(visible(&samples, Span::full(99)).len(), 100);
    }

    #[test]
    fn zooming_keeps_the_anchor_under_the_pointer() {
        let full = Span::full(1_000);
        let zoomed = full.zoom(0.25, 0.5, 1_000).unwrap();
        assert!((zoomed.width() - 500.0).abs() < 1e-9);
        assert!((zoomed.at(0.25) - full.at(0.25)).abs() < 1e-9);

        // Zooming out past the whole run returns to following it.
        assert!(zoomed.zoom(0.5, 3.0, 1_000).is_none());
        // Zooming in stops at the narrowest span.
        let narrowest = full.zoom(0.5, 1e-6, 1_000).unwrap();
        assert!((narrowest.width() - MIN_SPAN).abs() < 1e-9);
    }

    #[test]
    fn panning_stays_within_the_run() {
        let span = Span {
            start: 100.0,
            end: 200.0,
        };
        let moved = span.pan(0.5, 1_000);
        assert!((moved.start - 150.0).abs() < 1e-9);
        let left = span.pan(-5.0, 1_000);
        assert!(left.start.abs() < 1e-9 && (left.width() - 100.0).abs() < 1e-9);
        let right = span.pan(50.0, 1_000);
        assert!((right.end - 1_000.0).abs() < 1e-9);
    }

    #[test]
    fn log_scale_keeps_zero_at_the_bottom_and_lifts_small_values() {
        let linear = Scale::conflicts(0.0, 400.0, false);
        let log = Scale::conflicts(0.0, 400.0, true);
        assert!(log.fraction(0.0).abs() < f32::EPSILON);
        assert!((log.fraction(log.max()) - 1.0).abs() < 1e-6);
        assert!(log.fraction(3.0) > 4.0 * linear.fraction(3.0));
    }

    #[test]
    fn log_axis_labels_powers_of_ten_that_have_room() {
        let labels = |max: f32| -> Vec<f32> {
            Scale::conflicts(0.0, max, true)
                .gridlines()
                .into_iter()
                .filter_map(|(_, label)| label)
                .collect()
        };
        assert_eq!(labels(80.0), [0.0, 1.0, 10.0, 80.0]);
        // 1 sits too close to 0 on an axis up to 1,000 to fit a label.
        assert_eq!(labels(1_000.0), [0.0, 10.0, 100.0, 1_000.0]);
        // 10 would sit just under the top of 12, so only its hairline shows.
        assert_eq!(labels(12.0), [0.0, 1.0, 12.0]);
        assert_eq!(
            Scale::conflicts(0.0, 12.0, true).gridlines().len(),
            4,
            "an unlabelled hairline at 10"
        );
    }

    #[test]
    fn log_axis_rises_to_large_counts_and_returns_to_zero_for_small_ones() {
        let labels = |lowest, highest| -> Vec<f32> {
            Scale::conflicts(lowest, highest, true)
                .gridlines()
                .into_iter()
                .filter_map(|(_, label)| label)
                .collect()
        };
        assert_eq!(labels(311.0, 588.0), [250.0, 300.0, 400.0, 500.0, 600.0]);
        assert_eq!(labels(60.0, 3_000.0), [50.0, 100.0, 1_000.0, 3_000.0]);
        assert_eq!(labels(9.0, 80.0), [0.0, 1.0, 10.0, 80.0]);

        // Halving the conflicts of a large board takes much of the height.
        let scale = Scale::conflicts(311.0, 588.0, true);
        assert!(scale.fraction(588.0) - scale.fraction(311.0) > 0.6);

        // A single count on a round number still has an axis around it.
        for count in [10.0, 100.0, 120.0, 4_000.0] {
            let fraction = Scale::conflicts(count, count, true).fraction(count);
            assert!((0.1..=1.0).contains(&fraction), "{count} at {fraction}");
        }
        let hidden = Shown {
            best: false,
            average: false,
            restarts: false,
        };
        let samples = [sample(0, 300, 400.0)];
        let plot = conflicts_plot(&samples, Span::full(1), None, hidden, true, &Theme::DARK);
        assert_eq!(plot.scale, Scale::Log { min: 0.0, max: 1.0 });
    }

    #[test]
    fn conflicts_axis_covers_only_the_shown_series() {
        let samples = [sample(0, 3, 37.0), sample(1, 1, 12.0)];
        let plot = conflicts_plot(
            &samples,
            Span::full(1),
            None,
            SHOW_BOTH,
            false,
            &Theme::DARK,
        );
        assert!((plot.scale.max() - 40.0).abs() < 1e-4);
        assert_eq!(plot.lines.len(), 2);

        let best_only = Shown {
            average: false,
            ..SHOW_BOTH
        };
        let plot = conflicts_plot(
            &samples,
            Span::full(1),
            None,
            best_only,
            false,
            &Theme::DARK,
        );
        assert!((plot.scale.max() - 3.0).abs() < 1e-4);
        assert_eq!(plot.lines.len(), 1);
    }

    #[test]
    fn compare_marks_only_runs_that_reach_the_hovered_iteration() {
        let short = history(5);
        let long = history(50);
        let plot = compare_plot(
            [&short, &long],
            [true, true],
            Span::full(49),
            Some(20),
            true,
            &Theme::DARK,
        );
        assert_eq!(plot.lines.len(), 2);
        assert_eq!(plot.crosshair.unwrap().dots.len(), 1);
        assert!((plot.scale.max() - 50.0).abs() < 1e-4);
    }

    #[test]
    fn restarts_follow_new_samples_and_changes_of_run() {
        let restart = |iteration| Sample {
            restarted: true,
            ..sample(iteration, 1, 2.0)
        };
        let mut samples = Samples::default();
        samples.extend([sample(0, 3, 5.0), restart(2)]);
        samples.extend([restart(3), sample(4, 1, 2.0), restart(7)]);
        assert_eq!(samples.restarts(), &[2, 3, 7]);

        samples.replace(&[restart(1), sample(9, 0, 1.0)]);
        assert_eq!(samples.restarts(), &[1]);
        samples.clear();
        assert_eq!(samples.restarts(), [0_u32; 0]);
    }

    #[test]
    fn buckets_follow_new_samples_and_spans() {
        let mut samples = Samples::default();
        samples.extend(history(100));
        let full = Span::full(99);
        assert_eq!(samples.buckets(full).last().unwrap().iteration, 99);

        samples.extend(history(150).into_iter().skip(100));
        assert_eq!(samples.buckets(full).last().unwrap().iteration, 100);
        assert_eq!(
            samples.buckets(Span::full(149)).last().unwrap().iteration,
            149
        );

        samples.replace(&history(10));
        assert_eq!(samples.buckets(Span::full(149)).len(), 10);
        samples.clear();
        assert!(samples.buckets(Span::full(149)).is_empty());
    }
}
