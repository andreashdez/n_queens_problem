//! The chart panel: the run on the board, or runs A and B compared. Scrolling zooms
//! around the pointer, dragging pans, double-clicking shows the whole run again, and
//! clicking a legend entry hides or shows its series.

use std::rc::Rc;

use gpui::{
    Context, ElementId, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    ScrollWheelEvent, SharedString, Stateful, canvas, div, prelude::*, px, relative, rgb,
};
use n_queens_problem::{Solver, run::Sample};

use super::{ChartDrag, ChartTab, NQueensApp, SCROLL_LINE, ZOOM_PER_PIXEL, outcome};
use crate::gui::{
    chart::{self, Plot, Span},
    history::{self, Entry},
    theme::Theme,
    widgets::{accent_button, group_digits, label, step_button, tip},
};

const AXIS_LABEL_WIDTH: f32 = 36.0;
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
    notes: Vec<(String, bool)>,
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

    /// Redraws only when the span or the hovered iteration changes, not on every
    /// pixel the pointer moves.
    fn move_over_chart(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some((fraction, width)) = self.plot_fraction(event.position) else {
            return;
        };
        let span_before = self.visible_span();
        let hovered_before = self.hovered_iteration(span_before);
        if let Some(drag) = self
            .chart_drag
            .filter(|_| event.pressed_button == Some(MouseButton::Left))
        {
            let moved = f64::from((drag.x - event.position.x) / width);
            let last = self.chart_last_iteration();
            self.set_span(Some(drag.span.pan(moved, last)));
        }
        self.chart_hover = Some(fraction);
        let span = self.visible_span();
        if span != span_before || self.hovered_iteration(span) != hovered_before {
            cx.notify();
        }
    }

    fn leave_chart(&mut self, cx: &mut Context<Self>) {
        if self.chart_hover.take().is_some() {
            cx.notify();
        }
    }

    fn press_chart(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if event.click_count >= 2 {
            self.chart_span = None;
            self.chart_drag = None;
        } else {
            self.chart_drag = Some(ChartDrag {
                x: event.position.x,
                span: self.visible_span(),
            });
        }
        cx.notify();
    }

    const fn release_chart(&mut self) {
        self.chart_drag = None;
    }

    /// Vertical scrolling zooms around the pointer; horizontal scrolling pans.
    fn scroll_chart(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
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
        cx.notify();
    }

    fn show_chart_tab(&mut self, tab: ChartTab, cx: &mut Context<Self>) {
        if self.chart_tab != tab {
            self.chart_tab = tab;
            self.chart_span = None;
            cx.notify();
        }
    }

    /// The readout above a run's charts: the hovered sample, or else the latest one.
    /// Before a run, it says how to move around the charts instead.
    pub(super) fn chart_readout(&self, hovered: Option<Sample>) -> String {
        let Some(sample) = hovered.or_else(|| self.history.last().copied()) else {
            return "Run a search to chart its progress. Scroll zooms, drag pans, and double-click shows the whole run.".to_owned();
        };
        let (iteration_label, average_label) = series_labels(self.config.solver);
        let mut parts = vec![
            format!("{iteration_label} {}", group_digits(sample.iteration)),
            format!("Best {}", group_digits(sample.best_conflicts)),
            // Min-conflicts' current board is one board, so its count is whole.
            match sample.diversity {
                Some(_) => format!("{average_label} {:.1}", sample.average_conflicts),
                None => format!("{average_label} {:.0}", sample.average_conflicts),
            },
        ];
        if let Some(diversity) = sample.diversity {
            parts.push(format!("Diversity {:.0} %", diversity * 100.0));
        }
        if sample.restarted {
            parts.push("Restart".to_owned());
        }
        parts.join(" · ")
    }

    fn run_charts(&self, span: Span, theme: &'static Theme) -> Charts {
        let hovered = self
            .chart_hover
            .and_then(|fraction| chart::sample_at(&self.history, span, fraction));
        let (iteration_name, average_label) = series_labels(self.config.solver);
        let shown = self.shown_series;
        let buckets = self.history.buckets(span);
        Charts {
            readout: self.chart_readout(hovered),
            conflicts: chart::conflicts_plot(&buckets, span, hovered, shown, self.log_scale, theme),
            diversity: (self.config.solver == Solver::Ga)
                .then(|| chart::diversity_plot(&buckets, span, hovered, theme)),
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
            notes: Vec::new(),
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
                        "{slot} #{}: {outcome} at {} {}",
                        entry.id,
                        iteration_name.to_lowercase(),
                        group_digits(entry.progress.iteration)
                    )
                };
                format!("{} · {}", summary("A", a), summary("B", b))
            },
            |iteration| {
                let best = |entry: &Entry| {
                    chart::sample_near(&entry.samples, f64::from(iteration)).map_or_else(
                        || "—".to_owned(),
                        |sample| group_digits(sample.best_conflicts),
                    )
                };
                format!(
                    "{iteration_name} {} · A best {} · B best {}",
                    group_digits(iteration),
                    best(a),
                    best(b)
                )
            },
        );
        let legend_name = |slot: &str, entry: &Entry| {
            format!(
                "{slot} #{} · {}×{}",
                entry.id, entry.config.size, entry.config.size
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
            notes: history::comparison_notes(pair),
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

        let conflicts = Rc::new(charts.conflicts);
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
        let legend = charts.legend.into_iter().map(|entry| {
            let toggle = entry.toggle;
            legend_entry(theme, entry.id, entry.color, entry.name, entry.shown)
                .tooltip(tip(theme, "Hide or show this series"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    toggle(this);
                    cx.notify();
                }))
        });

        // The panel takes the height the side panel leaves, and the plots grow into it.
        div()
            .flex_1()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .rounded_lg()
            .bg(rgb(theme.panel))
            .child(self.render_chart_header(compared.is_some(), theme, cx))
            .child(div().flex().flex_wrap().gap_3().children(legend))
            .child(
                div()
                    .text_xs()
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
                                    .pt_1()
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
            .children(charts.notes.into_iter().map(|(note, warning)| {
                let color = if warning {
                    theme.warning
                } else {
                    theme.muted_text
                };
                div().text_xs().text_color(rgb(color)).child(note)
            }))
    }

    /// The Progress and Compare A/B tabs, and the log-scale switch.
    fn render_chart_header(
        &self,
        comparing: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let can_compare = self.runs.pair().is_some();
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(
                        accent_button(theme, "chart-run", "Progress", !comparing)
                            .px_2()
                            .py_0()
                            .tooltip(tip(theme, "Chart the run on the board"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_chart_tab(ChartTab::Run, cx);
                            })),
                    )
                    .child(
                        step_button(theme, "chart-compare", "Compare A/B", can_compare)
                            .tooltip(tip(
                                theme,
                                if can_compare {
                                    "Chart runs A and B together"
                                } else {
                                    "Pick runs A and B in the History tab to compare them"
                                },
                            ))
                            .when(comparing, |tab| {
                                tab.bg(rgb(theme.accent)).text_color(rgb(theme.on_accent))
                            })
                            .when(can_compare, |tab| {
                                tab.on_click(cx.listener(|this, _, _, cx| {
                                    this.show_chart_tab(ChartTab::Compare, cx);
                                }))
                            }),
                    ),
            )
            .child(
                accent_button(theme, "log-scale", "Log scale", self.log_scale)
                    .px_2()
                    .py_0()
                    .tooltip(tip(
                        theme,
                        "A logarithmic conflicts axis keeps small counts readable",
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.log_scale = !this.log_scale;
                        this.persist(cx);
                        cx.notify();
                    })),
            )
    }

    /// The area holding the plots, which takes the pointer for hover, zoom, and pan.
    fn chart_area(cx: &Context<Self>) -> Stateful<gpui::Div> {
        div()
            .id("charts")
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
                cx.listener(|this, _, _, _| this.release_chart()),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.release_chart()),
            )
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _, cx| {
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
fn plot_row(theme: &Theme, labels: Vec<(f32, SharedString)>, plot: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .gap_1()
        .child(
            div()
                .relative()
                .flex_shrink_0()
                .w(px(AXIS_LABEL_WIDTH))
                .text_xs()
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
