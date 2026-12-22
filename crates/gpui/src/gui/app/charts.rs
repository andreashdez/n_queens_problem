//! The chart panel: the run on the board, or runs A and B compared. Scrolling zooms
//! around the pointer, dragging scrubs or pans, double-clicking resets the view, and
//! clicking a legend entry hides or shows its series.

mod axis;
mod controls;

use std::rc::Rc;

use gpui::{
    Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Role,
    ScrollEvent, Stateful, canvas, div, prelude::*, px, rgb,
};
use n_queens_problem::{Solver, run::Sample};

use super::{BOTH_EDGES, ChartDrag, ChartTab, NQueensApp, SCROLL_LINE, ZOOM_PER_PIXEL, comparison};
use crate::gui::{
    chart::{self, Plot, Span},
    history::{self, Entry},
    theme::Theme,
};
use axis::{Axis, Restart};

/// What the diversity plot shows, in words.
const DIVERSITY: &str = "Share of distinct boards in the population by epoch";

impl NQueensApp {
    /// Runs A and B while the panel compares them.
    fn compared(&self) -> Option<[&Entry; 2]> {
        if self.chart_tab == ChartTab::Compare {
            self.runs.pair()
        } else {
            None
        }
    }

    /// The last iteration the panel can show.
    fn chart_last_iteration(&self) -> u32 {
        let last = |samples: &[Sample]| samples.last().map_or(0, |sample| sample.iteration);
        self.compared().map_or_else(
            || last(&self.history),
            |[a, b]| last(&a.samples).max(last(&b.samples)),
        )
    }

    fn visible_span(&self) -> Span {
        self.chart_span
            .unwrap_or_else(|| Span::full(self.chart_last_iteration()))
    }

    /// Where `position` lies across the plots, from 0.0 to 1.0, and the plots' width.
    fn plot_fraction(&self, position: Point<Pixels>) -> Option<(f32, Pixels)> {
        let bounds = self.plot_bounds.get()?;
        let fraction = ((position.x - bounds.left()) / bounds.size.width).clamp(0.0, 1.0);
        Some((fraction, bounds.size.width))
    }

    /// A new span, or `None` once it covers the whole run again.
    fn set_span(&mut self, span: Option<Span>) {
        let full = Span::full(self.chart_last_iteration());
        self.chart_span = span.filter(|span| *span != full);
    }

    /// The iteration the keys picked, while the panel compares two runs.
    pub(super) fn compare_cursor(&self) -> Option<u32> {
        self.compared().and(self.compare_pin)
    }

    /// The iteration under the pointer, or else the one the keys picked in a comparison.
    fn hovered_iteration(&self, span: Span) -> Option<u32> {
        if self.compared().is_some() {
            self.chart_hover
                .map(|fraction| chart::iteration(span.at(fraction).round()))
                .or(self.compare_pin)
        } else {
            chart::sample_at(&self.history, span, self.chart_hover?).map(|sample| sample.iteration)
        }
    }

    /// Whether there is a recorded sample to pin.
    pub(super) fn can_step_samples(&self) -> bool {
        !self.history.is_empty() || self.compared().is_some()
    }

    /// Moves a comparison's cursor to the nearest iteration that either run recorded,
    /// after the cursor or before it. It starts at the end of the longer run.
    fn step_comparison(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(pair) = self.compared() else {
            return;
        };
        let at = self
            .compare_pin
            .unwrap_or_else(|| self.chart_last_iteration());
        let iterations = pair.into_iter().filter_map(|run| {
            let samples = &run.samples;
            let index = if forward {
                samples.partition_point(|sample| sample.iteration <= at)
            } else {
                samples
                    .partition_point(|sample| sample.iteration < at)
                    .checked_sub(1)?
            };
            samples.get(index).map(|sample| sample.iteration)
        });
        let next = if forward {
            iterations.min()
        } else {
            iterations.max()
        };
        if let Some(iteration) = next {
            self.reveal_iteration(iteration);
            self.compare_pin = next;
            self.chart_hover = None;
            cx.notify();
        }
    }

    /// Pins the sample `step` places from the pinned one, or from the latest. In a
    /// comparison, the cursor moves over both runs instead.
    pub(super) fn step_sample(&mut self, step: isize, cx: &mut Context<Self>) {
        if self.compared().is_some() {
            self.step_comparison(step > 0, cx);
            return;
        }
        let index = self.timeline.pin.map_or_else(
            || self.history.len().saturating_sub(1),
            |pin| {
                self.history
                    .partition_point(|sample| sample.iteration < pin.iteration)
            },
        );
        let next = index
            .checked_add_signed(step)
            .and_then(|index| self.history.get(index));
        if let Some(&sample) = next {
            self.pin_sample(sample, cx);
        }
    }

    /// Whether there is a restart to pin.
    pub(super) fn can_step_restarts(&self) -> bool {
        self.compared().is_none() && !self.history.restarts().is_empty()
    }

