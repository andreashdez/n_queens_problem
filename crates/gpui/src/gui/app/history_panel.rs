//! A scrollable run browser with comparison choices outside the scroll area.

mod actions;
mod sparkline;

use gpui::{
    Context, Div, FontWeight, Rgba, Role, SharedString, Stateful, div, prelude::*, px, rgb,
};
use n_queens_problem::{Solver, ga::StopReason};

use super::{
    Dropdown, NQueensApp, Row, outcome, solver_label,
    stats::status_badge,
    toolbar::{icons, tool_button},
};
use crate::gui::{
    hints::Hinted,
    history::{CAPACITY, Entry, Slot},
    theme::Theme,
    widgets::{ROW_LABEL, board_size, control, format_elapsed, group_digits, selection_bar},
};
pub(super) use actions::HistoryAction;
use sparkline::sparkline;

const fn slot_color(slot: Slot, theme: &Theme) -> u32 {
    match slot {
        Slot::A => theme.series_best,
        Slot::B => theme.series_average,
    }
}

const fn slot_text(slot: Slot, theme: &Theme) -> u32 {
    match slot {
        Slot::A => theme.text_best,
        Slot::B => theme.text_average,
    }
}

fn badge(entry: &Entry, theme: &Theme) -> (Div, &'static str, Rgba) {
    let (label, color) = entry.progress.stop_reason.map_or_else(
        || ("Unfinished", rgb(theme.muted_text)),
        |reason| outcome(reason, theme),
    );
    let marker = match entry.progress.stop_reason {
        Some(StopReason::Solved) => div().child(icons::CHECK.paint(theme.solved)),
        Some(StopReason::Unsolvable) => div().child(icons::CLOSE.paint(theme.error)),
        _ => div().size(px(6.0)).rounded_full().bg(color),
    };
    (
        status_badge(label, color, marker).h(px(22.0)).text_xs(),
        label,
        color,
    )
}

/// The full value stays available when a long seed, id or metric is shortened.
fn value(id: &'static str, text: impl Into<SharedString>, theme: &'static Theme) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .flex_1()
        .min_w(px(0.0))
        .truncate()
        .hint(theme, text.clone())
        .child(text)
}

/// A run's number, board size, solver and outcome.
fn title(entry: &Entry, badge: Div, width: f32, theme: &'static Theme) -> Div {
    let config = &entry.config;
    let solver = solver_label(config.solver);
    let compact = width < 400.0 || (config.size >= 1000 && width < 450.0);
    let short = match config.solver {
        Solver::Ga => "GA",
        Solver::MinConflicts => "MC",
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .text_xs()
        .text_color(rgb(theme.muted_text))
        .child(
            value("run-number", format!("#{}", group_digits(entry.id)), theme)
                .flex_none()
                .max_w(px(61.0)),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(theme.text))
                .child(board_size(config.size)),
        )
        .child(
            div()
                .id("run-solver")
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .hint(theme, solver)
                .child(if compact { short } else { solver }),
        )
        .child(badge)
}

/// How long a run took, how far it got, and how it got there.
fn metrics(
    entry: &Entry,
    color: Rgba,
    width: f32,
    theme: &'static Theme,
    cx: &Context<NQueensApp>,
) -> Div {
    let progress = &entry.progress;
    let unit = match (entry.config.solver, progress.iteration) {
        (Solver::Ga, 1) => "epoch",
        (Solver::Ga, _) => "epochs",
        (Solver::MinConflicts, 1) => "pass",
        (Solver::MinConflicts, _) => "passes",
    };
    let conflicts = progress.board.get_conflicts_sum();
    let conflict_label = if conflicts == 1 {
        "conflict"
    } else {
        "conflicts"
    };
    div()
        .flex()
        .gap_1()
        .items_center()
        .text_xs()
        .text_color(rgb(theme.muted_text))
        .child(value(
            "run-iteration",
            format!("{} {unit}", group_digits(progress.iteration)),
            theme,
        ))
        .child(
            value(
                "run-conflicts",
                format!("{} {conflict_label}", group_digits(conflicts)),
                theme,
            )
            .when(conflicts > 0, |text| text.text_color(color)),
        )
        .child(value("run-time", format_elapsed(progress.elapsed), theme).max_w(px(72.0)))
        .child(sparkline(
            entry,
            (width * 0.18).min(128.0),
            color,
            theme,
            cx,
        ))
}

