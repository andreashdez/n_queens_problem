//! The chart panel: the run on the board, or runs A and B compared. Scrolling zooms
//! around the pointer, dragging scrubs or pans, double-clicking resets the view, and
//! clicking a legend entry hides or shows its series.

use std::rc::Rc;

use gpui::{
    Context, ElementId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    Rems, ScrollEvent, SharedString, Stateful, canvas, div, prelude::*, px, relative, rems, rgb,
};
use n_queens_problem::{Solver, run::Sample};

use super::{ChartDrag, ChartTab, NQueensApp, Panel, SCROLL_LINE, ZOOM_PER_PIXEL, outcome};
use crate::gui::{
    chart::{self, Plot, Span},
    history::{self, Entry},
    theme::Theme,
    widgets::{accent_button, board_size, compact_button, group_digits, join_parts, label, tip},
};

const AXIS_LABEL_WIDTH: f32 = 36.0;
/// The line height of the axis labels and the readout.
const AXIS_LINE_HEIGHT: Rems = rems(1.25);
/// The conflicts plot's smallest height, and its share of the height the panel can spare.
const CONFLICTS_MIN_HEIGHT: f32 = 120.0;
const CONFLICTS_SHARE: f32 = 3.0;
/// The diversity plot's smallest height, and its share of the height the panel can spare.
const DIVERSITY_MIN_HEIGHT: f32 = 44.0;
const DIVERSITY_SHARE: f32 = 1.0;

/// What the chart panel draws this frame.
struct Charts {
    readout: String,
    conflicts: Plot,
    diversity: Option<Plot>,
    legend: Vec<LegendEntry>,
    iteration_name: &'static str,
    last_iteration: u32,
}

