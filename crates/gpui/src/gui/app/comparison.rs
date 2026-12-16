//! Solver settings that differ between the two runs on the comparison chart.
//! Seeds and board sizes are reported by the chart's existing comparison notes.

use gpui::{Div, FontWeight, div, prelude::*, px, rgb};
use n_queens_problem::{Solver, run::RunConfig};

use super::{NQueensApp, solver_label, strategy_label};
use crate::gui::{
    history::{self, Entry},
    settings::Setting,
    theme::Theme,
    widgets::scroll_indicator,
};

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

impl NQueensApp {
    pub(super) fn comparison_details(&self, pair: [&Entry; 2], theme: &'static Theme) -> Div {
        let notes = history::comparison_notes(pair)
            .into_iter()
            .map(|(note, warning)| {
                let color = if warning {
                    theme.warning
                } else {
                    theme.muted_text
                };
                div().text_color(rgb(color)).child(note)
            });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .text_xs()
            .child(div().children(notes))
            .child(self.render_differences(pair, theme))
    }

    fn render_differences(&self, pair: [&Entry; 2], theme: &'static Theme) -> Div {
        let changes = differences(pair.map(|run| &run.config));
        let panel = div()
            .debug_selector(|| "comparison-settings".to_owned())
            .text_xs()
            .border_t_1()
            .border_color(rgb(theme.button))
            .pt_1();
        if changes.is_empty() {
            return panel
                .text_color(rgb(theme.muted_text))
                .child("Same solver settings");
        }

        let row = || {
            div()
                .flex()
                .items_center()
                .gap_1()
                .h(px(21.0))
                .flex_shrink_0()
        };
        let value = || div().w(px(108.0)).text_right();
        let [a, b] = pair;
        let header = row()
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                div()
                    .flex_1()
                    .child(format!("Differences ({})", changes.len())),
            )
            .child(
                value()
                    .text_color(rgb(theme.series_best))
                    .child(format!("A #{}", a.id)),
            )
            .child(
                value()
                    .text_color(rgb(theme.series_average))
                    .child(format!("B #{}", b.id)),
            );
        let rows = changes.into_iter().map(|change| {
            let [a, b] = change.values;
            row()
                .child(
                    div()
                        .flex_1()
                        .text_color(rgb(theme.muted_text))
                        .child(change.name),
                )
                .child(value().child(a))
                .child(value().child(b))
        });
        panel.flex().flex_col().child(header).child(
            div()
                .relative()
                .child(
                    div()
                        .id("comparison-rows")
                        .track_scroll(&self.differences_scroll)
                        .max_h(px(84.0))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .children(rows),
                )
                .child(scroll_indicator(self.differences_scroll.clone(), theme)),
        )
    }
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
