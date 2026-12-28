//! Row actions use the saved entry, even when a different run owns the board.

use gpui::{ClipboardItem, Context, PromptLevel, Window};

use super::{NQueensApp, Row};
use crate::gui::{app::ChartTab, export, history::Entry, link};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::gui::app) enum HistoryAction {
    Show,
    Rerun,
    Seed,
    Link,
    Command,
    Csv,
    Delete,
}

impl HistoryAction {
    pub(in crate::gui::app) const ALL: [Self; 7] = [
        Self::Show,
        Self::Rerun,
        Self::Seed,
        Self::Link,
        Self::Command,
        Self::Csv,
        Self::Delete,
    ];

    pub(super) fn row(self) -> Row {
        let label = match self {
            Self::Show => "Show on board",
            Self::Rerun => "Rerun",
            Self::Seed => "Copy seed",
            Self::Link => "Copy link",
            Self::Command => "Copy CLI command",
            Self::Csv => "Export CSV…",
            Self::Delete => "Delete this run…",
        };
        Row {
            label: label.into(),
            shortcut: None,
        }
    }

    pub(in crate::gui::app) const fn enabled(self, app: &NQueensApp, entry: &Entry) -> bool {
        match self {
            Self::Show | Self::Rerun => app.is_idle(),
            Self::Csv => !entry.samples.is_empty(),
            _ => true,
        }
    }

    pub(in crate::gui::app) fn pick(
        self,
        id: u32,
        app: &mut NQueensApp,
        window: &mut Window,
        cx: &mut Context<NQueensApp>,
    ) {
        let Some(entry) = app.runs.get(id) else {
            return;
        };
        match self {
            Self::Show => app.show_entry(id, cx),
            Self::Rerun => app.rerun(id, cx),
            Self::Seed => {
                cx.write_to_clipboard(ClipboardItem::new_string(entry.config.seed.to_string()));
            }
            Self::Link => {
                cx.write_to_clipboard(ClipboardItem::new_string(link::to_run(&entry.config)));
            }
            Self::Command => cx.write_to_clipboard(ClipboardItem::new_string(export::cli_command(
                &entry.config,
            ))),
            Self::Csv => {
                NQueensApp::save_run_csv(entry.config, &entry.progress, &entry.samples, window, cx);
            }
            Self::Delete => app.confirm_history_removal(Some(id), window, cx),
        }
    }
}

impl NQueensApp {
    pub(in crate::gui::app) fn confirm_history_removal(
        &self,
        id: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A live search can finish while the native confirmation is open.
        let (ids, question, action) = id.map_or_else(
            || {
                (
                    self.runs.entries().map(|entry| entry.id).collect(),
                    "Clear all saved runs?".to_owned(),
                    "Clear history",
                )
            },
            |id| {
                (
                    vec![id],
                    format!("Delete run #{id} from History?"),
                    "Delete",
                )
            },
        );
        let confirmation = window.prompt(
            PromptLevel::Warning,
            &question,
            Some("The board will stay as it is. This cannot be undone."),
            &["Cancel", action],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if confirmation.await == Ok(1) {
                this.update(cx, |app, cx| {
                    app.runs.remove(&ids);
                    if app.shown_entry.is_some_and(|shown| ids.contains(&shown)) {
                        app.shown_entry = None;
                    }
                    if app.chart_tab == ChartTab::Compare && app.runs.pair().is_none() {
                        app.chart_tab = ChartTab::Run;
                        app.chart_span = None;
                        app.chart_hover = None;
                        app.chart_drag = None;
                    }
                    app.write_history();
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }
}