struct LegendEntry {
    id: &'static str,
    color: u32,
    name: String,
    shown: bool,
    toggle: fn(&mut NQueensApp),
}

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

    /// The iteration under the pointer, which is all that hovering changes on screen.
    fn hovered_iteration(&self, span: Span) -> Option<u32> {
        let fraction = self.chart_hover?;
        if self.compared().is_some() {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "The span lies within the runs' iterations, which fit u32."
            )]
            Some(span.at(fraction).round().max(0.0) as u32)
        } else {
            chart::sample_at(&self.history, span, fraction).map(|sample| sample.iteration)
        }
    }

    /// Keep a stepped pin visible even when the plot is zoomed in.
    fn pin_sample(&mut self, sample: Sample, cx: &mut Context<Self>) {
        let span = self.visible_span();
        let iteration = f64::from(sample.iteration);
        if !(span.start..=span.end).contains(&iteration) {
            let shift = (iteration - span.at(0.5)) / span.width();
            self.set_span(Some(span.pan(shift, self.chart_last_iteration())));
        }
        self.timeline.pin = Some(sample);
        self.inspect_sample(Some(sample), cx);
        cx.notify();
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

    fn press_chart(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if event.click_count >= 2 {
            self.chart_span = None;
            self.return_to_latest();
        } else if let Some((fraction, _)) = self.plot_fraction(event.position) {
            let pan =
                self.compared().is_some() || (self.chart_span.is_some() && !event.modifiers.shift);
            self.chart_drag = Some(ChartDrag {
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

    /// The readout above a run's charts: the hovered sample, or else the latest one.
    /// Before a run, it says how to move around the charts instead.
    pub(super) fn chart_readout(&self, hovered: Option<Sample>) -> String {
        let Some(sample) = hovered.or_else(|| self.history.last().copied()) else {
            return "Run to chart it · hover to preview · drag to scrub".to_owned();
        };
        let (iteration_label, average_label) = series_labels(self.config.solver);
        let mut parts = vec![
            format!("{iteration_label} {}", group_digits(sample.iteration)),
            format!("Best {}", group_digits(sample.best_conflicts)),
            // Min-conflicts' current board is one board, so its count is whole.
            match sample.diversity {
                Some(_) => format!(
                    "{average_label} {}",
                    group_digits(format!("{:.1}", sample.average_conflicts))
                ),
                None => format!(
                    "{average_label} {}",
                    group_digits(format!("{:.0}", sample.average_conflicts))
                ),
            },
        ];
        if let Some(diversity) = sample.diversity {
            parts.push(format!("Diversity {:.0} %", diversity * 100.0));
        }
        if sample.restarted {
            parts.push("Restart".to_owned());
        }
        join_parts(parts)
    }

    fn run_charts(&self, span: Span, theme: &'static Theme) -> Charts {
        let hovered = self.timeline.target.or_else(|| {
            self.chart_hover
                .and_then(|fraction| chart::sample_at(&self.history, span, fraction))
        });
        let (iteration_name, average_label) = series_labels(self.config.solver);
        let shown = self.shown_series;
        let buckets = self.history.buckets(span);
        let mark = |mut plot: Plot| {
            plot.pinned = self.timeline.pin.map(|sample| sample.iteration);
            plot
        };
        Charts {
            readout: self.chart_readout(hovered),
            conflicts: mark(chart::conflicts_plot(
                &buckets,
                span,
                hovered,
                shown,
                self.log_scale,
                theme,
            )),
            diversity: (self.config.solver == Solver::Ga)
                .then(|| mark(chart::diversity_plot(&buckets, span, hovered, theme))),
            legend: vec![
                LegendEntry {
                    id: "legend-best",
                    color: theme.series_best,
                    name: "Best".to_owned(),
                    shown: shown.best,
                    toggle: |app| app.shown_series.best = !app.shown_series.best,
                },
                LegendEntry {
                    id: "legend-average",
                    color: theme.series_average,
                    name: average_label.to_owned(),
                    shown: shown.average,
                    toggle: |app| app.shown_series.average = !app.shown_series.average,
                },
            ],
            iteration_name,
            last_iteration: self.history.last().map_or(0, |sample| sample.iteration),
        }
    }

    fn compare_charts(&self, pair: [&Entry; 2], span: Span, theme: &'static Theme) -> Charts {
        let [a, b] = pair;
        let iteration_name = history::iteration_name(pair);
        let last = |entry: &Entry| entry.samples.last().map_or(0, |sample| sample.iteration);
        let hovered = self.hovered_iteration(span);
        let readout = hovered.map_or_else(
            || {
                let summary = |slot: &str, entry: &Entry| {
                    let outcome = entry
                        .progress
                        .stop_reason
                        .map_or("Unfinished", |reason| outcome(reason, theme).0);
                    format!(
                        "{slot} {outcome} at {} {}",
                        match entry.config.solver {
                            Solver::Ga => "epoch",
                            Solver::MinConflicts => "pass",
                        },
                        group_digits(entry.progress.iteration)
                    )
                };
                join_parts([summary("A", a), summary("B", b)])
            },
            |iteration| {
                let best = |entry: &Entry| {
                    chart::sample_near(&entry.samples, f64::from(iteration)).map_or_else(
                        || "—".to_owned(),
                        |sample| group_digits(sample.best_conflicts),
                    )
                };
                join_parts([
                    format!("{iteration_name} {}", group_digits(iteration)),
                    format!("A best {}", best(a)),
                    format!("B best {}", best(b)),
                ])
            },
        );
        let legend_name = |slot: &str, entry: &Entry| {
            format!(
                "{slot} #{} · {}",
                group_digits(entry.id),
                board_size(entry.config.size)
            )
        };
        Charts {
            readout,
            conflicts: chart::compare_plot(
                [&a.samples, &b.samples],
                self.shown_runs,
                span,
                hovered,
                self.log_scale,
                theme,
            ),
            diversity: None,
            legend: vec![
                LegendEntry {
                    id: "legend-a",
                    color: theme.series_best,
                    name: legend_name("A", a),
                    shown: self.shown_runs[0],
                    toggle: |app| app.shown_runs[0] = !app.shown_runs[0],
                },
                LegendEntry {
                    id: "legend-b",
                    color: theme.series_average,
                    name: legend_name("B", b),
                    shown: self.shown_runs[1],
                    toggle: |app| app.shown_runs[1] = !app.shown_runs[1],
                },
            ],
            iteration_name,
            last_iteration: last(a).max(last(b)),
        }
    }

    pub(super) fn render_charts(
        &self,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let span = self.visible_span();
        let compared = self.compared();
        let charts = compared.map_or_else(
            || self.run_charts(span, theme),
            |pair| self.compare_charts(pair, span, theme),
        );
        let x_end = if self.chart_span.is_some() {
            span.end.round()
        } else {
            f64::from(charts.last_iteration)
        };
        let y_labels = charts
            .conflicts
            .scale
            .gridlines()
            .into_iter()
            .filter_map(|(fraction, value)| {
                Some((fraction, group_digits(format!("{:.0}", value?)).into()))
            })
            .collect();

        let conflicts = charts.conflicts;
        let conflicts_plot = {
            let plot_bounds = Rc::clone(&self.plot_bounds);
            canvas(
                move |bounds, _, _| plot_bounds.set(Some(bounds)),
                move |bounds, (), window, _| chart::paint(bounds, &conflicts, window),
            )
            .flex_1()
        };
        let diversity_plot = charts.diversity.map(|plot| {
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| chart::paint(bounds, &plot, window),
            )
            .flex_1()
        });
        // Reserve room for the plots, allowing taller legends and comparison
        // notes to increase the intrinsic minimum before Controls start scrolling.
        div()
            .debug_selector(|| "charts-panel".to_owned())
            .flex_1()
            .flex_basis(px(360.0))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .rounded_lg()
            .bg(rgb(theme.panel))
            .child(self.render_chart_header(theme, cx))
            .child(self.render_legend(charts.legend, theme, cx))
            // The side column fits a run's readout on one line; a longer one, such as a
            // comparison's summary, wraps onto a second.
            .child(
                div()
                    .text_xs()
                    .line_height(AXIS_LINE_HEIGHT)
                    .text_color(rgb(theme.muted_text))
                    .child(charts.readout),
            )
            .child(
                Self::chart_area(cx)
                    .flex_1()
                    .child(grow(
                        plot_row(theme, y_labels, conflicts_plot),
                        CONFLICTS_SHARE,
                        CONFLICTS_MIN_HEIGHT,
                    ))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .pl(px(AXIS_LABEL_WIDTH + 4.0))
                            .text_xs()
                            .text_color(rgb(theme.muted_text))
                            .child(group_digits(format!("{:.0}", span.start.round())))
                            .child(format!(
                                "{} {}",
                                charts.iteration_name,
                                group_digits(format!("{x_end:.0}"))
                            )),
                    )
                    .when_some(diversity_plot, |panel, plot| {
                        panel
                            .child(
                                div()
                                    .py_1()
                                    .child(label(theme, "Diversity · distinct boards")),
                            )
                            .child(grow(
                                plot_row(
                                    theme,
                                    vec![(0.0, "0 %".into()), (1.0, "100 %".into())],
                                    plot,
                                ),
                                DIVERSITY_SHARE,
                                DIVERSITY_MIN_HEIGHT,
                            ))
                    }),
            )
            .children(compared.map(|pair| self.comparison_details(pair, theme)))
    }

    fn render_legend(
        &self,
        entries: Vec<LegendEntry>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let legend = entries.into_iter().map(|entry| {
            let toggle = entry.toggle;
            legend_entry(theme, entry.id, entry.color, entry.name, entry.shown)
                .tooltip(tip(theme, "Hide or show this series"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    toggle(this);
                    cx.notify();
                }))
        });

        div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_3()
            .children(legend)
            .when(self.compared().is_none() && self.history.len() > 1, |row| {
                row.child(self.timeline_control(theme, cx))
            })
    }

    fn timeline_control(&self, theme: &'static Theme, cx: &Context<Self>) -> gpui::Div {
        let control = div()
            .ml_auto()
            .h(px(24.0))
            .flex()
            .items_center()
            .text_xs()
            .text_color(rgb(theme.muted_text));
        if let Some(pin) = self.timeline.pin {
            let index = self
                .history
                .partition_point(|sample| sample.iteration < pin.iteration);
            let step = |delta: isize, id: &'static str, text: &'static str, hint: &'static str| {
                let next = index
                    .checked_add_signed(delta)
                    .and_then(|i| self.history.get(i))
                    .copied();
                compact_button(theme, id, text, next.is_some())
                    .debug_selector(move || id.to_owned())
                    .tooltip(tip(theme, hint))
                    .when_some(next, |button, sample| {
                        button.on_click(cx.listener(move |this, _, _, cx| {
                            this.pin_sample(sample, cx);
                        }))
                    })
            };
            control
                .gap_1()
                .text_color(rgb(theme.text))
                .child(step(-1, "timeline-prev", "←", "Previous recorded sample"))
                .child(step(1, "timeline-next", "→", "Next recorded sample"))
                .child(
                    compact_button(theme, "timeline-latest", "Latest  ×", true)
                        .debug_selector(|| "timeline-latest".to_owned())
                        .tooltip(tip(theme, "Return to the latest board (Esc)"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.return_to_latest();
                            cx.notify();
                        })),
                )
        } else if self.chart_span.is_some() {
            control.child("Shift-drag to scrub")
        } else {
            control.child("Hover to preview · drag to pin")
        }
    }

    /// The Progress and Compare A/B tabs, and the log-scale switch.
    fn render_chart_header(&self, theme: &'static Theme, cx: &Context<Self>) -> gpui::Div {
        let log_scale = accent_button(theme, "log-scale", "Log scale", self.log_scale)
            .tooltip(tip(
                theme,
                "A logarithmic conflicts axis keeps small counts readable",
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.log_scale = !this.log_scale;
                this.persist(cx);
                cx.notify();
            }));
        self.panel_header(
            Panel::Charts,
            self.render_chart_tabs(theme, cx),
            log_scale,
            theme,
            cx,
        )
    }

    /// The area holding the plots, which takes the pointer for hover, zoom, and pan.
    fn chart_area(cx: &Context<Self>) -> Stateful<gpui::Div> {
        div()
            .id("charts")
            .cursor_crosshair()
            .flex()
            .flex_col()
            .gap_1()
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
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.press_chart(event, cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| this.release_chart(event, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.chart_drag = None;
                    this.leave_chart(cx);
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                this.scroll_chart(event, cx);
            }))
    }
}

