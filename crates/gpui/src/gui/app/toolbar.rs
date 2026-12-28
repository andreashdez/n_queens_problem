//! One row above the board. Only secondary actions change presentation as the
//! board narrows; the playback controls never wrap.

pub(super) mod icons;
mod playback;

use gpui::{
    ClipboardItem, Context, Div, Pixels, PromptLevel, Role, SharedString, Stateful, Task, Window,
    div, prelude::*, px, rgb,
};

use super::{Dropdown, Hinted, NQueensApp, Panel, Row, driver::Phase, keys};
use crate::gui::{
    export, help, link,
    theme::{BoardOptions, BoardTheme, QueenStyle, Theme, ThemeChoice},
    widgets::{beside_segmented, control},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Menu {
    Export,
    Panels,
    Appearance,
    More,
}

#[derive(Clone, Copy)]
pub(super) enum Tool {
    Csv,
    Link,
    CliCommand,
    Controls,
    Charts,
    UserGuide,
    Theme(ThemeChoice),
    Board(BoardTheme),
    Style(QueenStyle),
    Coordinates,
    Guides,
    Badges,
}

impl Menu {
    /// Overflow presents the commands of the three menus and the Help button. The
    /// appearance gallery comes last.
    pub(super) const fn items(self) -> &'static [Tool] {
        const ITEMS: &[Tool] = &[
            Tool::Csv,
            Tool::Link,
            Tool::CliCommand,
            Tool::Controls,
            Tool::Charts,
            Tool::UserGuide,
            Tool::Theme(ThemeChoice::System),
            Tool::Theme(ThemeChoice::Dark),
            Tool::Theme(ThemeChoice::Light),
            Tool::Board(BoardTheme::Walnut),
            Tool::Board(BoardTheme::Sage),
            Tool::Board(BoardTheme::Slate),
            Tool::Board(BoardTheme::Maple),
            Tool::Board(BoardTheme::Graphite),
            Tool::Board(BoardTheme::Midnight),
            Tool::Style(QueenStyle::Classic),
            Tool::Style(QueenStyle::Modern),
            Tool::Style(QueenStyle::Outline),
            Tool::Coordinates,
            Tool::Guides,
            Tool::Badges,
        ];
        let (export, view) = ITEMS.split_at(3);
        let (panels, view) = view.split_at(2);
        let (_, appearance) = view.split_at(1);
        match self {
            Self::Export => export,
            Self::Panels => panels,
            Self::Appearance => appearance,
            Self::More => ITEMS,
        }
    }
}

impl Tool {
    pub(super) fn enabled(self, app: &NQueensApp) -> bool {
        !matches!(self, Self::Csv) || app.can_export()
    }

    pub(super) fn checked(self, app: &NQueensApp) -> bool {
        match self {
            Self::Csv | Self::Link | Self::CliCommand | Self::UserGuide => false,
            Self::Controls => app.shows(Panel::Controls),
            Self::Charts => app.shows(Panel::Charts),
            Self::Theme(theme) => app.theme_choice == theme,
            Self::Board(board) => app.board_theme == board,
            Self::Style(style) => app.board_options.style == style,
            Self::Coordinates => app.board_options.coordinates,
            Self::Guides => app.board_options.guides,
            Self::Badges => app.board_options.badges,
        }
    }

    pub(super) fn pick(
        self,
        app: &mut NQueensApp,
        window: &mut Window,
        cx: &mut Context<NQueensApp>,
    ) {
        match self {
            Self::Csv => app.export_csv(window, cx),
            Self::Link => app.copy_link(cx),
            Self::CliCommand => app.copy_cli_command(cx),
            Self::Controls => app.toggle_panel(Panel::Controls, window, cx),
            Self::Charts => app.toggle_panel(Panel::Charts, window, cx),
            Self::UserGuide => cx.open_url(help::USER_GUIDE),
            Self::Theme(theme) => app.select_theme(theme, cx),
            Self::Board(board) => app.select_board_theme(board, cx),
            Self::Style(style) => app.change_board_options(cx, |o| o.style = style),
            Self::Coordinates => app.change_board_options(cx, |o| o.coordinates = !o.coordinates),
            Self::Guides => app.change_board_options(cx, |o| o.guides = !o.guides),
            Self::Badges => app.change_board_options(cx, |o| o.badges = !o.badges),
        }
    }

