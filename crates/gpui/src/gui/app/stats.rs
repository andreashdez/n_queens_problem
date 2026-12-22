//! A single statistics surface. Its geometry depends on the available space,
//! never on a changing value, run phase, or timeline selection.

mod motion;

use gpui::{
    Context, Div, FontWeight, Rgba, Role, SharedString, Stateful, Window, div, prelude::*, px,
    relative, rgb,
};
use n_queens_problem::Solver;

use super::{
    NQueensApp, Span,
    board_panel::{GAP, STACK_GAP, Stats},
    inspector::INSPECTOR_HEIGHT,
    iteration_rate, rate_label,
    toolbar::TOOLBAR_HEIGHT,
};
use crate::gui::{
    hints::Hinted,
    theme::Theme,
    widgets::{elapsed_parts, group_digits},
};
pub(super) use motion::Motion;

const CELL_WIDTH: f32 = 126.0;
const CELL_HEIGHT: f32 = 70.0;
const ESSENTIAL: u16 = 3;
const ALL: u16 = 6;

pub(super) fn status_badge(status: &'static str, color: Rgba, marker: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap_1()
        .h(px(26.0))
        .px_2()
        .rounded_full()
        .bg(color.alpha(0.13))
        .text_color(color)
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .child(marker)
        .child(status)
}

struct Panel {
    theme: &'static Theme,
    columns: u16,
    cell_width: f32,
}

impl Panel {
    /// Choose the arrangement leaving the largest square. A zoomed board always
    /// needs the side stack for its navigator.
    fn fit(theme: &'static Theme, width: f32, height: f32, focus: bool, zoomed: bool) -> Self {
        let count = if focus { ESSENTIAL } else { ALL };
        let columns = if width >= CELL_WIDTH * f32::from(count) {
            count
        } else {
            ESSENTIAL
        };
        let under = width.min(CELL_HEIGHT.mul_add(-f32::from(count / columns), height - GAP));
        let beside = height.min(width - CELL_WIDTH - STACK_GAP);
        if zoomed || beside >= under {
            Self {
                theme,
                columns: 1,
                cell_width: CELL_WIDTH,
            }
        } else {
            Self {
                theme,
                columns,
                cell_width: (under / f32::from(columns))
                    .floor()
                    .clamp(CELL_WIDTH, 180.0),
            }
        }
    }

    fn cell(&self, index: u16, label: &'static str, hint: &'static str) -> Stateful<Div> {
        let divider = || div().absolute().bg(rgb(self.theme.button));
        div()
            .id(label)
            .role(Role::Label)
            .aria_label(label)
            .debug_selector(|| label.to_owned())
            .hint(self.theme, hint)
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .w(px(self.cell_width))
            .h(px(CELL_HEIGHT))
            .pt(px(6.0))
            .whitespace_nowrap()
            .when(!index.is_multiple_of(self.columns), |cell| {
                cell.child(divider().left_0().top_2().bottom_2().w(px(1.0)))
            })
            .when(index >= self.columns, |cell| {
                cell.child(divider().top_0().left_2().right_2().h(px(1.0)))
            })
            .child(
                div()
                    .text_xs()
                    .line_height(px(18.0))
                    .text_color(rgb(self.theme.muted_text))
                    .child(label),
            )
    }

    fn number(&self, value: Option<String>) -> Div {
        let size = if value.as_ref().is_some_and(|s| s.len() > 13) {
            15.0
        } else {
            18.0
        };
        div()
            .text_size(px(size))
            .line_height(px(26.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(if value.is_some() {
                self.theme.text
            } else {
                self.theme.disabled_text
            }))
            .child(value.map_or_else(|| SharedString::from("—"), SharedString::from))
    }

    /// A cell with one number, or a dash for none.
    fn number_cell(
        &self,
        index: u16,
        label: &'static str,
        hint: &'static str,
        value: Option<String>,
    ) -> Stateful<Div> {
        self.cell(index, label, hint)
            .when_some(value.clone(), StatefulInteractiveElement::aria_value)
            .child(self.number(value))
    }

    fn unit(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(11.0))
            .text_color(rgb(self.theme.muted_text))
            .child(text.into())
    }

    fn status(&self, app: &NQueensApp) -> Stateful<Div> {
        let (status, color) = app.status(self.theme);
        let label = if app.timeline.inspecting() {
            "Run status"
        } else {
            "Status"
        };
        self.cell(
            0,
            label,
            "State of the live run, even while previewing or pinning a different step",
        )
        .aria_value(status)
        .child(status_badge(
            status,
            color,
            div().size(px(7.0)).rounded_full().bg(color),
        ))
    }

