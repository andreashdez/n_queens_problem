//! The summary always describes the whole batch, even when the table is filtered.

use gpui::{
    Context, Div, ElementId, FontWeight, Role, SharedString, Stateful, div, prelude::*, px,
    relative, rgb,
};
use n_queens_problem::Solver;

use super::{Filter, NQueensApp, Summary, Theme, run_count};
use crate::gui::{
    app::{solver_label, toolbar::icons},
    batch::{self, Bin},
    hints::Hinted,
    widgets::{board_size, control, elapsed_parts, group_digits},
};

impl NQueensApp {
    pub(super) fn batch_summary(
        &self,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let batch = &self.batch;
        let (config, total) = batch.shown.expect("a batch is shown");
        let summary = &batch.summary;
        let (median, distribution) = match config.solver {
            Solver::Ga => ("Median epochs", "Epochs to solve"),
            Solver::MinConflicts => ("Median passes", "Passes to solve"),
        };
        let last = batch::seed_at(config.seed, total - 1);
        let seeds: SharedString = format!(
            "Seeds {}–{}{}",
            group_digits(config.seed),
            group_digits(last),
            if last < config.seed { " (wraps)" } else { "" }
        )
        .into();
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap_1()
            .text_xs()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(rgb(theme.muted_text))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme.text))
                            .child(board_size(config.size)),
                    )
                    .child(solver_label(config.solver))
                    .child(
                        div()
                            .id("batch-summary-seeds")
                            .flex_1()
                            .min_w(px(0.0))
                            .text_right()
                            .truncate()
                            .hint(theme, seeds.clone())
                            .child(seeds),
                    ),
            )
            .child(stats(summary, median, width, theme))
            .map(|panel| {
                if summary.runs == 0 {
                    panel.child(div().text_color(rgb(theme.muted_text)).child(
                        if batch.is_running() {
                            "Results appear as each run finishes."
                        } else {
                            "No runs finished. Run again to collect results."
                        },
                    ))
                } else {
                    panel.child(self.batch_distribution(distribution, theme, cx))
                }
            })
    }

    fn batch_distribution(
        &self,
        title: &'static str,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let collapsed = self.batch.distribution_collapsed;
        let runs = self.batch.summary.runs;
        let chevron = if collapsed { icons::NEXT } else { icons::DOWN };
        let heading = div().id("batch-disclosure");
        let heading = control(heading, theme, Role::DisclosureTriangle, title, true)
            .aria_expanded(!collapsed)
            .debug_selector(|| "batch-disclosure".to_owned())
            .flex()
            .items_center()
            .gap_1()
            .h(px(24.0))
            .mt_1()
            .px_1()
            .rounded_md()
            .cursor_pointer()
            .hover(|style| style.bg(rgb(theme.button)))
            .active(|style| style.bg(rgb(theme.button_active)))
            .hint(
                theme,
                if collapsed {
                    "Show distribution"
                } else {
                    "Hide distribution"
                },
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.batch.distribution_collapsed = !this.batch.distribution_collapsed;
                cx.notify();
            }))
            .child(chevron.paint(theme.muted_text))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(
                div()
                    .ml_auto()
                    .text_color(rgb(theme.muted_text))
                    .child(format!("{runs} {}", if runs == 1 { "run" } else { "runs" })),
            );
        div()
            .mt_1()
            .child(div().h(px(1.0)).bg(rgb(theme.button)))
            .child(heading)
            .when(!collapsed, |section| {
                section.child(self.batch_bars(title, theme, cx))
            })
    }

    fn batch_bars(&self, title: &'static str, theme: &'static Theme, cx: &Context<Self>) -> Div {
        let summary = &self.batch.summary;
        let bins = &summary.solved_distribution;
        div()
            .debug_selector(|| "batch-distribution".to_owned())
            .children(
                bins.iter()
                    .enumerate()
                    .map(|bin| self.batch_bar(Some(bin), title, theme, cx)),
            )
            .when(summary.solved < summary.runs, |chart| {
                chart
                    .when(!bins.is_empty(), |chart| {
                        chart.child(div().my(px(2.0)).h(px(1.0)).bg(rgb(theme.button)))
                    })
                    .child(self.batch_bar(None, title, theme, cx))
            })
    }

    /// The runs solved in the range of `bin`, the one at an index, or the unsolved
    /// runs for `None`. Clicking it filters the table.
    fn batch_bar(
        &self,
        bin: Option<(usize, &Bin)>,
        title: &'static str,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let summary = &self.batch.summary;
        let total = summary.runs;
        let (filter, label, count) = bin.map_or_else(
            || {
                let unsolved = total - summary.solved;
                (Filter::Unsolved, "Unsolved".to_owned(), unsolved)
            },
            |(_, bin)| {
                let range = if bin.first == bin.last {
                    group_digits(bin.first)
                } else {
                    format!("{}–{}", group_digits(bin.first), group_digits(bin.last))
                };
                let filter = Filter::Range(bin.first, bin.last);
                (filter, range, usize::from(bin.count))
            },
        );
        let index = bin.map(|(index, _)| index);
        let selected = self.batch.filter == filter;
        let (color, text_color) = if index.is_none() {
            (theme.warning, theme.warning)
        } else if selected {
            (theme.series_best, theme.changed_text)
        } else {
            (theme.series_best, theme.muted_text)
        };
        let action = if selected {
            "show all runs"
        } else {
            "filter results"
        };
        let (heading, separator) = index.map_or(("", ""), |_| (title, ": "));
        let hint = format!(
            "{heading}{separator}{label} · {count} of {total} completed. Click to {action}."
        );
        let last = summary.solved_distribution.last().map_or(0, |bin| bin.last);
        let bar = div().id(index.map_or_else(
            || ElementId::from("batch-bin-unsolved"),
            |index| ("batch-bin", index).into(),
        ));
        control(bar, theme, Role::Button, hint.clone(), true)
            .aria_toggled(selected.into())
            .debug_selector(move || {
                index.map_or_else(
                    || "batch-bin-unsolved".to_owned(),
                    |index| format!("batch-bin-{index}"),
                )
            })
            .flex()
            .items_center()
            .gap_1()
            .px_1()
            .h(px(20.0))
            .rounded_md()
            .cursor_pointer()
            .when(selected, |row| {
                row.bg(rgb(color).alpha(0.16))
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .hover(move |style| style.bg(rgb(color).alpha(if selected { 0.24 } else { 0.10 })))
            .visual_hint(theme, hint)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.filter_batch(
                    if this.batch.filter == filter {
                        Filter::All
                    } else {
                        filter
                    },
                    cx,
                );
            }))
            .child(
                div()
                    .w(px(range_width(last)))
                    .truncate()
                    .text_color(rgb(text_color))
                    .child(label),
            )
            .child(share_track(count, total, color, theme))
            .child(div().w(px(26.0)).text_right().child(count.to_string()))
            .child(
                div()
                    .w(px(38.0))
                    .text_right()
                    .text_color(rgb(theme.muted_text))
                    .child(percentage(count, total)),
            )
    }
}

