//! Run summaries and the differences table for the comparison chart.

use gpui::{
    Context, Div, FontWeight, Role, SharedString, div, point, prelude::*, px, relative, rgb,
};
use n_queens_problem::{Solver, run::RunConfig};

use super::{
    NQueensApp,
    keys::{ScrollRows, TABLE_CONTEXT},
    outcome, solver_label, strategy_label,
    toolbar::icons,
};
use crate::gui::{
    chart,
    hints::Hinted,
    history::{self, Entry, Slot},
    settings::{Direction, Setting},
    theme::Theme,
    widgets::{board_size, control, format_elapsed, group_digits, scroll_by, scroll_indicator},
};

const ROW_HEIGHT: f32 = 19.0;
/// The rows on screen; more scroll.
const ROWS: u8 = 2;

#[derive(Debug, PartialEq, Eq)]
struct Difference {
    name: &'static str,
    values: [String; 2],
}

fn differences(pair: [&RunConfig; 2]) -> Vec<Difference> {
    let mut rows = Vec::new();
    let mut compare = |name, [a, b]: [Option<String>; 2]| {
        if a != b {
            rows.push(Difference {
                name,
                values: [a, b].map(|value| value.unwrap_or_else(|| "—".to_owned())),
            });
        }
    };
    compare(
        "Solver",
        pair.map(|c| Some(solver_label(c.solver).to_owned())),
    );
    compare(
        "Selection",
        pair.map(|c| {
            (c.solver == Solver::Ga).then(|| strategy_label(c.ga.selection_strategy).to_owned())
        }),
    );
    // Include a setting used by either solver, once, in panel order.
    let active = pair.map(|config| {
        Setting::visible(config)
            .filter(|s| *s != Setting::LocalSearchAttempts || config.ga.local_search_rate > 0.0)
            .collect::<Vec<_>>()
    });
    let extra = active[1].iter().filter(|s| !active[0].contains(s));
    for setting in active[0].iter().chain(extra) {
        compare(
            setting.label(),
            [0, 1].map(|i| active[i].contains(setting).then(|| setting.value(pair[i]))),
        );
    }
    rows
}

/// The comparison plot in words, for assistive technology.
pub(super) fn description(pair: [&Entry; 2], unit: &str, cursor: Option<u32>) -> String {
    cursor.map_or_else(
        || "Best conflicts of runs A and B by iteration".to_owned(),
        |iteration| {
            let [a, b] = pair.map(|run| best_at(run, iteration));
            format!("Best conflicts at {unit} {iteration}: run A {a}, run B {b}")
        },
    )
}

/// A run's best count at `iteration`, or a dash once the run has ended.
fn best_at(run: &Entry, iteration: u32) -> String {
    chart::sample_near(&run.samples, f64::from(iteration)).map_or_else(
        || "—".to_owned(),
        |sample| group_digits(sample.best_conflicts),
    )
}

