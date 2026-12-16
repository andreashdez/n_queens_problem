//! Export controls and the board and window theme pickers above the board.
//! A CSV that cannot be saved is reported in an alert.

use std::{io, path::Path};

use gpui::{ClipboardItem, Context, Div, PromptLevel, Window, div, prelude::*, px, rgb};

use super::{Dropdown, NQueensApp, Row, driver::Phase, keys};
use crate::gui::{
    export,
    theme::{BoardTheme, Theme, ThemeChoice},
    widgets::{compact_button, fit_labels},
};

/// A row of the export menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExportItem {
    Csv,
    CliCommand,
}

impl ExportItem {
    pub(super) const ALL: [Self; 2] = [Self::Csv, Self::CliCommand];
}

/// A preview of the actual square colors in the toolbar and the palette list.
pub(super) fn board_swatch(choice: BoardTheme) -> Div {
    let colors = choice.colors();
    let square = |color| div().size(px(7.0)).bg(rgb(color));
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .child(square(colors.light))
                .child(square(colors.dark)),
        )
        .child(
            div()
                .flex()
                .child(square(colors.dark))
                .child(square(colors.light)),
        )
}

impl NQueensApp {
    /// Whether the run on the board can be exported: one has samples, and no driver
    /// is changing it.
    pub(super) fn can_export(&self) -> bool {
        !matches!(self.phase, Phase::Driving { .. })
            && self.progress.is_some()
            && !self.history.is_empty()
    }

    /// Asks where to save the run on the board, then writes its CSV in the background,
    /// with an alert if the dialog or the write fails.
    pub(super) fn export_csv(&self, window: &Window, cx: &Context<Self>) {
        if !self.can_export() {
            return;
        }
        // The CSV is written on a worker thread, which cannot share the app's `Rc`.
        let Some(progress) = self.progress.as_deref().cloned() else {
            return;
        };
        let config = self.config;
        let samples = self.history.to_vec();
        Self::save_csv(&export::file_name(&config), window, cx, move |path| {
            export::write_csv(path, &config, &progress, &samples)
        });
    }

    /// The run and batch exporters share a save dialog, background write and alerts.
    pub(super) fn save_csv(
        name: &str,
        window: &Window,
        cx: &Context<Self>,
        write: impl FnOnce(&Path) -> io::Result<()> + Send + 'static,
    ) {
        let chosen = cx.prompt_for_new_path(&export::export_directory(), Some(name));
        cx.spawn_in(window, async move |_, cx| {
            let failure = match chosen.await {
                Ok(Ok(Some(path))) => cx
                    .background_executor()
                    .spawn(async move { write(&path) })
                    .await
                    .err()
                    .map(|error| ("Could not save the CSV", error.to_string())),
                // Cancelled, or the window closed while the dialog was open.
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(error)) => Some(("Could not open the save dialog", error.to_string())),
            };
            if let Some((message, detail)) = failure {
                cx.update(|window, cx| {
                    // The alert has one button, so which closed it does not matter.
                    drop(window.prompt(PromptLevel::Critical, message, Some(&detail), &["OK"], cx));
                })
                .ok();
            }
        })
        .detach();
    }

    /// Copies the command that runs the current settings with the command-line crate.
    pub(super) fn copy_cli_command(&self, cx: &gpui::App) {
        cx.write_to_clipboard(ClipboardItem::new_string(export::cli_command(&self.config)));
    }

    pub(super) fn select_theme(&mut self, choice: ThemeChoice, cx: &mut Context<Self>) {
        self.theme_choice = choice;
        keys::check_appearance(choice, self.board_theme);
        self.persist(cx);
        cx.notify();
    }

    pub(super) fn select_board_theme(&mut self, choice: BoardTheme, cx: &mut Context<Self>) {
        self.board_theme = choice;
        keys::check_appearance(self.theme_choice, choice);
        self.persist(cx);
        cx.notify();
    }

    fn board_picker(&self, theme: &'static Theme, cx: &Context<Self>) -> impl IntoElement {
        let arrow = if self.is_open(Dropdown::BoardTheme) {
            "▴"
        } else {
            "▾"
        };
        let toggle = compact_button(theme, "board-theme", "", true)
            .debug_selector(|| "board-theme".to_owned())
            .flex()
            .items_center()
            .child(board_swatch(self.board_theme))
            .child(div().ml_1().child(arrow));
        let rows = BoardTheme::ALL.map(|choice| Row {
            label: choice.label().into(),
            shortcut: None,
        });
        self.dropdown(
            Dropdown::BoardTheme,
            toggle,
            format!("Board colors · {}", self.board_theme.label()),
            rows,
            theme,
            cx,
        )
    }

    /// Export, board palette, and window appearance.
    pub(super) fn render_toolbar(
        &self,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let export_arrow = if self.is_open(Dropdown::Export) {
            "▴"
        } else {
            "▾"
        };
        let export_toggle = compact_button(theme, "export", format!("Export {export_arrow}"), true);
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
            .items_center()
            .gap(px(6.0))
            .child(export_menu)
            .child(self.board_picker(theme, cx))
            .child(theme_picker)
    }
}
