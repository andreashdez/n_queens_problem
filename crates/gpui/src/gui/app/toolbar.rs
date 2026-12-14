//! The row under the stats: the export menu, to save the run as CSV or copy its CLI
//! command, and the theme picker, which the View menu offers too. Notices about an
//! export, a copy, or a typed value a field does not take show briefly under the board.

use std::time::Duration;

use gpui::{ClipboardItem, Context, SharedString, div, prelude::*};

use super::{Dropdown, NQueensApp, Row, driver::Phase, keys};
use crate::gui::{
    export,
    theme::{Theme, ThemeChoice},
    widgets::{compact_button, fit_labels},
};

/// How long a notice stays up.
const NOTICE_DURATION: Duration = Duration::from_secs(6);

/// A row of the export menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExportItem {
    Csv,
    CliCommand,
}

impl ExportItem {
    pub(super) const ALL: [Self; 2] = [Self::Csv, Self::CliCommand];
}

impl NQueensApp {
    /// Whether the run on the board can be exported: one has samples, and no driver
    /// is changing it.
    pub(super) fn can_export(&self) -> bool {
        !matches!(self.phase, Phase::Driving { .. })
            && self.progress.is_some()
            && !self.history.is_empty()
    }

    /// Asks where to save the run on the board, then writes its CSV in the background.
    pub(super) fn export_csv(&self, cx: &Context<Self>) {
        if !self.can_export() {
            return;
        }
        // The CSV is written on a worker thread, which cannot share the app's `Rc`.
        let Some(progress) = self.progress.as_deref().cloned() else {
            return;
        };
        let config = self.config;
        let samples = self.history.to_vec();
        let chosen = cx.prompt_for_new_path(
            &export::export_directory(),
            Some(&export::file_name(&config)),
        );
        cx.spawn(async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(path))) => path,
                // Cancelled, or the window closed while the dialog was open.
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(error)) => {
                    this.update(cx, |app, cx| {
                        app.show_notice(
                            format!("Could not open the save dialog: {error}"),
                            true,
                            cx,
                        );
                    })
                    .ok();
                    return;
                }
            };
            let written = cx
                .background_executor()
                .spawn(async move {
                    export::write_csv(&path, &config, &progress, &samples).map(|()| path)
                })
                .await;
            this.update(cx, |app, cx| match written {
                Ok(path) => {
                    let name = path.file_name().map_or_else(
                        || path.display().to_string(),
                        |name| name.to_string_lossy().into_owned(),
                    );
                    app.show_notice(format!("Saved {name}"), false, cx);
                }
                Err(error) => app.show_notice(format!("Could not save the CSV: {error}"), true, cx),
            })
            .ok();
        })
        .detach();
    }

    /// Copies the command that runs the current settings with the command-line crate.
    pub(super) fn copy_cli_command(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(export::cli_command(&self.config)));
        self.show_notice(
            "Copied. Run it in a checkout of this project.".to_owned(),
            false,
            cx,
        );
    }

    pub(super) fn select_theme(&mut self, choice: ThemeChoice, cx: &mut Context<Self>) {
        self.theme_choice = choice;
        keys::check_theme(choice);
        self.persist(cx);
        cx.notify();
    }

    /// Shows a notice for a few seconds; an error shows in the error color.
    pub(super) fn show_notice(&mut self, text: String, error: bool, cx: &mut Context<Self>) {
        self.notice = Some((SharedString::from(text), error));
        // Replacing the task cancels the timer of an earlier notice.
        self.notice_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NOTICE_DURATION).await;
            this.update(cx, |app, cx| {
                app.notice = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Export and Theme in a row, or `stacked` in a column at the stats stack's foot.
    pub(super) fn render_toolbar(
        &self,
        stacked: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let export_arrow = if self.is_open(Dropdown::Export) {
            "▴"
        } else {
            "▾"
        };
        // Centered, for when the stats stack stretches it.
        let export_toggle = compact_button(theme, "export", format!("Export {export_arrow}"), true)
            .flex()
            .justify_center();
        // A dimmed Export CSV says why, since the list's rows have no tooltips.
        let csv_label = if self.can_export() {
            "Export CSV…"
        } else if self.progress.is_some() {
            "Export CSV… · pause or stop the run first"
        } else {
            "Export CSV… · run a search first"
        };
        let export_rows = ExportItem::ALL.iter().map(|item| match item {
            ExportItem::Csv => Row {
                label: csv_label.into(),
                shortcut: Some("⌘E"),
            },
            ExportItem::CliCommand => Row {
                label: "Copy CLI command".into(),
                shortcut: Some("⇧⌘C"),
            },
        });
        let export_menu = self.dropdown(
            Dropdown::Export,
            export_toggle,
            "Save the run's history as CSV, or copy a command that runs these settings with \
             the command-line app",
            export_rows,
            theme,
            cx,
        );

        let arrow = if self.is_open(Dropdown::Theme) {
            "▴"
        } else {
            "▾"
        };
        let theme_toggle = fit_labels(
            compact_button(
                theme,
                "theme",
                format!("Theme: {} {arrow}", self.theme_choice.label()),
                true,
            ),
            &["Theme: System ▾", "Theme: Dark ▾", "Theme: Light ▾"],
        );
        let theme_rows = ThemeChoice::ALL.iter().map(|choice| Row {
            label: match choice {
                ThemeChoice::System => "Match the system's appearance",
                ThemeChoice::Dark => "Dark",
                ThemeChoice::Light => "Light",
            }
            .into(),
            shortcut: None,
        });
        let theme_picker = self.dropdown(
            Dropdown::Theme,
            theme_toggle,
            "Light or dark colors, or the system's appearance; also in the View menu",
            theme_rows,
            theme,
            cx,
        );

        div()
            .flex()
            .gap_2()
            .map(|toolbar| {
                if stacked {
                    toolbar.flex_col()
                } else {
                    toolbar.w_full().justify_center().items_center()
                }
            })
            .child(export_menu)
            .child(theme_picker)
    }
}