impl NQueensApp {
    pub(super) fn comparison_summary(
        &self,
        pair: [&Entry; 2],
        hovered: Option<u32>,
        theme: &'static Theme,
    ) -> Div {
        let colors = [theme.series_best, theme.series_average];
        let inks = [theme.text_best, theme.text_average];
        let cards = Slot::BOTH.into_iter().enumerate().map(|(index, slot)| {
            let run = pair[index];
            let progress = &run.progress;
            let name = slot.label();
            let color = rgb(colors[index]);
            let ink = rgb(inks[index]);
            let title: SharedString = format!("{name} #{}", group_digits(run.id)).into();
            let unit = match (run.config.solver, progress.iteration) {
                (Solver::Ga, 1) => "epoch",
                (Solver::Ga, _) => "epochs",
                (Solver::MinConflicts, 1) => "pass",
                (Solver::MinConflicts, _) => "passes",
            };
            let elapsed = if progress.elapsed.as_millis() == 0 {
                format!("{} µs", progress.elapsed.as_micros())
            } else {
                format_elapsed(progress.elapsed)
            };
            let metrics: SharedString =
                format!("{} {unit} · {elapsed}", group_digits(progress.iteration)).into();
            // Only the middle line changes as the cursor moves.
            let status = div().font_weight(FontWeight::SEMIBOLD);
            let status = if let Some(iteration) = hovered {
                let best = best_at(run, iteration);
                status
                    .debug_selector(move || format!("comparison-best-{name}"))
                    .text_color(ink)
                    .child(format!("Best {best}"))
            } else {
                let (label, tint) = progress.stop_reason.map_or_else(
                    || ("Unfinished", rgb(theme.muted_text)),
                    |reason| outcome(reason, theme),
                );
                status.text_color(tint).child(label)
            };
            let tint = if self.chart_view.shown_runs[index] {
                0.1
            } else {
                0.04
            };
            div()
                .id(("comparison-card", index))
                .debug_selector(move || format!("comparison-{name}"))
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .justify_center()
                .rounded_md()
                .px_2()
                .bg(color.alpha(tint))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .id("comparison-id")
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ink)
                                .hint(theme, title.clone())
                                .child(title),
                        )
                        .child(board_size(run.config.size)),
                )
                .child(status)
                .child(
                    div()
                        .id("comparison-metrics")
                        .text_size(px(11.0))
                        .truncate()
                        .hint(theme, metrics.clone())
                        .child(metrics),
                )
        });
        div()
            .debug_selector(|| "comparison-summary".to_owned())
            .flex()
            .flex_shrink_0()
            .h(px(60.0))
            .gap_2()
            .text_xs()
            .line_height(px(17.0))
            .whitespace_nowrap()
            .text_color(rgb(theme.muted_text))
            .children(cards)
    }

    pub(super) fn comparison_details(
        &self,
        pair: [&Entry; 2],
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let changes = differences(pair.map(|run| &run.config));
        let panel = div()
            .debug_selector(|| "comparison-settings".to_owned())
            .flex()
            .flex_col()
            .flex_shrink_0()
            .text_xs()
            .line_height(px(16.0))
            .whitespace_nowrap()
            .child(comparison_notes(pair, theme))
            .child(div().h(px(1.0)).my_1().bg(rgb(theme.button)));
        if changes.is_empty() {
            return panel.child(
                div()
                    .h(px(20.0))
                    .flex()
                    .items_center()
                    .text_color(rgb(theme.muted_text))
                    .child("Same solver settings"),
            );
        }

        let collapsed = self.chart_view.differences_collapsed;
        let chevron = if collapsed { icons::NEXT } else { icons::DOWN };
        let header = table_row().id("comparison-disclosure");
        let role = Role::DisclosureTriangle;
        let header = control(header, theme, role, "Setting differences", true)
            .aria_expanded(!collapsed)
            .debug_selector(|| "comparison-disclosure".to_owned())
            .h(px(20.0))
            .px_1()
            .font_weight(FontWeight::SEMIBOLD)
            .rounded_md()
            .cursor_pointer()
            .hover(|style| style.bg(rgb(theme.button)))
            .active(|style| style.bg(rgb(theme.button_active)))
            .hint(
                theme,
                if collapsed {
                    "Show setting differences"
                } else {
                    "Hide setting differences"
                },
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.chart_view.differences_collapsed = !this.chart_view.differences_collapsed;
                cx.notify();
            }))
            .child(chevron.paint(theme.muted_text))
            .child("Differences")
            .child(
                div()
                    .rounded_full()
                    .px_1()
                    .bg(rgb(theme.button))
                    .text_color(rgb(theme.muted_text))
                    .child(changes.len().to_string()),
            )
            .child(div().flex_1())
            .child(
                value_cell()
                    .text_color(rgb(theme.text_best))
                    .child(format!("A #{}", group_digits(pair[0].id))),
            )
            .child(
                value_cell()
                    .text_color(rgb(theme.text_average))
                    .child(format!("B #{}", group_digits(pair[1].id))),
            );
        panel.child(header).when(!collapsed, |panel| {
            panel.child(self.difference_rows(changes, theme, cx))
        })
    }

    fn difference_rows(
        &self,
        changes: Vec<Difference>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let scrolls = changes.len() > usize::from(ROWS);
        let rows = changes.into_iter().enumerate().map(|(index, change)| {
            let [a, b] = change.values;
            table_row()
                .id(("comparison-row", index))
                .role(Role::ListItem)
                .aria_label(format!("{}: A {a}, B {b}", change.name))
                .h(px(ROW_HEIGHT))
                // In line with the heading above.
                .px_1()
                .when(index > 0, |row| {
                    row.border_t_1().border_color(rgb(theme.button).alpha(0.6))
                })
                .visual_hint(theme, format!("{}\nA: {a}\nB: {b}", change.name))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_color(rgb(theme.muted_text))
                        .child(change.name),
                )
                .child(value_cell().child(a))
                .child(value_cell().child(b))
        });
        let list = div().id("comparison-rows");
        let name = "Settings that differ";
        div()
            .relative()
            .child(
                control(list, theme, Role::List, name, scrolls)
                    .key_context(TABLE_CONTEXT)
                    .on_action(cx.listener(|this, ScrollRows(direction), window, _| {
                        let shift = match direction {
                            Direction::Up => px(ROW_HEIGHT),
                            Direction::Down => px(-ROW_HEIGHT),
                        };
                        scroll_by(&this.differences_scroll, point(px(0.0), shift), window);
                    }))
                    .debug_selector(|| "comparison-rows".to_owned())
                    .track_scroll(&self.differences_scroll)
                    .max_h(px(ROW_HEIGHT * f32::from(ROWS)))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(rows),
            )
            .child(scroll_indicator(self.differences_scroll.clone(), theme))
    }
}

