//! The execution bar stays within reach even at the bottom of a long batch.

use std::{fs, time::Instant};

use gpui::{
    Context, Div, FontWeight, Role, Stateful, Window, canvas, div, fill, prelude::*, px, rgb,
};
use n_queens_problem::Solver;

use super::{BATCH_POLL, Batch, NQueensApp, Theme, run_count};
use crate::gui::{
    app::{
        keys::actions::{NextTab, PreviousTab},
        stats::status_badge,
        tabs::stepped,
        toolbar::{button_base, icons, tool_button},
    },
    batch::{self, RUN_COUNTS},
    export,
    hints::Hinted,
    widgets::{ROW_LABEL, group_digits, label, segmented, tab_segment},
};

impl Batch {
    fn status(&self, theme: &Theme, total: usize) -> (&'static str, u32) {
        if self.error.is_some() {
            ("Failed", theme.error)
        } else if self.can_cancel() {
            ("Running", theme.running)
        } else if self.is_running() {
            ("Cancelling", theme.warning)
        } else if self.results.len() < total {
            ("Cancelled", theme.warning)
        } else {
            ("Complete", theme.solved)
        }
    }
}

/// Ease only between reports. Completion, cancellation and Reduce Motion use the exact count.
fn progress_track(
    done: usize,
    total: usize,
    from: Option<(usize, Instant)>,
    color: u32,
    theme: &Theme,
) -> Div {
    let (done, total) = (run_count(done), run_count(total));
    let from = from.map(|(previous, start)| (run_count(previous), start));
    div()
        .h(px(5.0))
        .rounded_full()
        .bg(rgb(theme.chart_grid))
        .child(
            canvas(
                |_, _, _| {},
                move |mut bounds, (), window, cx| {
                    let mut shown = done;
                    if !cx.reduce_motion()
                        && let Some((previous, start)) = from
                    {
                        let elapsed = cx.background_executor().now().duration_since(start);
                        if elapsed < BATCH_POLL {
                            let t = gpui::ease_in_out(elapsed.div_duration_f32(BATCH_POLL));
                            shown = (done - previous).mul_add(t, previous);
                            window.request_animation_frame();
                        }
                    }
                    bounds.size.width *= shown / total;
                    if bounds.size.width > px(0.0) {
                        window.paint_quad(
                            fill(bounds, rgb(color)).corner_radii(bounds.size.height / 2.0),
                        );
                    }
                },
            )
            .size_full(),
        )
}

impl NQueensApp {
    fn step_batch_count(&mut self, step: isize, cx: &mut Context<Self>) {
        if !self.batch.is_running()
            && let Some(count) = stepped(&RUN_COUNTS, self.batch.count, step, |_| true)
        {
            self.batch.count = count;
            cx.notify();
        }
    }

