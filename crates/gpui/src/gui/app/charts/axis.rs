//! Both plots and the timeline share the same horizontal scale and gutters.

use gpui::{Div, Stateful, div, prelude::*, px, relative, rgb};
use n_queens_problem::Solver;

use super::{Span, Theme};
use crate::gui::{
    chart::{self, Scale, as_f32},
    widgets::{group_digits, tip},
};

const LEFT: f32 = 44.0;
pub(super) const RIGHT: f32 = 6.0;
const MARKER_GAP: f32 = 14.0;

pub(super) struct Axis {
    span: Span,
    width: f32,
    theme: &'static Theme,
}

pub(super) struct Restart {
    pub(super) first: u32,
    last: u32,
    count: usize,
}

impl Axis {
    pub(super) fn new(span: Span, inner: f32, theme: &'static Theme) -> Self {
        Self {
            span,
            width: inner - LEFT - RIGHT,
            theme,
        }
    }

    pub(super) fn labels(&self, scale: Scale, diversity: bool) -> Div {
        let mut labels = div()
            .relative()
            .flex_shrink_0()
            .w(px(LEFT))
            .text_size(px(10.0))
            .line_height(px(12.0))
            .text_color(rgb(self.theme.muted_text));
        let mut last = -1.0;
        for (fraction, value) in scale.gridlines() {
            // Avoid crowded log labels on short plots. Always retain both limits.
            if fraction < 1.0 && (fraction - last < 0.21 || fraction > 0.79) {
                continue;
            }
            let text = if diversity {
                format!("{:.0}%", fraction * 100.0)
            } else if let Some(value) = value {
                compact(value)
            } else if let Scale::Linear { max } = scale
                && max % 2.0 == 0.0
            {
                compact(max / 2.0)
            } else {
                continue;
            };
            last = fraction;
            labels = labels.child(
                div()
                    .absolute()
                    .right(px(7.0))
                    .top(relative(1.0 - fraction))
                    .h_0()
                    .flex()
                    .items_center()
                    .whitespace_nowrap()
                    .child(text),
            );
        }
        labels
    }

    /// Each target starts at an actual restart. Skip its neighbours by binary
    /// search so a dense, zoomed-out history only builds a screenful of markers.
    pub(super) fn restarts(&self, iterations: &[u32]) -> Vec<Restart> {
        let start = iterations.partition_point(|&i| f64::from(i) < self.span.start);
        let end = iterations.partition_point(|&i| f64::from(i) <= self.span.end);
        let mut remaining = &iterations[start..end];
        let gap = self.span.width() * f64::from(MARKER_GAP / self.width);
        let mut groups = Vec::new();
        while let Some(&first) = remaining.first() {
            let count = remaining.partition_point(|&i| f64::from(i - first) < gap);
            groups.push(Restart {
                first,
                last: remaining[count - 1],
                count,
            });
            remaining = &remaining[count..];
        }
        groups
    }

    pub(super) fn restart_targets(
        &self,
        name: &'static str,
        groups: &[Restart],
        solver: Solver,
    ) -> impl Iterator<Item = Stateful<Div>> {
        let unit = match solver {
            Solver::Ga => "epoch",
            Solver::MinConflicts => "pass",
        };
        groups.iter().map(move |group| {
            let first = group_digits(group.first);
            let text = if group.count == 1 {
                format!("Restart marked at {unit} {first}")
            } else {
                format!(
                    "{} restart markers · {unit} {first}–{} · Zoom in for detail",
                    group.count,
                    group_digits(group.last)
                )
            };
            let iteration = group.first;
            let left = self
                .span
                .fraction(iteration)
                .mul_add(self.width, -MARKER_GAP / 2.0);
            div()
                .id((name, iteration as usize))
                .debug_selector(move || format!("{name}-restart-{iteration}"))
                .absolute()
                .top_0()
                .left(px(left.clamp(0.0, self.width - MARKER_GAP)))
                .w(px(MARKER_GAP))
                .h(px(14.0))
                .tooltip(tip(self.theme, text))
        })
    }

