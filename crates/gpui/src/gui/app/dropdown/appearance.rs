//! Appearance and the tail of More share one gallery. Keep the dropdown's item
//! indices in reading order for both pointer and keyboard input.

use gpui::{AnyElement, Div, FontWeight, SharedString, Stateful, div, prelude::*, px, rgb};

use super::{Arrow, Dropdown, Menu, NQueensApp, Tool, icons};
use crate::gui::{
    board::queen_preview,
    theme::{BoardColors, BoardTheme, QueenStyle, Theme, ThemeChoice},
};

const COLUMNS: usize = ThemeChoice::ALL.len();
const GRID_LEN: usize = COLUMNS + BoardTheme::ALL.len() + QueenStyle::ALL.len();

pub(super) const fn start(which: Dropdown) -> Option<usize> {
    match which {
        Dropdown::Tools(Menu::Appearance) => Some(0),
        Dropdown::Tools(Menu::More) => {
            Some(Menu::More.items().len() - Menu::Appearance.items().len())
        }
        _ => None,
    }
}

/// Stay in the same column between the window, board and queen selectors. The
/// commands above and switches below are full-width, ordinary dropdown rows.
pub(super) fn neighbor(which: Dropdown, index: usize, arrow: Arrow) -> Option<usize> {
    if let Some(first) = start(which) {
        let end = first + GRID_LEN;
        if (first..end).contains(&index) {
            let column = (index - first) % COLUMNS;
            return match arrow {
                Arrow::Up if index < first + COLUMNS => first.checked_sub(1),
                Arrow::Up => Some(index - COLUMNS),
                Arrow::Down => Some((index + COLUMNS).min(end)),
                Arrow::Left => (column > 0).then(|| index - 1),
                Arrow::Right => (column + 1 < COLUMNS).then_some(index + 1),
            };
        }
        if index == end && matches!(arrow, Arrow::Up) {
            return Some(end - COLUMNS);
        }
    }
    match arrow {
        Arrow::Up => index.checked_sub(1),
        Arrow::Down => Some(index + 1),
        Arrow::Left | Arrow::Right => None,
    }
}

pub(super) fn layout(
    list: Stateful<Div>,
    first: usize,
    mut items: impl Iterator<Item = AnyElement>,
    theme: &Theme,
) -> Stateful<Div> {
    let heading = |label: &'static str| {
        div()
            .flex()
            .items_center()
            .h(px(23.0))
            .px_1()
            .gap_2()
            .text_size(px(11.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(theme.muted_text))
            .child(label)
            .child(div().flex_1().h(px(1.0)).bg(rgb(theme.button)))
    };
    let list = list.w(px(394.0)).p_2().children(items.by_ref().take(first));
    let mut line = || div().flex().gap_1().children(items.by_ref().take(COLUMNS));
    list.child(heading("WINDOW THEME"))
        .child(line())
        .child(heading("BOARD THEME"))
        .child(line())
        .child(line().mt_1())
        .child(heading("QUEEN STYLE"))
        .child(line())
        .child(heading("DISPLAY"))
        .children(items)
}

pub(super) fn control(
    item: Stateful<Div>,
    app: &NQueensApp,
    tool: Tool,
    label: SharedString,
    highlighted: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let checked = tool.checked(app);
    let item = item
        .flex()
        .items_center()
        .rounded_md()
        .border_1()
        .border_color(rgb(theme.panel));
    if matches!(tool, Tool::Coordinates | Tool::Guides | Tool::Badges) {
        return item
            .h(px(26.0))
            .px_2()
            .when(highlighted, |item| {
                item.bg(rgb(theme.accent).alpha(0.14))
                    .border_color(rgb(theme.accent))
            })
            .child(div().flex_1().child(label))
            .child(switch(checked, theme));
    }

    let item = item
        .flex_1()
        .justify_center()
        .text_xs()
        .line_height(px(16.0))
        .bg(rgb(theme.background))
        .when(checked, |item| {
            item.bg(rgb(theme.accent).alpha(0.14))
                .border_color(rgb(theme.accent))
                .text_color(rgb(theme.changed_text))
                .font_weight(FontWeight::SEMIBOLD)
        })
        .when(highlighted, |item| {
            item.bg(rgb(theme.accent)).text_color(rgb(theme.on_accent))
        });
    let item = match tool {
        Tool::Board(board) => item
            .flex_col()
            .h(px(76.0))
            .child(miniature(board.colors(), app.board_options.style)),
        Tool::Style(style) => {
            let colors = app.board_theme.colors();
            item.h(px(34.0)).gap_1().child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_sm()
                    .size(px(26.0))
                    .bg(rgb(colors.light))
                    .child(queen_preview(style, colors)),
            )
        }
        _ => item.h(px(26.0)),
    };
    item.child(
        div()
            .flex()
            .gap_1()
            .when(checked, |text| {
                text.child(icons::CHECK.paint(if highlighted {
                    theme.on_accent
                } else {
                    theme.changed_text
                }))
            })
            .child(label),
    )
}

fn miniature(colors: BoardColors, style: QueenStyle) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded_sm()
        .bg(rgb(colors.frame))
        .p(px(2.0))
        .children([1, 3].into_iter().enumerate().map(|(row, queen)| {
            div().flex().children((0..4).map(|col| {
                let color = if (row + col).is_multiple_of(2) {
                    colors.light
                } else {
                    colors.dark
                };
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(26.0))
                    .bg(rgb(color))
                    .when(col == queen, |cell| {
                        cell.child(queen_preview(style, colors))
                    })
            }))
        }))
}

fn switch(on: bool, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .when(on, gpui::Styled::justify_end)
        .w(px(32.0))
        .h(px(18.0))
        .px(px(2.0))
        .rounded_full()
        .bg(rgb(if on { theme.accent } else { theme.muted_text }))
        .child(div().size(px(14.0)).rounded_full().bg(rgb(theme.on_accent)))
}