/// The height of the boxes for picking A and B, and of the buttons beside them.
const BOX_HEIGHT: f32 = 26.0;

impl NQueensApp {
    /// The box for the run picked as A or B. Clicking it removes the pick.
    fn comparison_slot(
        &self,
        slot: Slot,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let selection = self.runs.picked(slot);
        let name = slot.label();
        let (color, ink) = if selection.is_some() {
            (slot_color(slot, theme), slot_text(slot, theme))
        } else {
            (theme.muted_text, theme.muted_text)
        };
        let label = selection.map_or_else(
            || format!("{name} · Pick a run"),
            |id| format!("{name} · #{id}"),
        );
        let hint = selection.map_or_else(
            || format!("Click {name} on a run to select it"),
            |id| format!("Remove run #{id} from {name}"),
        );
        let id = ("compare-slot", slot as usize);
        let picked = selection.is_some();
        control(div().id(id), theme, Role::Button, hint.clone(), picked)
            .debug_selector(move || format!("compare-{name}"))
            .flex()
            .flex_1()
            .min_w(px(0.0))
            .gap_1()
            .h(px(BOX_HEIGHT))
            .items_center()
            .justify_center()
            .rounded_md()
            .px_1()
            .text_xs()
            .text_color(rgb(ink))
            .bg(rgb(color).alpha(0.12))
            .visual_hint(theme, hint)
            .child(div().truncate().child(label))
            .when_some(selection, |chip, id| {
                chip.cursor_pointer()
                    .font_weight(FontWeight::SEMIBOLD)
                    .hover(move |style| style.bg(rgb(color).alpha(0.22)))
                    .child(icons::CLOSE.paint(ink))
                    .on_click(cx.listener(move |this, _, _, cx| this.pick_run(slot, id, cx)))
            })
    }

    pub(super) fn comparison_strip(
        &self,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let pair = self.runs.pair().is_some();
        let picked = Slot::BOTH
            .into_iter()
            .any(|slot| self.runs.picked(slot).is_some());
        div()
            .debug_selector(|| "comparison-strip".to_owned())
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .pb_1()
            .border_b_1()
            .border_color(rgb(theme.button))
            .child(
                div()
                    .text_size(px(ROW_LABEL))
                    .text_color(rgb(theme.muted_text))
                    .child("Compare"),
            )
            .child(self.comparison_slot(Slot::A, theme, cx))
            .child(
                tool_button(
                    theme,
                    "swap-comparison",
                    "Swap A and B",
                    icons::SWAP,
                    pair,
                    false,
                )
                .h(px(BOX_HEIGHT))
                .px(px(5.0))
                .hint(theme, "Swap A and B")
                .when(pair, |button| {
                    button.on_click(cx.listener(|this, _, _, cx| {
                        this.runs.swap_comparison();
                        this.show_comparison(cx);
                    }))
                }),
            )
            .child(self.comparison_slot(Slot::B, theme, cx))
            .child(
                tool_button(
                    theme,
                    "reset-comparison",
                    "Reset comparison",
                    icons::RESET,
                    picked,
                    false,
                )
                .h(px(BOX_HEIGHT))
                .px(px(5.0))
                .when(width >= 420.0, |button| button.px(px(7.0)).child("Reset"))
                .hint(theme, "Reset comparison without deleting any runs")
                .when(picked, |button| {
                    button.on_click(cx.listener(|this, _, _, cx| {
                        this.runs.reset_comparison();
                        this.show_comparison(cx);
                    }))
                }),
            )
    }