    fn row(self, app: &NQueensApp) -> Row {
        let (label, shortcut) = match self {
            Self::Csv => {
                let label = if app.can_export() {
                    "Export CSV…"
                } else if app.progress.is_some() {
                    "Export CSV… · pause or stop the run first"
                } else {
                    "Export CSV… · run a search first"
                };
                (label, Some(app.command_key.pick("⌘E", "Ctrl+E")))
            }
            Self::Link => ("Copy link", None),
            Self::CliCommand => (
                "Copy CLI command",
                Some(app.command_key.pick("⇧⌘C", "Ctrl+Shift+C")),
            ),
            Self::Controls => ("Show Controls", None),
            Self::Charts => ("Show Charts", None),
            Self::UserGuide => ("User guide", Some("F1")),
            Self::Theme(ThemeChoice::System) => ("System", None),
            Self::Theme(ThemeChoice::Dark) => ("Dark", None),
            Self::Theme(ThemeChoice::Light) => ("Light", None),
            Self::Board(board) => (board.label(), None),
            Self::Style(style) => (style.label(), None),
            Self::Coordinates => ("Coordinates", None),
            Self::Guides => ("Row and column guides on hover", None),
            Self::Badges => ("Conflict badges", None),
        };
        Row {
            label: label.into(),
            shortcut,
        }
    }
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
        if let Some(progress) = self.progress.as_deref() {
            Self::save_run_csv(self.config, progress, &self.history, window, cx);
        }
    }

    /// Take a snapshot before opening the dialog: the run can be replaced or deleted
    /// before the background writer starts.
    pub(super) fn save_run_csv(
        config: n_queens_problem::run::RunConfig,
        progress: &n_queens_problem::run::Progress,
        samples: &[n_queens_problem::run::Sample],
        window: &Window,
        cx: &Context<Self>,
    ) {
        let progress = progress.clone();
        let samples = samples.to_vec();
        Self::save_csv(&export::file_name(&config), window, cx, move || {
            export::csv(&config, &progress, &samples)
        });
    }

    /// Asks where to save the CSV that `csv` makes, then writes it in the background.
    /// Returns a message and its detail if that fails.
    #[cfg(not(target_family = "wasm"))]
    fn write_csv(
        name: &str,
        cx: &Context<Self>,
        csv: impl FnOnce() -> String + Send + 'static,
    ) -> Task<Result<(), (&'static str, String)>> {
        let chosen = cx.prompt_for_new_path(&export::export_directory(), Some(name));
        cx.background_spawn(async move {
            match chosen.await {
                Ok(Ok(Some(path))) => std::fs::write(path, csv())
                    .map_err(|error| ("Could not save the CSV", error.to_string())),
                // Cancelled, or the window closed while the dialog was open.
                Ok(Ok(None)) | Err(_) => Ok(()),
                Ok(Err(error)) => Err(("Could not open the save dialog", error.to_string())),
            }
        })
    }

    /// Downloads the CSV that `csv` makes. The browser decides where it goes.
    #[cfg(target_family = "wasm")]
    fn write_csv(
        name: &str,
        _: &Context<Self>,
        csv: impl FnOnce() -> String + Send + 'static,
    ) -> Task<Result<(), (&'static str, String)>> {
        Task::ready(
            crate::web::download_csv(name, &csv())
                .map_err(|error| ("Could not download the CSV", format!("{error:?}"))),
        )
    }

    /// The run and batch exporters share a save dialog, background write and alerts.
    pub(super) fn save_csv(
        name: &str,
        window: &Window,
        cx: &Context<Self>,
        csv: impl FnOnce() -> String + Send + 'static,
    ) {
        let written = Self::write_csv(name, cx, csv);
        cx.spawn_in(window, async move |_, cx| {
            if let Err((message, detail)) = written.await {
                cx.update(|window, cx| {
                    // The alert has one button, so which closed it does not matter.
                    drop(window.prompt(PromptLevel::Critical, message, Some(&detail), &["OK"], cx));
                })
                .ok();
            }
        })
        .detach();
    }

    /// Copies a link that opens the browser app with the current settings.
    pub(super) fn copy_link(&self, cx: &gpui::App) {
        cx.write_to_clipboard(ClipboardItem::new_string(link::to_run(&self.config)));
    }

    /// Copies the command that runs the current settings with the command-line crate.
    pub(super) fn copy_cli_command(&self, cx: &gpui::App) {
        cx.write_to_clipboard(ClipboardItem::new_string(export::cli_command(&self.config)));
    }

    pub(super) fn select_theme(&mut self, choice: ThemeChoice, cx: &mut Context<Self>) {
        self.theme_choice = choice;
        keys::check_view_menu(self);
        self.persist(cx);
        cx.notify();
    }

    pub(super) fn select_board_theme(&mut self, choice: BoardTheme, cx: &mut Context<Self>) {
        self.board_theme = choice;
        keys::check_view_menu(self);
        self.persist(cx);
        cx.notify();
    }

    fn change_board_options(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut BoardOptions),
    ) {
        change(&mut self.board_options);
        self.persist(cx);
        cx.notify();
    }

    pub(super) fn render_bar(
        &self,
        side: Option<Pixels>,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        // Use the board, not the window: the stats stack and inspector take space
        // too. Every density has the same height, so measuring it cannot oscillate.
        let width = side.unwrap_or_default();
        let wide = width >= px(900.0);
        // On a phone, Run is only an icon, so that every button fits.
        let tight = width < px(400.0);
        let open = self.dropdown.and_then(|open| match open.which {
            Dropdown::Tools(menu) => Some(menu),
            _ => None,
        });
        // Keep an open menu anchored and keyboard-accessible across a resize.
        let overflow = width < px(540.0) || open == Some(Menu::More);
        let focus = if self.focus_mode {
            icons::EXIT_FOCUS
        } else {
            icons::FOCUS
        };
        toolbar_row(theme)
            .debug_selector(|| "toolbar".to_owned())
            .child(self.playback_controls(wide, tight, theme, cx))
            .child(div().flex_1())
            .when(!self.focus_mode, |row| {
                if overflow {
                    // Panels is the only way to the settings while the sidebar is folded.
                    let panels = self.is_compact();
                    let menu = open
                        .filter(|menu| !(panels && *menu == Menu::Panels))
                        .unwrap_or(Menu::More);
                    row.when(panels, |row| {
                        row.child(self.tool_menu(Menu::Panels, Menu::Panels, false, theme, cx))
                    })
                    .child(self.tool_menu(menu, Menu::More, false, theme, cx))
                } else {
                    row.child(self.tool_menu(Menu::Export, Menu::Export, true, theme, cx))
                        .child(separator(theme))
                        .child(self.tool_menu(Menu::Panels, Menu::Panels, wide, theme, cx))
                        .child(self.tool_menu(Menu::Appearance, Menu::Appearance, wide, theme, cx))
                        .child(
                            tool_button(theme, "help", "Help", icons::HELP, true, false)
                                .when(wide, |button| button.child("Help"))
                                .hint(theme, "Open the user guide (F1)")
                                .on_click(|_, _, cx| cx.open_url(help::USER_GUIDE)),
                        )
                }
            })
            .child(
                tool_button(
                    theme,
                    "focus-mode",
                    "Focus mode",
                    focus,
                    true,
                    self.focus_mode,
                )
                .aria_toggled(self.focus_mode.into())
                .when(wide, |button| {
                    button.child(if self.focus_mode {
                        "Exit focus"
                    } else {
                        "Focus"
                    })
                })
                .hint(
                    theme,
                    if self.focus_mode {
                        "Exit Focus Mode (F)"
                    } else {
                        "Enter Focus Mode (F)"
                    },
                )
                .on_click(cx.listener(|this, _, window, cx| this.toggle_focus_mode(window, cx))),
            )
    }

    fn tool_menu(
        &self,
        menu: Menu,
        face: Menu,
        labeled: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let (id, icon, label, hint) = match face {
            Menu::Export => (
                "export",
                icons::EXPORT,
                "Export",
                self.command_key.pick(
                    "Export CSV (⌘E), copy a link, or copy CLI command (⇧⌘C)",
                    "Export CSV (Ctrl+E), copy a link, or copy CLI command (Ctrl+Shift+C)",
                ),
            ),
            Menu::Panels => (
                "panels",
                icons::PANELS,
                "Panels",
                "Show or hide Controls and Charts",
            ),
            Menu::Appearance => (
                "appearance",
                icons::APPEARANCE,
                "Appearance",
                "Window theme, board, queens and display options",
            ),
            Menu::More => (
                "more",
                icons::MORE,
                "More",
                "Export, panels, user guide and appearance",
            ),
        };
        let which = Dropdown::Tools(menu);
        let toggle = tool_button(theme, id, label, icon, true, self.is_open(which))
            .when(labeled, |button| button.child(label));
        let rows = menu.items().iter().map(|item| item.row(self));
        self.dropdown(which, toggle, hint, rows, theme, cx)
    }
}