    /// Reserve each label's footprint, including the selected sample, before
    /// placing ticks. Fractional zoom boundaries must not produce duplicate ticks.
    pub(super) fn timeline(
        &self,
        unit: &'static str,
        last: u32,
        cursor: Option<u32>,
        pinned: bool,
    ) -> Div {
        let theme = self.theme;
        let end = chart::iteration(self.span.end).min(last);
        // Tabular digits plus narrow thousands separators and badge padding.
        let digits = last.max(1).ilog10() + 1;
        let width = 7.0_f32.mul_add(as_f32(digits), 10.0);
        let step = tick_step(self.span.width(), self.width, width.max(40.0));
        let mut axis = div()
            .debug_selector(|| "chart-axis".to_owned())
            .relative()
            .flex_shrink_0()
            .h(px(18.0))
            .text_size(px(10.0))
            .text_color(rgb(theme.muted_text))
            .child(
                div()
                    .id("axis-unit")
                    .flex()
                    .items_center()
                    .h_full()
                    .tooltip(tip(theme, unit))
                    .child(if unit == "Epoch / pass" { "Step" } else { unit }),
            );
        let anchor = |fraction: f32, extent: f32| {
            (fraction.mul_add(self.width, LEFT) - extent / 2.0)
                .clamp(LEFT - 6.0, LEFT + self.width + RIGHT - extent)
        };
        let cursor = cursor.filter(|&i| f64::from(i) >= self.span.start && i <= end);
        let selected = cursor.map(|i| anchor(self.span.fraction(i), width));
        let first = chart::iteration((self.span.start / f64::from(step)).ceil());
        // Include the last recorded iteration when it fits after the round ticks.
        let ticks = (first.saturating_mul(step)..=end)
            .step_by(step as usize)
            .chain((end == last).then_some(last));
        let mut right = 0.0;
        for tick in ticks {
            let left = anchor(self.span.fraction(tick), width);
            if left >= right && selected.is_none_or(|x| (x - left).abs() >= width) {
                right = left + width;
                axis = axis.child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px(left))
                        .w(px(width))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(group_digits(tick)),
                );
            }
        }
        if let (Some(i), Some(left)) = (cursor, selected) {
            let color = if pinned {
                theme.changed_text
            } else {
                theme.text
            };
            axis = axis.child(
                div()
                    .debug_selector(|| "chart-cursor-label".to_owned())
                    .absolute()
                    .top_0()
                    .left(px(left))
                    .w(px(width))
                    .h_full()
                    .flex()
                    .justify_center()
                    .items_center()
                    .rounded_md()
                    .bg(rgb(if pinned {
                        theme.accent
                    } else {
                        theme.muted_text
                    })
                    .alpha(0.16))
                    .text_color(rgb(color))
                    .child(group_digits(i)),
            );
        }
        axis
    }
}

/// The smallest of 1, 2 and 5 times a power of ten whose labels have room.
fn tick_step(span: f64, pixels: f32, label: f32) -> u32 {
    let target = span / f64::from((pixels / (label + 8.0)).floor().max(1.0));
    std::iter::successors(Some(1_u32), |power| power.checked_mul(10))
        .flat_map(|power| [1, 2, 5].map(|step| power.saturating_mul(step)))
        .find(|&step| f64::from(step) >= target)
        .unwrap_or(u32::MAX)
}

fn compact(value: f32) -> String {
    if value >= 1_000_000.0 {
        format!("{}M", value / 1_000_000.0)
    } else if value >= 10_000.0 {
        format!("{}k", value / 1_000.0)
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouping_excludes_clipped_restarts_and_splits_when_zoomed() {
        let iterations = [0, 2, 4, 9, 500, 999, 1000];
        let axis = |start, end| Axis::new(Span { start, end }, 330.0, &Theme::DARK);
        let groups = axis(0.1, 999.5).restarts(&iterations);
        assert_eq!(
            groups
                .iter()
                .map(|g| (g.first, g.last, g.count))
                .collect::<Vec<_>>(),
            [(2, 9, 3), (500, 500, 1), (999, 999, 1)]
        );
        let zoomed = axis(2.0, 10.0).restarts(&iterations);
        assert_eq!(
            zoomed.iter().map(|g| g.first).collect::<Vec<_>>(),
            [2, 4, 9]
        );
    }
}