    pub(super) fn render_history<E: ParentElement>(
        &self,
        panel: E,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> E {
        if self.runs.is_empty() {
            return panel.child(
                div()
                    .debug_selector(|| "empty-history".to_owned())
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .py_4()
                    .text_xs()
                    .text_color(rgb(theme.muted_text))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(36.0))
                            .rounded_full()
                            .bg(rgb(theme.accent).alpha(0.12))
                            .child(icons::HISTORY.paint(theme.changed_text)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(theme.text))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("No runs yet"),
                    )
                    .child("Finished and stopped runs will appear here.")
                    .child(format!(
                        "Your last {CAPACITY} runs are saved automatically."
                    )),
            );
        }
        panel.children(self.runs.entries().enumerate().map(|(index, entry)| {
            div()
                .flex_shrink_0()
                .when(index > 0, |row| {
                    row.border_t_1().border_color(rgb(theme.button)).pt_1()
                })
                .child(self.history_row(entry, width, theme, cx))
        }))
    }

    fn history_row(
        &self,
        entry: &Entry,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let id = entry.id;
        let shown = self.shown_entry == Some(id);
        let (badge, outcome_label, color) = badge(entry, theme);
        let seed = format!("Seed {}", group_digits(entry.config.seed));
        let footer = div()
            .flex()
            .items_center()
            .gap_1()
            .text_xs()
            .text_color(rgb(theme.muted_text))
            .child(value("run-seed", seed, theme))
            .child(self.history_actions(id, theme, cx));
        div()
            .id(("run", id as usize))
            .role(Role::ListItem)
            .aria_label(format!(
                "Run {id}, {}, {}, {}",
                board_size(entry.config.size),
                solver_label(entry.config.solver),
                outcome_label
            ))
            .aria_selected(shown)
            .debug_selector(move || format!("history-run-{id}"))
            .relative()
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .py_1()
            .rounded_md()
            .whitespace_nowrap()
            .when(shown, |row| {
                row.bg(rgb(theme.accent).alpha(0.11))
                    .child(selection_bar(theme))
            })
            .when(self.is_idle(), |row| {
                row.cursor_pointer()
                    .hover(move |style| {
                        style.bg(if shown {
                            rgb(theme.accent).alpha(0.18)
                        } else {
                            rgb(theme.button)
                        })
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.show_entry(id, cx)))
            })
            .child(title(entry, badge, width, theme))
            .child(metrics(entry, color, width, theme, cx))
            .child(footer)
    }

    fn history_actions(&self, id: u32, theme: &'static Theme, cx: &Context<Self>) -> Stateful<Div> {
        let slots = Slot::BOTH.map(|slot| {
            let selected = self.runs.picked(slot) == Some(id);
            let color = slot_color(slot, theme);
            let name = slot.label();
            let hint = if selected {
                format!("Remove from {name}")
            } else {
                format!("Compare as {name}")
            };
            let label = format!("Compare run {id} as {name}");
            control(div().id(name), theme, Role::Button, label, true)
                .aria_toggled(selected.into())
                .debug_selector(move || format!("pick-{name}-{id}"))
                .flex()
                .items_center()
                .justify_center()
                .w(px(28.0))
                .h(px(22.0))
                .rounded_sm()
                .cursor_pointer()
                .font_weight(FontWeight::SEMIBOLD)
                .hint(theme, hint)
                .when(selected, |button| {
                    button
                        .bg(rgb(color).alpha(0.16))
                        .text_color(rgb(slot_text(slot, theme)))
                })
                .hover(move |style| style.bg(rgb(color).alpha(0.25)))
                .on_click(cx.listener(move |this, _, _, cx| this.pick_run(slot, id, cx)))
                .child(name)
        });
        let idle = self.is_idle();
        let name = format!("Rerun run {id}");
        let rerun = tool_button(theme, "history-rerun", name, icons::REPLAY, idle, false)
            .size(px(BOX_HEIGHT))
            .px_0()
            .debug_selector(move || format!("rerun-{id}"))
            .hint(
                theme,
                if idle {
                    "Rerun with the same settings and seed"
                } else {
                    "Stop or reset the run first"
                },
            )
            .when(idle, |button| {
                button.on_click(cx.listener(move |this, _, _, cx| this.rerun(id, cx)))
            });
        let menu = Dropdown::History(id);
        let name = format!("More actions for run {id}");
        let open = self.is_open(menu);
        let toggle = tool_button(theme, "history-more", name, icons::MORE, true, open)
            .size(px(BOX_HEIGHT))
            .px_0()
            .debug_selector(move || format!("more-{id}"));
        let more = self.dropdown(
            menu,
            toggle,
            "More actions for this run",
            HistoryAction::ALL.into_iter().map(HistoryAction::row),
            theme,
            cx,
        );
        div()
            .id("history-actions")
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            // No child action, including a deferred menu click, should also load the row.
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .p(px(2.0))
                    .rounded_md()
                    .bg(rgb(theme.background))
                    .children(slots),
            )
            .child(rerun)
            .child(more)
    }
}
