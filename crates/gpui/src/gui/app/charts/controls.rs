//! Chart chrome stays outside the scrub targets. Only the plots grow vertically.

use gpui::{Context, Div, FontWeight, SharedString, Stateful, div, prelude::*, px, rgb};
use n_queens_problem::{Solver, run::Sample};

use super::{NQueensApp, Span, Theme};
use crate::gui::{
    app::{
        Panel,
        toolbar::{button_base, icons, tool_button},
    },
    widgets::{group_digits, tip},
};

pub(super) fn empty_state(theme: &'static Theme) -> Div {
    div()
        .debug_selector(|| "charts-empty".to_owned())
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .text_xs()
        .text_color(rgb(theme.muted_text))
        .child(
            div()
                .size(px(34.0))
                .rounded_full()
                .bg(rgb(theme.accent).alpha(0.12))
                .flex()
                .items_center()
                .justify_center()
                .child(icons::CHART.paint(theme.changed_text)),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme.text))
                .child("No progress yet"),
        )
        .child("Start a run to see how conflicts change over time.")
        .child(div().mt_1().child("Space to run   ·   → to step"))
}

pub(super) fn readout(sample: Sample, unit: &'static str, theme: &'static Theme) -> Div {
    let cell = |name: &'static str, value: String, color| {
        let value: SharedString = value.into();
        let size = match value.chars().count() {
            0..=7 => 16.0,
            8..=10 => 13.0,
            _ => 11.0,
        };
        div()
            .id(name)
            .debug_selector(move || format!("readout-{name}"))
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.0))
            .justify_center()
            .text_center()
            .text_size(px(11.0))
            .line_height(px(16.0))
            .text_color(rgb(theme.muted_text))
            .tooltip(tip(theme, format!("{name} · {value}")))
            .child(name)
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(size))
                    .line_height(px(20.0))
                    .text_color(rgb(color))
                    .child(value),
            )
    };
    let divider = || div().w(px(1.0)).h(px(28.0)).bg(rgb(theme.button));
    let strip = div()
        .debug_selector(|| "chart-readout".to_owned())
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(px(48.0))
        .rounded_md()
        .bg(rgb(theme.background))
        .child(cell(unit, group_digits(sample.iteration), theme.text))
        .child(divider())
        .child(cell(
            "Best",
            group_digits(sample.best_conflicts),
            theme.series_best,
        ))
        .child(divider());
    if let Some(share) = sample.diversity {
        strip
            .child(cell(
                "Average",
                group_digits(format!("{:.1}", sample.average_conflicts)),
                theme.series_average,
            ))
            .child(divider())
            .child(cell(
                "Diversity",
                format!("{:.0}%", share * 100.0),
                theme.series_diversity,
            ))
    } else {
        strip.child(cell(
            "Current",
            group_digits(format!("{:.0}", sample.average_conflicts)),
            theme.series_average,
        ))
    }
}

fn heading() -> Div {
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .h(px(22.0))
        .gap_1()
        .text_xs()
        .whitespace_nowrap()
}

fn legend(
    theme: &'static Theme,
    id: &'static str,
    name: &'static str,
    color: u32,
    shown: bool,
    hint: &'static str,
) -> Stateful<Div> {
    let swatch = if shown { color } else { theme.disabled_text };
    button_base(id)
        .h_full()
        .px_1()
        .text_xs()
        .text_color(rgb(if shown { theme.text } else { theme.muted_text }))
        .when(shown, |button| button.bg(rgb(color).alpha(0.09)))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(theme.button_hover)))
        .active(move |style| style.bg(rgb(theme.button_active)))
        .tooltip(tip(theme, hint))
        .child(div().w(px(14.0)).h(px(2.0)).rounded_full().bg(rgb(swatch)))
        .child(div().when(!shown, gpui::Styled::line_through).child(name))
}