    /// Pins the next restart after the pinned sample, or the one before it unless
    /// `forward`, wrapping around. Without a pin, it starts at the first or the last.
    pub(super) fn step_restart(&mut self, forward: bool, cx: &mut Context<Self>) {
        let restarts = self.history.restarts();
        let pinned = self.timeline.pin.map(|pin| pin.iteration);
        let next = if forward {
            let after = pinned.map_or(0, |pin| restarts.partition_point(|&at| at <= pin));
            restarts.get(after).or_else(|| restarts.first())
        } else {
            let before = pinned.map_or(restarts.len(), |pin| {
                restarts.partition_point(|&at| at < pin)
            });
            restarts[..before].last().or_else(|| restarts.last())
        };
        let Some(&iteration) = next else {
            return;
        };
        let index = self
            .history
            .partition_point(|sample| sample.iteration < iteration);
        self.pin_sample(self.history[index], cx);
    }

    fn pin_sample(&mut self, sample: Sample, cx: &mut Context<Self>) {
        self.reveal_iteration(sample.iteration);
        self.timeline.pin = Some(sample);
        self.inspect_sample(Some(sample), cx);
        cx.notify();
    }

    /// Pans a zoomed-in plot to show `iteration`.
    fn reveal_iteration(&mut self, iteration: u32) {
        let span = self.visible_span();
        let iteration = f64::from(iteration);
        if !(span.start..=span.end).contains(&iteration) {
            let shift = (iteration - span.at(0.5)) / span.width();
            self.set_span(Some(span.pan(shift, self.chart_last_iteration())));
        }
    }

    /// The two Progress plots share one cursor. Comparisons keep their own
    /// readout because an iteration can represent two different boards.
    fn track_chart(&mut self, fraction: f32, pin: bool, cx: &mut Context<Self>) {
        let span = self.visible_span();
        let before = self.hovered_iteration(span);
        self.chart_hover = Some(fraction);
        if self.compared().is_none() && self.history.len() > 1 {
            let sample = chart::sample_at(&self.history, span, fraction);
            if pin {
                self.timeline.pin = sample;
            }
            self.inspect_sample(sample, cx);
        }
        if pin || before != self.hovered_iteration(span) {
            cx.notify();
        }
    }

    fn move_over_chart(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some((fraction, width)) = self.plot_fraction(event.position) else {
            return;
        };
        let scrub = if let Some(mut drag) = self
            .chart_drag
            .filter(|_| event.pressed_button == Some(MouseButton::Left))
        {
            drag.moved |= (drag.x - event.position.x).abs() >= px(3.0);
            self.chart_drag = Some(drag);
            if drag.pan && drag.moved {
                let moved = f64::from((drag.x - event.position.x) / width);
                self.set_span(Some(drag.span.pan(moved, self.chart_last_iteration())));
                cx.notify();
            }
            !drag.pan
        } else {
            false
        };
        self.track_chart(fraction, scrub, cx);
    }

    fn leave_chart(&mut self, cx: &mut Context<Self>) {
        if self.chart_hover.take().is_some() {
            self.inspect_sample(None, cx);
            cx.notify();
        }
    }

