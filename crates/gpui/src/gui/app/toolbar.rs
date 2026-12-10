//! The row under the stats: export the run as CSV, copy its CLI command, and pick the
//! theme, which the View menu offers too. Notices about an export, a copy, or a typed
//! value a field does not take show briefly under the board.

use std::time::Duration;

use gpui::{ClipboardItem, Context, SharedString, div, prelude::*};

use super::{Dropdown, NQueensApp, Row, driver::Phase, keys};
use crate::gui::{
    export,
    theme::{Theme, ThemeChoice},
    widgets::{button, fit_labels, tip},
};

/// How long a notice stays up.
const NOTICE_DURATION: Duration = Duration::from_secs(6);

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

    pub(super) fn render_toolbar(
        &self,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let can_export = self.can_export();
        let export_tip = if can_export {
            "Save the run's history as a CSV file (⌘E)"
        } else if self.progress.is_some() {
            "Pause or stop the run to export it"
        } else {
            "Run a search to export it"
        };
        let arrow = if self.is_open(Dropdown::Theme) {
            "▴"
        } else {
            "▾"
        };
        let theme_toggle = fit_labels(
            button(
                theme,
                "theme",
                format!("Theme: {} {arrow}", self.theme_choice.label()),
                true,
            )
            .text_sm(),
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
            .w_full()
            .justify_center()
            .flex()
            .items_center()
            .gap_2()
            .child(
                button(theme, "export-csv", "Export CSV", can_export)
                    .text_sm()
                    .tooltip(tip(theme, export_tip))
                    .when(can_export, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| this.export_csv(cx)))
                    }),
            )
            .child(
                button(theme, "copy-cli", "Copy CLI command", true)
                    .text_sm()
                    .tooltip(tip(
                        theme,
                        "Copy a command that runs these settings with the command-line app (⇧⌘C)",
                    ))
                    .on_click(cx.listener(|this, _, _, cx| this.copy_cli_command(cx))),
            )
            .child(theme_picker)
    }
}