/// Reserve the same space for every range, including the two grouped endpoints of
/// the widest, which ends at `last`.
const fn range_width(last: u32) -> f32 {
    match last {
        0..=9_999 => 76.0,
        10_000..=999_999 => 104.0,
        1_000_000..=99_999_999 => 136.0,
        _ => 172.0,
    }
}

/// A track filled to the share `count` is of `total`.
fn share_track(count: usize, total: usize, color: u32, theme: &Theme) -> Div {
    div()
        .flex_1()
        .h(px(8.0))
        .rounded_full()
        .bg(rgb(theme.chart_grid))
        .when(count > 0, |track| {
            track.child(
                div()
                    .h_full()
                    .w(relative(run_count(count) / run_count(total)))
                    .rounded_full()
                    .bg(rgb(color)),
            )
        })
}

fn percentage(count: usize, total: usize) -> SharedString {
    (count * 100 + total / 2)
        .checked_div(total)
        .map_or_else(|| "—".into(), |percent| format!("{percent}%").into())
}

/// A statistic over its `detail`, with its value and unit in `value`. A long value
/// takes a smaller size than `size`.
fn stat_cell(
    label: &'static str,
    (value, unit): (SharedString, &'static str),
    detail: SharedString,
    size: f32,
    color: u32,
) -> Div {
    let size = if value.len() > 10 { 13.0 } else { size };
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .items_center()
        .whitespace_nowrap()
        .child(div().text_xs().child(label))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap_1()
                .line_height(px(24.0))
                .child(
                    div()
                        .text_size(px(size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(color))
                        .child(value),
                )
                .when(!unit.is_empty(), |row| row.child(unit)),
        )
        .child(detail)
}

fn stats(summary: &Summary, median: &'static str, width: f32, theme: &'static Theme) -> Div {
    let size = if width < 400.0 { 17.0 } else { 19.0 };
    let divider = || div().w(px(1.0)).my_1().bg(rgb(theme.button_hover));
    let (elapsed, unit) = match summary.median_elapsed {
        Some(time) if time.as_millis() == 0 => (time.as_micros().to_string(), "µs"),
        Some(time) => elapsed_parts(time),
        None => ("—".to_owned(), ""),
    };
    let solved = if summary.runs == 0 {
        "—".into()
    } else {
        format!("{} of {}", summary.solved, summary.runs).into()
    };
    let conflicts = match (summary.median_best_conflicts, summary.fewest_best_conflicts) {
        (Some(median), Some(fewest)) => format!(
            "Median {} · Fewest {}",
            group_digits(median),
            group_digits(fewest)
        ),
        _ => "Median — · Fewest —".to_owned(),
    };
    div()
        .text_size(px(11.0))
        .line_height(px(16.0))
        .text_color(rgb(theme.muted_text))
        .child(
            div()
                .flex()
                .py_1()
                .bg(rgb(theme.background))
                .rounded_md()
                .child(stat_cell(
                    "Solved",
                    (percentage(summary.solved, summary.runs), ""),
                    solved,
                    size,
                    if summary.solved == 0 {
                        theme.text
                    } else {
                        theme.solved
                    },
                ))
                .child(divider())
                .child(stat_cell(
                    "Median time",
                    (elapsed.into(), unit),
                    "All runs".into(),
                    size,
                    theme.text,
                ))
                .child(divider())
                .child(stat_cell(
                    median,
                    (
                        summary
                            .median_solved_iteration
                            .map_or_else(|| "—".into(), |steps| group_digits(steps).into()),
                        "",
                    ),
                    "Solved runs".into(),
                    size,
                    theme.text,
                )),
        )
        .child(
            div()
                .pt_1()
                .flex()
                .justify_between()
                .text_xs()
                .child("Best conflicts")
                .child(div().text_color(rgb(theme.text)).child(conflicts)),
        )
}
