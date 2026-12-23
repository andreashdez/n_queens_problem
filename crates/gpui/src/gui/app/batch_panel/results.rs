//! Summary and rows share a scroll area. Only the table headings stick, so a
//! short window can still scroll past the entire distribution to the last run.

use gpui::{Context, Div, FontWeight, Role, canvas, div, prelude::*, px, rgb};

use super::{BatchRun, NQueensApp, Theme};
use crate::gui::{
    app::{
        keys::actions::{NextTab, PreviousTab},
        tabs::stepped,
        toolbar::icons,
    },
    hints::Hinted,
    widgets::{control, group_digits, scroll_indicator, scroll_to_focus, segmented, tab_segment},
};

/// The table headings, which cover the top of the rows while they stick.
const HEADER: f32 = 36.0 + 24.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Filter {
    All,
    Solved,
    Unsolved,
    // Keep the clicked endpoints even if a later report changes the bins.
    Range(u32, u32),
}

impl Filter {
    const OPTIONS: [Self; 3] = [Self::All, Self::Solved, Self::Unsolved];

    fn includes(self, run: &BatchRun) -> bool {
        match self {
            Self::All => true,
            Self::Solved => run.solved(),
            Self::Unsolved => !run.solved(),
            Self::Range(first, last) => run.solved() && (first..=last).contains(&run.iteration),
        }
    }
}

impl NQueensApp {
    pub(super) fn filter_batch(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.batch.filter = filter;
        // Item zero holds the summary and any failure message.
        self.batch.scroll.scroll_to_top_of_item(1);
        cx.notify();
    }

    fn step_filter(&mut self, step: isize, cx: &mut Context<Self>) {
        if let Some(filter) = stepped(&Filter::OPTIONS, self.batch.filter, step, |_| true) {
            self.filter_batch(filter, cx);
        }
    }

    fn batch_filters(&self, theme: &'static Theme, cx: &Context<Self>) -> Div {
        let current = self.batch.filter;
        let choices = Filter::OPTIONS
            .into_iter()
            .zip(["All", "Solved", "Unsolved"])
            .map(|(filter, name)| {
                tab_segment(theme, name, name, filter == current, true)
                    .debug_selector(move || format!("batch-filter-{name}"))
                    .px_2()
                    .text_xs()
                    .whitespace_nowrap()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.filter_batch(filter, cx);
                        this.batch_filter_focus.focus(window, cx);
                    }))
            });
        let focus = &self.batch_filter_focus;
        let filters = segmented(theme, "batch-filters", "Show runs", focus, choices)
            .flex_shrink_0()
            .on_action(cx.listener(|this, _: &PreviousTab, _, cx| this.step_filter(-1, cx)))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| this.step_filter(1, cx)));
        div()
            .flex()
            .items_center()
            .gap_1()
            .h(px(36.0))
            .text_xs()
            .map(|row| match current {
                Filter::Range(first, last) => {
                    let range = if first == last {
                        group_digits(first)
                    } else {
                        format!("{}–{}", group_digits(first), group_digits(last))
                    };
                    let chip = div().id("batch-range");
                    let name = format!("Clear the filter for {range} steps");
                    row.child(
                        control(chip, theme, Role::Button, name, true)
                            .debug_selector(|| "batch-range".to_owned())
                            .min_w(px(0.0))
                            .flex()
                            .items_center()
                            .gap_1()
                            .rounded_md()
                            .px_1()
                            .py_1()
                            .bg(rgb(theme.accent).alpha(0.12))
                            .text_color(rgb(theme.changed_text))
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(theme.accent).alpha(0.22)))
                            .hint(
                                theme,
                                format!("Solved in {range} steps · Click to clear the filter"),
                            )
                            .on_click(
                                cx.listener(|this, _, _, cx| this.filter_batch(Filter::All, cx)),
                            )
                            .child(div().truncate().child(range))
                            .child(icons::CLOSE.paint(theme.changed_text)),
                    )
                }
                _ => row.child(div().font_weight(FontWeight::SEMIBOLD).child("Results")),
            })
            .child(filters.ml_auto())
    }

    fn batch_table(&self, width: f32, theme: &'static Theme, cx: &Context<Self>) -> Div {
        let heading = div()
            // It sticks to the top, so it needs none of the room the rows leave for it.
            .on_action(scroll_to_focus(self.batch.scroll.clone(), px(0.0)))
            .size_full()
            .bg(rgb(theme.panel))
            .block_mouse_except_scroll()
            .child(self.batch_filters(theme, cx))
            .child(self.batch_headings(width, theme, cx));
        let mut rows = self
            .batch
            .results
            .iter()
            .filter(|run| self.batch.filter.includes(run))
            .peekable();
        div()
            .relative()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .pt(px(HEADER))
            .when(rows.peek().is_none(), |table| {
                table.child(
                    div()
                        .debug_selector(|| "batch-no-matches".to_owned())
                        .h(px(32.0))
                        .text_xs()
                        .text_center()
                        .pt_2()
                        .text_color(rgb(theme.muted_text))
                        .child("No matching runs · Choose All to reset"),
                )
            })
            // Up to 100 rows come last in the Tab order, after the charts.
            .child(
                div()
                    .tab_group()
                    .tab_index(1)
                    .tab_stop(false)
                    .flex()
                    .flex_col()
                    .children(rows.map(|run| self.batch_row(run, width, theme, cx))),
            )
            // Prepaint the header last, at the scroll clip's top once it reaches
            // it. The buttons and their hit targets move together in this frame.
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let mut header = heading.into_any_element();
                        let mut origin = bounds.origin;
                        origin.y = origin.y.max(window.content_mask().bounds.top());
                        header.prepaint_as_root(origin, bounds.size.into(), window, cx);
                        header
                    },
                    |_, mut header, window, cx| header.paint(window, cx),
                )
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(HEADER)),
            )
    }

    pub(in crate::gui::app) fn render_batch(
        &self,
        panel: Div,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let batch = &self.batch;
        let summary = div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_shrink_0()
            .pt_1()
            .when_some(batch.error.clone(), |section, error| {
                section.child(div().text_sm().text_color(rgb(theme.error)).child(error))
            });
        let summary = if batch.shown.is_some() {
            summary.child(self.batch_summary(width, theme, cx))
        } else {
            summary.border_t_1().border_color(rgb(theme.button)).mt(px(10.0))
                .child(div().flex().items_center().gap_2().py_1().text_sm()
                    .child(icons::BATCH.paint(theme.changed_text))
                    .child("Compare consecutive seeds"))
                .child(div().text_xs().text_color(rgb(theme.muted_text))
                    .child("See how often and how quickly these settings solve the board. You can keep using the board during a batch."))
        };
        let body = div()
            .id("batch-scroll")
            .track_scroll(&batch.scroll)
            .on_action(scroll_to_focus(batch.scroll.clone(), px(HEADER)))
            .overflow_y_scroll()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .child(summary)
            .when(!batch.results.is_empty(), |body| {
                body.child(self.batch_table(width, theme, cx))
            });
        panel
            .child(self.batch_setup(theme, cx))
            .child(self.batch_execution(width, theme, cx))
            .child(
                div()
                    .relative()
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .child(body)
                    .child(scroll_indicator(batch.scroll.clone(), theme)),
            )
    }
}