fn table_row() -> Div {
    div().flex().flex_shrink_0().items_center().gap_1()
}

fn value_cell() -> Div {
    div()
        .flex_shrink_0()
        .w(relative(0.29))
        .text_right()
        .truncate()
}

fn comparison_notes(pair: [&Entry; 2], theme: &'static Theme) -> Div {
    let [a, b] = pair;
    let mut notes = history::comparison_notes(pair).into_iter();
    let (seeds, _) = notes.next().expect("every comparison describes its seeds");
    let mut details = seeds.clone();
    for (warning, _) in notes {
        details.push('\n');
        details.push_str(&warning);
    }
    let warning = || div().flex_shrink_0().text_color(rgb(theme.warning));
    div().h(px(16.0)).child(
        div()
            .id("comparison-notes")
            .debug_selector(|| "comparison-notes".to_owned())
            .flex()
            .h_full()
            .items_center()
            .gap_2()
            .text_size(px(11.0))
            .text_color(rgb(theme.muted_text))
            .hint(theme, details)
            .child(div().flex_1().min_w(px(0.0)).truncate().child(seeds))
            .when(a.config.size != b.config.size, |row| {
                row.child(
                    warning()
                        .debug_selector(|| "comparison-size-warning".to_owned())
                        .child("Board sizes differ"),
                )
            })
            .when(a.config.solver != b.config.solver, |row| {
                row.child(
                    warning()
                        .debug_selector(|| "comparison-solver-warning".to_owned())
                        .child("Epochs ≠ passes"),
                )
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use n_queens_problem::ga::SelectionStrategy;

    #[test]
    fn only_effective_parameters_are_compared() {
        let a = RunConfig::new(Solver::Ga, 18, 42);
        let mut b = a;
        b.ga.local_search_attempts += 1;
        b.max_passes += 1;
        b.seed += 1;
        assert_eq!(differences([&a, &b]), []);

        b.ga.population = 100;
        b.ga.selection_strategy = SelectionStrategy::Roulette;
        b.ga.local_search_rate = 0.05;
        let changes = differences([&a, &b]);
        let values = |label| &changes.iter().find(|row| row.name == label).unwrap().values;
        assert_eq!(changes.len(), 5);
        assert_eq!(values("Population"), &["500", "100"]);
        assert_eq!(values("Selection"), &["Tournament", "Roulette"]);
        assert_eq!(values("Tournament size"), &["3", "—"]);
        assert_eq!(values("Local search rate"), &["0 %", "5 %"]);
        assert_eq!(values("Local search tries"), &["—", "9"]);
    }

    #[test]
    fn min_conflicts_only_uses_the_pass_limit() {
        let a = RunConfig::new(Solver::MinConflicts, 18, 42);
        let mut b = a;
        b.ga.max_epochs = 100;
        b.max_passes = 20;
        let changes = differences([&a, &b]);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].name, "Max passes");
        assert_eq!(changes[0].values, ["1\u{202f}000", "20"]);

        b.solver = Solver::Ga;
        let changes = differences([&a, &b]);
        let values = |label| &changes.iter().find(|row| row.name == label).unwrap().values;
        assert_eq!(values("Solver"), &["Min-conflicts", "Genetic algorithm"]);
        assert_eq!(values("Max passes"), &["1\u{202f}000", "—"]);
        assert_eq!(values("Max epochs"), &["—", "100"]);
    }
}
