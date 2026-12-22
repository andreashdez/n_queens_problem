//! The side panel's and the chart panel's tabs, as segmented controls. Clicking a tab
//! gives its strip keyboard focus, and then ← and → move through the tabs that are
//! available, stopping at the ends.

use gpui::{Context, Div, SharedString, Stateful, div, prelude::*, px, rgb};

use super::{
    ChartTab, NQueensApp, SideTab,
    keys::actions::{NextTab, PreviousTab},
};
use crate::gui::{
    theme::Theme,
    widgets::{segmented, tab_segment, tip},
};

impl SideTab {
    const ALL: [Self; 3] = [Self::Settings, Self::History, Self::Batch];
}

impl ChartTab {
    const ALL: [Self; 2] = [Self::Run, Self::Compare];
}

/// The tab `step` places from `current` in `all`, skipping the ones `available`
/// rejects and stopping at the ends; `None` when there is none to move to.
pub(super) fn stepped<T: Copy + PartialEq>(
    all: &[T],
    current: T,
    step: isize,
    available: impl Fn(T) -> bool,
) -> Option<T> {
    let index = all.iter().position(|tab| *tab == current)?;
    let mut next = index;
    loop {
        next = next
            .checked_add_signed(step)
            .filter(|next| *next < all.len())?;
        if available(all[next]) {
            return Some(all[next]);
        }
    }
}

impl NQueensApp {
    pub(super) fn show_side_tab(&mut self, tab: SideTab, cx: &mut Context<Self>) {
        self.side_tab = tab;
        cx.notify();
    }

    pub(super) fn show_chart_tab(&mut self, tab: ChartTab, cx: &mut Context<Self>) {
        if self.chart_tab != tab {
            self.return_to_latest();
            self.chart_tab = tab;
            self.chart_span = None;
            cx.notify();
        }
    }

    fn step_side_tab(&mut self, step: isize, cx: &mut Context<Self>) {
        if let Some(tab) = stepped(&SideTab::ALL, self.side_tab, step, |_| true) {
            self.show_side_tab(tab, cx);
        }
    }

    /// The chart tab on screen: Progress while no pair of runs is picked to compare.
    fn shown_chart_tab(&self) -> ChartTab {
        if self.runs.pair().is_some() {
            self.chart_tab
        } else {
            ChartTab::Run
        }
    }

    fn step_chart_tab(&mut self, step: isize, cx: &mut Context<Self>) {
        let can_compare = self.runs.pair().is_some();
        let available = |tab| tab != ChartTab::Compare || can_compare;
        if let Some(tab) = stepped(&ChartTab::ALL, self.shown_chart_tab(), step, available) {
            self.show_chart_tab(tab, cx);
        }
    }

    /// Settings, History, and Batch.
    pub(super) fn render_side_tabs(
        &self,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let segments = SideTab::ALL.map(|tab| {
            let label: SharedString = match tab {
                SideTab::Settings => "Settings".into(),
                SideTab::History if self.runs.is_empty() => "History".into(),
                SideTab::History => format!("History ({})", self.runs.len()).into(),
                SideTab::Batch => "Batch".into(),
            };
            tab_segment(
                theme,
                ("side-tab", tab as usize),
                label,
                tab == self.side_tab,
                true,
            )
            .when(
                tab == SideTab::Batch && self.batch.is_running(),
                |segment| {
                    // Use the existing right padding so starting a batch never moves a tab.
                    let color = if self.side_tab == SideTab::Batch {
                        theme.on_accent
                    } else {
                        theme.running
                    };
                    segment
                        .relative()
                        .tooltip(tip(theme, "Batch running"))
                        .child(
                            div()
                                .debug_selector(|| "batch-running".to_owned())
                                .absolute()
                                .top(px(3.0))
                                .right(px(1.0))
                                .size(px(5.0))
                                .rounded_full()
                                .bg(rgb(color)),
                        )
                },
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.show_side_tab(tab, cx);
                this.side_tabs_focus.focus(window, cx);
            }))
        });
        segmented(
            theme,
            "side-tabs",
            "Controls",
            &self.side_tabs_focus,
            segments,
        )
        .debug_selector(|| "side-tabs".to_owned())
        .on_action(cx.listener(|this, _: &PreviousTab, _, cx| this.step_side_tab(-1, cx)))
        .on_action(cx.listener(|this, _: &NextTab, _, cx| this.step_side_tab(1, cx)))
    }

    /// Progress, and Compare A/B once two runs are picked in the history.
    pub(super) fn render_chart_tabs(
        &self,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let can_compare = self.runs.pair().is_some();
        let shown = self.shown_chart_tab();
        let segments = ChartTab::ALL.map(|tab| {
            let (label, tip_text, enabled) = match tab {
                ChartTab::Run => ("Progress", "Chart the run on the board", true),
                ChartTab::Compare if can_compare => {
                    ("Compare A/B", "Chart runs A and B together", true)
                }
                ChartTab::Compare => (
                    "Compare A/B",
                    "Pick runs A and B in the History tab to compare them",
                    false,
                ),
            };
            tab_segment(
                theme,
                ("chart-tab", tab as usize),
                label,
                tab == shown,
                enabled,
            )
            .tooltip(tip(theme, tip_text))
            .when(enabled, |segment| {
                segment.on_click(cx.listener(move |this, _, window, cx| {
                    this.show_chart_tab(tab, cx);
                    this.chart_tabs_focus.focus(window, cx);
                }))
            })
        });
        segmented(
            theme,
            "chart-tabs",
            "Charts",
            &self.chart_tabs_focus,
            segments,
        )
        .on_action(cx.listener(|this, _: &PreviousTab, _, cx| this.step_chart_tab(-1, cx)))
        .on_action(cx.listener(|this, _: &NextTab, _, cx| this.step_chart_tab(1, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_skip_unavailable_tabs_and_stop_at_the_ends() {
        let all = [1, 2, 3, 4];
        let odd = |tab: i32| tab % 2 == 1;
        assert_eq!(stepped(&all, 1, 1, |_| true), Some(2));
        assert_eq!(stepped(&all, 1, 1, odd), Some(3), "skips 2");
        assert_eq!(stepped(&all, 3, 1, odd), None, "4 is not available");
        assert_eq!(stepped(&all, 4, 1, |_| true), None);
        assert_eq!(stepped(&all, 1, -1, |_| true), None);
    }
}