    pub(super) fn batch_setup(&self, theme: &'static Theme, cx: &Context<Self>) -> Div {
        let batch = &self.batch;
        let locked = batch.is_running();
        let count = batch.count;
        let options = RUN_COUNTS.map(|size| {
            let selected = size == count;
            tab_segment(
                theme,
                ("batch-count", size),
                size.to_string(),
                selected,
                !locked,
            )
            .debug_selector(move || format!("batch-count-{size}"))
            .flex_1()
            .flex()
            .justify_center()
            .items_center()
            .h_full()
            .px_0()
            .when(locked && !selected, |button| {
                button.text_color(rgb(theme.muted_text))
            })
            .hint(
                theme,
                if locked {
                    "Batch size is locked until the batch stops".to_owned()
                } else {
                    format!("Run {size} consecutive seeds · ← and → change the count")
                },
            )
            .when(!locked, |button| {
                button.on_click(cx.listener(move |this, _, window, cx| {
                    this.batch.count = size;
                    this.batch_count_focus.focus(window, cx);
                    cx.notify();
                }))
            })
        });
        let focus = &self.batch_count_focus;
        let selector = segmented(theme, "batch-counts", "Runs in a batch", focus, options)
            .flex_1()
            .h(px(30.0))
            .on_action(cx.listener(|this, _: &PreviousTab, _, cx| this.step_batch_count(-1, cx)))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| this.step_batch_count(1, cx)));
        // Board settings may change while a batch owns its own seed range.
        let seed = match (batch.shown, locked) {
            (Some((config, _)), true) => config.seed,
            _ => self.config.seed,
        };
        let workers = batch
            .running
            .as_ref()
            .map_or_else(|| batch::workers(count), |run| run.workers);
        let last = batch::seed_at(seed, count - 1);
        let seeds = format!("Seeds {}–{}", group_digits(seed), group_digits(last));
        let parallel = if workers == 1 {
            "1 worker".to_owned()
        } else {
            format!("{workers} parallel workers")
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_1()
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(
                        label(theme, "Runs")
                            .text_size(px(ROW_LABEL))
                            .min_w(px(60.0)),
                    )
                    .child(selector),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(rgb(theme.muted_text))
                    .child(
                        div()
                            .id("batch-seeds")
                            .flex_1()
                            .min_w(px(0.0))
                            .truncate()
                            .hint(theme, format!("{count} consecutive seeds: {seed}–{last}"))
                            .child(seeds),
                    )
                    .child(div().flex_shrink_0().child(parallel)),
            )
    }

    fn export_batch(&self, window: &Window, cx: &Context<Self>) {
        let Some((config, _)) = self.batch.shown else {
            return;
        };
        // The export follows the sort, not the current table filter.
        let runs = self.batch.results.clone();
        let name = format!("batch-{}", export::file_name(&config));
        Self::save_csv(&name, window, cx, move |path| {
            fs::write(path, export::batch_csv(&config, &runs))
        });
    }

    /// Cancel while a batch runs, or else run one.
    fn batch_action(&self, theme: &'static Theme, cx: &Context<Self>) -> Stateful<Div> {
        let batch = &self.batch;
        if batch.is_running() {
            let enabled = batch.can_cancel();
            let color = if enabled {
                theme.error
            } else {
                theme.muted_text
            };
            button_base(theme, "batch-cancel", "Cancel batch", enabled)
                .px_2()
                .bg(rgb(color).alpha(0.12))
                .text_color(rgb(color))
                .child(icons::STOP.paint(color))
                .child(if enabled { "Cancel" } else { "Cancelling…" })
                .hint(theme, "Stop the batch and keep completed runs")
                .when(enabled, |button| {
                    button
                        .cursor_pointer()
                        .hover(move |style| style.bg(rgb(color).alpha(0.2)))
                        .active(move |style| style.bg(rgb(color).alpha(0.28)))
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_batch(cx)))
                })
        } else {
            let again = batch.shown == Some((self.config, batch.count));
            let icon = if again { icons::REPLAY } else { icons::PLAY };
            let hint = if batch.shown.is_some() {
                "Start a batch with the current settings, replacing these results"
            } else {
                "Run the current settings across consecutive seeds without changing the board"
            };
            let name = if again {
                "Run batch again"
            } else {
                "Run batch"
            };
            button_base(theme, "batch-run", name, true)
                .px_2()
                .cursor_pointer()
                .bg(rgb(theme.accent))
                .text_color(rgb(theme.on_accent))
                .font_weight(FontWeight::SEMIBOLD)
                .hover(move |style| style.bg(rgb(theme.accent_hover)))
                .active(move |style| style.bg(rgb(theme.accent)))
                .child(icon.paint(theme.on_accent))
                .child(if again { "Run again" } else { "Run batch" })
                .hint(theme, hint)
                .on_click(cx.listener(|this, _, _, cx| this.start_batch(cx)))
        }
    }

    pub(super) fn batch_execution(
        &self,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let batch = &self.batch;
        let running = batch.is_running();
        let bar = div()
            .debug_selector(|| "batch-execution".to_owned())
            .flex()
            .flex_col()
            .gap_1()
            .flex_shrink_0();
        let row = div()
            .flex()
            .items_center()
            .gap_2()
            .child(self.batch_action(theme, cx));
        let Some((config, total)) = batch.shown else {
            return bar.child(
                row.child(
                    div()
                        .ml_auto()
                        .text_xs()
                        .text_color(rgb(theme.muted_text))
                        .child("Ready"),
                ),
            );
        };
        let done = batch.results.len();
        let (status, color) = batch.status(theme, total);
        let percent = done * 100 / total;
        let steps = batch.running.as_ref().map(|run| {
            let unit = match config.solver {
                Solver::Ga => "epochs",
                Solver::MinConflicts => "passes",
            };
            format!("{} {unit}", group_digits(run.steps))
        });
        let progress = div()
            .id("batch-progress")
            .role(Role::ProgressIndicator)
            .aria_label("Batch progress")
            .aria_value(format!("{done} of {total} runs"))
            .text_xs()
            .text_color(rgb(theme.muted_text))
            .whitespace_nowrap()
            .hint(
                theme,
                format!("{status} · {done} of {total} runs complete ({percent}%)"),
            )
            .child(steps.map_or_else(
                || format!("{done}/{total}"),
                |steps| format!("{done} of {total} · {steps}"),
            ));
        let row = if running {
            row.child(progress).child(
                div()
                    .ml_auto()
                    .text_sm()
                    .text_color(rgb(color))
                    .child(format!("{percent}%")),
            )
        } else {
            let marker = if done == total && batch.error.is_none() {
                div().child(icons::CHECK.paint(color))
            } else {
                div().rounded_full().size(px(6.0)).bg(rgb(color))
            };
            let badge = status_badge(status, rgb(color), marker)
                .debug_selector(move || format!("batch-{status}"))
                .text_xs()
                .h(px(22.0))
                .px_1();
            row.child(badge).child(progress).when(done > 0, |row| {
                let name = "Export batch CSV";
                let export = tool_button(theme, "batch-export", name, icons::EXPORT, true, false)
                    .ml_auto()
                    .when(width >= 440.0, |button| button.child("Export CSV"))
                    .hint(
                        theme,
                        "Export all finished runs in sort order, including hidden rows",
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.export_batch(window, cx)));
                row.child(export)
            })
        };
        let from = batch
            .running
            .as_ref()
            .filter(|run| !run.shared.is_cancelled())
            .and_then(|run| run.progress_from);
        bar.child(row)
            .child(progress_track(done, total, from, color, theme))
    }
}