const BUTTON_HEIGHT: f32 = 30.0;
const BAR_PADDING: f32 = 6.0;
pub(super) const TOOLBAR_HEIGHT: f32 = BAR_PADDING + BUTTON_HEIGHT + BAR_PADDING;

pub(super) fn toolbar_row(theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .w_full()
        .p(px(BAR_PADDING))
        .gap(px(3.0))
        .rounded_lg()
        .bg(rgb(theme.panel))
}

pub(super) fn separator(theme: &Theme) -> Div {
    div()
        .w(px(1.0))
        .h(px(18.0))
        .mx_1()
        .bg(rgb(theme.button_hover))
}

/// A toolbar-sized button. `name` is what assistive technology calls it, as most show
/// only an icon.
pub(super) fn button_base(
    theme: &Theme,
    id: &'static str,
    name: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    control(div().id(id), theme, Role::Button, name, enabled)
        .debug_selector(move || id.to_owned())
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap_1()
        .h(px(BUTTON_HEIGHT))
        .rounded_md()
        .text_sm()
        .whitespace_nowrap()
}

/// A button that closes what it stands on: `side` wide, and as tall as its row, which
/// must stretch its items. Pass the row's height for a square, and its text's `color`.
pub(super) fn close_button(
    theme: &'static Theme,
    id: &'static str,
    name: &'static str,
    side: f32,
    color: u32,
) -> Stateful<Div> {
    beside_segmented(button_base(theme, id, name, true))
        .w(px(side))
        .px_0()
        .bg(rgb(theme.button))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(theme.button_hover)))
        .active(move |style| style.bg(rgb(theme.button_active)))
        .child(icons::CLOSE.paint(color))
}

pub(super) fn tool_button(
    theme: &'static Theme,
    id: &'static str,
    name: impl Into<SharedString>,
    icon: icons::Icon,
    enabled: bool,
    active: bool,
) -> Stateful<Div> {
    let color = if !enabled {
        theme.disabled_text
    } else if active {
        theme.changed_text
    } else {
        theme.text
    };
    button_base(theme, id, name, enabled)
        .px(px(7.0))
        .text_color(rgb(color))
        .when(active, |button| button.bg(rgb(theme.accent).alpha(0.14)))
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(move |style| style.bg(rgb(theme.button_hover)))
                .active(move |style| style.bg(rgb(theme.button_active)))
        })
        .child(icon.paint(color))
}