/// The iteration name and the second conflicts series' name for a solver.
const fn series_labels(solver: Solver) -> (&'static str, &'static str) {
    match solver {
        Solver::Ga => ("Epoch", "Average"),
        Solver::MinConflicts => ("Pass", "Current board"),
    }
}

/// A plot with labels to its left, each beside its height as a fraction up the plot.
/// The top label is centered on the plot's top edge, so the row keeps half a label's
/// height above the plot for it, rather than letting it reach into what is above.
fn plot_row(theme: &Theme, labels: Vec<(f32, SharedString)>, plot: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .gap_1()
        .pt(AXIS_LINE_HEIGHT / 2.0)
        .child(
            div()
                .relative()
                .flex_shrink_0()
                .w(px(AXIS_LABEL_WIDTH))
                .text_xs()
                .line_height(AXIS_LINE_HEIGHT)
                .text_color(rgb(theme.muted_text))
                // A zero-height row at each label's height centers the label on it.
                .children(labels.into_iter().map(|(fraction, text)| {
                    div()
                        .absolute()
                        .right_0()
                        .top(relative(1.0 - fraction))
                        .h_0()
                        .flex()
                        .items_center()
                        .child(text)
                })),
        )
        .child(plot)
}

/// `row` sized to `share` of the height its column can spare, and at least `min` pixels.
fn grow(mut row: gpui::Div, share: f32, min: f32) -> gpui::Div {
    row.style().flex_grow = Some(share);
    row.flex_basis(px(0.0)).min_h(px(min))
}

/// A short line in the series color beside the series name; clicking it hides or
/// shows the series, and a hidden series is dimmed and struck through.
fn legend_entry(
    theme: &Theme,
    id: impl Into<ElementId>,
    color: u32,
    name: String,
    shown: bool,
) -> Stateful<gpui::Div> {
    let swatch = if shown { color } else { theme.disabled_text };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_1()
        .text_xs()
        .cursor_pointer()
        .text_color(rgb(if shown {
            theme.muted_text
        } else {
            theme.disabled_text
        }))
        .when(!shown, gpui::Styled::line_through)
        .child(div().w(px(12.0)).h(px(2.0)).rounded_sm().bg(rgb(swatch)))
        .child(name)
}