    fn iteration(&self, app: &NQueensApp, animated: Option<f32>) -> Stateful<Div> {
        let cell = self.cell(2, app.iteration_label(), "Displayed step out of the allowed maximum. The bar shows budget used, not estimated completion.");
        let Some(iteration) = app.displayed_iteration() else {
            return cell.child(self.number(None));
        };
        // A historical sample may not have a reconstructed board yet.
        let limit = app
            .displayed()
            .map_or_else(|| app.config.iteration_limit(), |p| p.iteration_limit);
        let used = animated.unwrap_or_else(|| fraction(iteration, limit));
        let cell = cell.aria_value(format!("{iteration} of {limit}"));
        let count = self
            .number(Some(group_digits(iteration)))
            .when(limit >= 100_000, |value| value.text_size(px(15.0)));
        cell.child(
            div()
                .flex()
                .items_baseline()
                .gap_1()
                .child(count)
                .child(self.unit(format!("/ {}", group_digits(limit)))),
        )
        .child(
            div()
                .absolute()
                .bottom(px(9.0))
                .left_3()
                .right_3()
                .debug_selector(|| "budget-track".to_owned())
                .h(px(5.0))
                .rounded_full()
                .bg(rgb(self.theme.button))
                .child(
                    div()
                        .debug_selector(|| "budget-used".to_owned())
                        .h_full()
                        .w(relative(used))
                        .rounded_full()
                        .bg(rgb(self.theme.running)),
                ),
        )
    }

    fn elapsed(&self, app: &NQueensApp, index: u16, label: &'static str) -> Stateful<Div> {
        let cell = self.cell(
            index,
            label,
            "Solver time for the run, excluding pauses and playback delays",
        );
        let Some(progress) = app.progress.as_deref() else {
            return cell.child(self.number(None));
        };
        let (time, unit) = elapsed_parts(progress.elapsed);
        cell.aria_value(format!("{time} {unit}")).child(
            div()
                .flex()
                .items_baseline()
                .gap_1()
                .child(self.number(Some(time)))
                .child(self.unit(unit)),
        )
    }

    fn details(&self, panel: Div, app: &NQueensApp) -> Div {
        let progress = app.progress.as_deref();
        if app.timeline.inspecting() {
            let latest = match app.config.solver {
                Solver::Ga => "Latest epoch",
                Solver::MinConflicts => "Latest pass",
            };
            return panel
                .child(self.number_cell(
                    3,
                    latest,
                    "Latest step of the run, independent of the displayed sample",
                    progress.map(|p| group_digits(p.iteration)),
                ))
                .child(self.number_cell(
                    4,
                    "Latest best",
                    "Fewest conflicts in the live run so far",
                    progress.map(|p| group_digits(p.board.get_conflicts_sum())),
                ))
                .child(self.elapsed(app, 5, "Run time"));
        }
        panel
            .child(self.elapsed(app, 3, "Solver time"))
            .child(self.number_cell(
                4,
                "Restarts",
                "Number of times the solver restarted this search",
                progress.map(|p| group_digits(p.restarts)),
            ))
            .child(self.number_cell(
                5,
                rate_label(app.config.solver),
                "Average steps per second of solver time, excluding pauses and playback delays",
                progress.and_then(iteration_rate),
            ))
    }
}

fn fraction(iteration: u32, limit: u32) -> f32 {
    Span::full(limit).fraction(iteration.min(limit))
}

impl NQueensApp {
    pub(super) fn render_stats(
        &mut self,
        width: f32,
        theme: &'static Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stats {
        let zoomed = !self.viewport().is_full();
        let height = f32::from(window.viewport_size().height)
            - super::BOTH_EDGES
            - TOOLBAR_HEIGHT
            - GAP
            - INSPECTOR_HEIGHT;
        let panel = Panel::fit(theme, width, height, self.focus_mode, zoomed);
        let stacked = panel.columns == 1;
        if cx.reduce_motion() || self.timeline.inspecting() {
            self.stat_motion = Motion::default();
        }
        let frame = self.stat_motion.frame(cx.background_executor().now());
        if frame.active() {
            window.request_animation_frame();
        }
        let surface = div()
            .debug_selector(|| "statistics".to_owned())
            .grid()
            .grid_cols_min_content(panel.columns)
            .rounded_lg()
            .bg(rgb(theme.panel))
            .child(panel.status(self))
            .child(panel.cell(1, "Best conflicts", "Attacking pairs on the displayed board. ↓ is the improvement from the start. Flat counts steps without a new best. ≥ and ≤ mark bounds in saved history.")
                .when_some(self.displayed_best(), |cell, best| cell.aria_value(best.to_string()))
                .child(self.conflict_stat(theme, frame.flash)))
            .child(panel.iteration(self, frame.budget))
            .when(!self.focus_mode, |surface| panel.details(surface, self));
        let stats = div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(surface)
            .when_some(self.error.clone(), |stats, error| {
                stats.child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme.error))
                        .when(stacked, |message| message.w(px(CELL_WIDTH)))
                        .child(error),
                )
            });
        if stacked {
            Stats::Beside(stats.when(zoomed, |stack| stack.child(self.minimap(theme, cx))))
        } else {
            Stats::Below(stats)
        }
    }
}