    fn press_chart(&mut self, plot: &'static str, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if event.click_count >= 2 {
            self.chart_span = None;
            self.return_to_latest();
        } else if let Some((fraction, _)) = self.plot_fraction(event.position) {
            let pan =
                self.compared().is_some() || (self.chart_span.is_some() && !event.modifiers.shift);
            self.chart_drag = Some(ChartDrag {
                plot,
                x: event.position.x,
                span: self.visible_span(),
                pan,
                moved: false,
            });
            self.track_chart(fraction, !pan, cx);
        }
        cx.notify();
    }

    fn release_chart(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if let Some(drag) = self.chart_drag.take()
            && (!drag.pan || !drag.moved)
            && let Some((fraction, _)) = self.plot_fraction(event.position)
        {
            self.track_chart(fraction, true, cx);
        }
    }

    /// Vertical scrolling zooms around the pointer; horizontal scrolling pans.
    fn scroll_chart(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let Some((fraction, width)) = self.plot_fraction(event.position) else {
            return;
        };
        let delta = event.delta.pixel_delta(px(SCROLL_LINE));
        let (dx, dy): (f32, f32) = (delta.x.into(), delta.y.into());
        let span = self.visible_span();
        let last = self.chart_last_iteration();
        if dy.abs() >= dx.abs() {
            let factor = f64::from((-dy * ZOOM_PER_PIXEL).exp());
            self.set_span(span.zoom(fraction, factor, last));
        } else {
            self.set_span(Some(span.pan(f64::from(-delta.x / width), last)));
        }
        self.track_chart(fraction, false, cx);
        cx.notify();
    }

    pub(super) fn render_charts(
        &self,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let compared = self.compared();
        let mut panel = div()
            .debug_selector(|| "charts-panel".to_owned())
            .flex_1()
            .flex_basis(px(360.0))
            .flex_shrink_0()
            .min_h(px(360.0))
            .flex()
            .flex_col()
            .gap(px(3.0))
            .p_4()
            .rounded_lg()
            .bg(rgb(theme.panel))
            .child(self.chart_header(width, theme, cx));
        if compared.is_none() && self.history.is_empty() {
            self.plot_bounds.set(None);
            return panel.child(controls::empty_state(theme));
        }

        let span = self.visible_span();
        let last = self.chart_last_iteration();
        let axis = Axis::new(span, width - BOTH_EDGES, theme);
        let conflicts;
        let description;
        // The sample the headings read out; a comparison has its own summary.
        let mut read = None;
        let mut diversity = None;
        let mut restarts = Vec::new();
        let unit;
        let cursor;
        if let Some(pair) = compared {
            unit = history::iteration_name(pair);
            cursor = self.hovered_iteration(span);
            description = comparison::description(pair, unit, cursor);
            panel = panel.child(self.comparison_summary(pair, cursor, theme));
            conflicts = chart::compare_plot(
                pair.map(|entry| entry.samples.as_slice()),
                self.chart_view.shown_runs,
                span,
                cursor,
                self.chart_view.log_scale,
                theme,
            );
        } else {
            unit = match self.config.solver {
                Solver::Ga => "Epoch",
                Solver::MinConflicts => "Pass",
            };
            let hovered = self.timeline.target.or_else(|| {
                self.chart_hover
                    .and_then(|fraction| chart::sample_at(&self.history, span, fraction))
            });
            cursor = hovered.map(|sample| sample.iteration);
            let latest = *self.history.last().expect("nonempty progress");
            let sample = hovered.unwrap_or(latest);
            description = format!(
                "Conflicts by {unit}: best {}, average {:.1} at {unit} {}{}",
                sample.best_conflicts,
                sample.average_conflicts,
                sample.iteration,
                if sample.restarted { ", a restart" } else { "" }
            );
            read = Some(sample);
            let buckets = self.history.buckets(span);
            if self.chart_view.shown.restarts {
                restarts = axis.restarts(self.history.restarts());
            }
            let mark = |mut plot: Plot| {
                plot.pinned = self.timeline.pin.map(|sample| sample.iteration);
                plot.markers
                    .extend(restarts.iter().map(|restart| restart.first));
                plot
            };
            conflicts = mark(chart::conflicts_plot(
                &buckets,
                span,
                hovered,
                self.chart_view.shown,
                self.chart_view.log_scale,
                theme,
            ));
            if self.config.solver == Solver::Ga && !self.chart_view.diversity_collapsed {
                diversity = Some(mark(chart::diversity_plot(&buckets, span, hovered, theme)));
            }
        }

        let comparing = compared.is_some();
        let show_diversity = !comparing && self.config.solver == Solver::Ga;
        panel
            .child(self.conflicts_heading(read, width, theme, cx))
            .child(self.plot_row(&axis, conflicts, description, &restarts, cx))
            .when(show_diversity, |panel| {
                let share = read.and_then(|sample| sample.diversity);
                panel.child(self.diversity_heading(share, theme, cx))
            })
            .when_some(diversity, |panel, plot| {
                panel.child(self.plot_row(&axis, plot, DIVERSITY.to_owned(), &restarts, cx))
            })
            .child(axis.timeline(unit, last, cursor, !comparing && self.timeline.pinned()))
            .child(self.chart_footer(width, comparing, theme, cx))
            .when_some(compared, |panel, pair| {
                panel.child(self.comparison_details(pair, theme, cx))
            })
    }

    fn plot_row(
        &self,
        axis: &Axis,
        plot: Plot,
        description: String,
        restarts: &[Restart],
        cx: &Context<Self>,
    ) -> Div {
        let diversity = description == DIVERSITY;
        let bounds = (!diversity).then(|| Rc::clone(&self.plot_bounds));
        let labels = axis.labels(plot.scale, diversity);
        let name = if diversity {
            "chart-diversity"
        } else {
            "chart-conflicts"
        };
        let plot = canvas(
            move |area, _, _| {
                if let Some(bounds) = bounds {
                    bounds.set(Some(area));
                }
            },
            move |area, (), window, _| chart::paint(area, &plot, window),
        )
        .size_full();
        let body = Self::chart_area(cx, name)
            .role(Role::Image)
            .aria_label(description)
            .debug_selector(move || name.to_owned())
            .relative()
            .flex_1()
            .min_w(px(0.0))
            .child(plot)
            .children(axis.restart_targets(name, restarts, self.config.solver));
        div()
            .flex()
            .flex_1()
            .flex_grow(if diversity { 1.0 } else { 3.0 })
            .min_h(px(if diversity { 42.0 } else { 65.0 }))
            .py(px(5.0))
            .pr(px(axis::RIGHT))
            .child(labels)
            .child(body)
    }

    /// Keep headings, toggles and the timeline outside the scrub target.
    fn chart_area(cx: &Context<Self>, name: &'static str) -> Stateful<Div> {
        div()
            .id(name)
            .cursor_crosshair()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.move_over_chart(event, cx);
            }))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !hovered {
                    this.leave_chart(cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.press_chart(name, event, cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| this.release_chart(event, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    // The other plot also gets mouse-up-out on a normal click.
                    if this.chart_drag.is_some_and(|drag| drag.plot == name) {
                        this.chart_drag = None;
                        this.leave_chart(cx);
                    }
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                this.scroll_chart(event, cx);
            }))
    }
}