impl NQueensApp {
    pub(super) fn chart_header(
        &self,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let log = tool_button(
            theme,
            "log-scale",
            icons::LOG,
            true,
            self.chart_view.log_scale,
        )
        .child(if width >= 420.0 { "Log scale" } else { "Log" })
        .tooltip(tip(
            theme,
            if self.chart_view.log_scale {
                "Logarithmic conflicts · Click for a linear axis"
            } else {
                "Linear conflicts · Click for a logarithmic axis"
            },
        ))
        .on_click(cx.listener(|this, _, _, cx| {
            this.chart_view.log_scale = !this.chart_view.log_scale;
            this.persist(cx);
            cx.notify();
        }));
        Self::panel_header(
            Panel::Charts,
            self.render_chart_tabs(theme, cx),
            log,
            theme,
            cx,
        )
    }

    pub(super) fn conflicts_heading(
        &self,
        comparing: bool,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let row = heading().child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(
            if comparing {
                "Best conflicts"
            } else {
                "Conflicts"
            },
        ));
        if comparing {
            return row.children(
                [
                    (
                        "legend-a",
                        "A",
                        theme.series_best,
                        "Best conflicts in run A",
                    ),
                    (
                        "legend-b",
                        "B",
                        theme.series_average,
                        "Best conflicts in run B",
                    ),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, (id, name, color, hint))| {
                    legend(theme, id, name, color, self.chart_view.shown_runs[i], hint).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.chart_view.shown_runs[i] = !this.chart_view.shown_runs[i];
                            cx.notify();
                        }),
                    )
                }),
            );
        }
        let (second, hint) = match self.config.solver {
            Solver::Ga => ("Average", "Mean attacking pairs across the population"),
            Solver::MinConflicts => ("Current", "Attacking pairs on the board being repaired"),
        };
        let restarts = tool_button(
            theme,
            "chart-restarts",
            icons::RESTARTS,
            true,
            self.chart_view.shown.restarts,
        )
        .h_full()
        .px_1()
        .text_xs()
        .when(width >= 420.0, |button| button.child("Restarts"))
        .tooltip(tip(
            theme,
            "Toggle restart markers · Saved samples can combine several restarts",
        ))
        .on_click(cx.listener(|this, _, _, cx| {
            this.chart_view.shown.restarts = !this.chart_view.shown.restarts;
            cx.notify();
        }));
        row.child(
            legend(
                theme,
                "legend-best",
                "Best",
                theme.series_best,
                self.chart_view.shown.best,
                "Fewest attacking pairs found so far",
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.chart_view.shown.best = !this.chart_view.shown.best;
                cx.notify();
            })),
        )
        .child(
            legend(
                theme,
                "legend-average",
                second,
                theme.series_average,
                self.chart_view.shown.average,
                hint,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.chart_view.shown.average = !this.chart_view.shown.average;
                cx.notify();
            })),
        )
        .child(restarts)
    }

    pub(super) fn diversity_heading(
        &self,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let collapsed = self.chart_view.diversity_collapsed;
        let icon = if collapsed { icons::NEXT } else { icons::DOWN };
        heading()
            .id("diversity-toggle")
            .debug_selector(|| "diversity-toggle".to_owned())
            .rounded_md()
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(theme.button_hover)))
            .active(move |style| style.bg(rgb(theme.button_active)))
            .tooltip(tip(
                theme,
                "Share of distinct boards in the population · Click to expand or collapse",
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.chart_view.diversity_collapsed = !this.chart_view.diversity_collapsed;
                cx.notify();
            }))
            .child(icon.paint(theme.muted_text))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Diversity"))
            .child(
                div()
                    .ml_auto()
                    .w(px(14.0))
                    .h(px(2.0))
                    .rounded_full()
                    .bg(rgb(theme.series_diversity)),
            )
            .child(
                div()
                    .text_color(rgb(theme.muted_text))
                    .pr_1()
                    .child("Distinct boards"),
            )
    }

    pub(super) fn chart_footer(
        &self,
        width: f32,
        comparing: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let zoomed = self.chart_span.is_some();
        let hint = match (comparing, zoomed) {
            (true, true) => "Drag to pan · Hover to compare",
            (true, false) => "Hover to compare · Scroll to zoom",
            (false, true) => "Drag to pan · Shift-drag to scrub",
            (false, false) => "Hover to preview · Drag to pin",
        };
        let mut row = div()
            .debug_selector(|| "chart-footer".to_owned())
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(px(30.0))
            .gap_1()
            .text_xs()
            .whitespace_nowrap()
            .text_color(rgb(theme.muted_text));
        if let Some(pin) = self.timeline.pin.filter(|_| !comparing) {
            let index = self
                .history
                .partition_point(|sample| sample.iteration < pin.iteration);
            let step = |delta, id, icon, hint: &'static str| {
                let next = index
                    .checked_add_signed(delta)
                    .and_then(|i| self.history.get(i))
                    .copied();
                tool_button(theme, id, icon, next.is_some(), false)
                    .px_1()
                    .tooltip(tip(theme, hint))
                    .when_some(next, |button, sample| {
                        button.on_click(
                            cx.listener(move |this, _, _, cx| this.pin_sample(sample, cx)),
                        )
                    })
            };
            let text: SharedString = format!("Pinned · {}", group_digits(pin.iteration)).into();
            row = row
                .child(
                    div()
                        .id("chart-pin")
                        .flex_shrink_1()
                        .min_w(px(0.0))
                        .truncate()
                        .px_1()
                        .py(px(2.0))
                        .rounded_md()
                        .bg(rgb(theme.accent).alpha(0.14))
                        .text_color(rgb(theme.changed_text))
                        .tooltip(tip(theme, text.clone()))
                        .child(text),
                )
                .child(step(
                    -1,
                    "timeline-prev",
                    icons::PREVIOUS,
                    "Previous recorded sample",
                ))
                .child(step(
                    1,
                    "timeline-next",
                    icons::NEXT,
                    "Next recorded sample",
                ))
                .child(
                    button_base("timeline-latest")
                        .px_1()
                        .text_xs()
                        .cursor_pointer()
                        .text_color(rgb(theme.changed_text))
                        .hover(move |style| style.bg(rgb(theme.button_hover)))
                        .active(move |style| style.bg(rgb(theme.button_active)))
                        .tooltip(tip(theme, "Return to the latest board (Esc)"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.return_to_latest();
                            cx.notify();
                        }))
                        .child("Latest"),
                );
        } else {
            row = row.child(
                div()
                    .id("chart-hint")
                    .min_w(px(0.0))
                    .truncate()
                    .tooltip(tip(theme, hint))
                    .when(width < 400.0, |text| text.text_size(px(11.0)))
                    .child(hint),
            );
        }
        row.child(self.chart_zoom(theme, cx).ml_auto())
    }

    fn chart_zoom(&self, theme: &'static Theme, cx: &Context<Self>) -> Div {
        let span = self.visible_span();
        let last = self.chart_last_iteration();
        let zoom = Span::full(last).width() / span.width();
        let zoomed = self.chart_span.is_some();
        let anchor = self
            .timeline
            .pin
            .map_or(0.5, |pin| span.fraction(pin.iteration).clamp(0.0, 1.0));
        let step = |id, icon, factor, hint: &'static str| {
            let next = span.zoom(anchor, factor, last);
            let enabled = next != self.chart_span;
            tool_button(theme, id, icon, enabled, false)
                .px_1()
                .tooltip(tip(theme, hint))
                .when(enabled, |button| {
                    button.on_click(cx.listener(move |this, _, _, cx| {
                        this.set_span(next);
                        cx.notify();
                    }))
                })
        };
        let level = if zoom >= 1000.0 {
            format!("{zoom:.1e}×")
        } else if zoom.fract() == 0.0 {
            format!("{zoom:.0}×")
        } else {
            format!("{zoom:.1}×")
        };
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .rounded_md()
            .bg(rgb(theme.background))
            .child(step("chart-zoom-out", icons::MINUS, 2.0, "Zoom out"))
            .child(
                button_base("chart-zoom-reset")
                    .text_xs()
                    .min_w(px(44.0))
                    .text_color(rgb(if zoomed {
                        theme.changed_text
                    } else {
                        theme.muted_text
                    }))
                    .tooltip(tip(theme, "Show the entire timeline"))
                    .when(zoomed, |button| {
                        button
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(theme.button_hover)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.chart_span = None;
                                cx.notify();
                            }))
                    })
                    .child(level),
            )
            .child(step("chart-zoom-in", icons::PLUS, 0.5, "Zoom in"))
    }
}
