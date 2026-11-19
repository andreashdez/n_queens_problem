//! Small building blocks shared by the window's panels, and value formatting.

use std::{fmt::Display, time::Duration};

use gpui::{Div, ElementId, Rgba, SharedString, Stateful, div, prelude::*, px, rgb};

use super::theme;

/// A button. A disabled one is dimmed and ignores the pointer; give it no click handler.
pub fn button(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    let button = div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_md()
        .bg(rgb(theme::BUTTON))
        .child(text.into());
    if enabled {
        button
            .hover(|style| style.bg(rgb(theme::BUTTON_HOVER)))
            .active(|style| style.bg(rgb(theme::BUTTON_ACTIVE)))
            .cursor_pointer()
    } else {
        button.text_color(rgb(theme::DISABLED_TEXT))
    }
}

/// Highlights a button as the selected option or the main action.
pub fn accent(button: Stateful<Div>) -> Stateful<Div> {
    button
        .bg(rgb(theme::ACCENT))
        .hover(|style| style.bg(rgb(theme::ACCENT_HOVER)))
}

/// A small `−` / `+` button for a stepper.
pub fn step_button(id: impl Into<ElementId>, text: &'static str, enabled: bool) -> Stateful<Div> {
    button(id, text, enabled).px_2().py_0()
}

pub fn label(text: &'static str) -> Div {
    div()
        .text_sm()
        .text_color(rgb(theme::MUTED_TEXT))
        .child(text)
}

/// A named value in the stats row.
pub fn stat(name: &'static str, value: impl Into<SharedString>, color: Option<Rgba>) -> Div {
    div()
        .w(px(112.0))
        .flex()
        .flex_col()
        .items_center()
        .px_2()
        .py_1()
        .rounded_md()
        .bg(rgb(theme::PANEL))
        .child(
            div()
                .text_xs()
                .text_color(rgb(theme::MUTED_TEXT))
                .child(name),
        )
        .child(
            div()
                .text_color(color.unwrap_or_else(|| rgb(theme::TEXT)))
                .child(value.into()),
        )
}

/// Formats a count with thin-space thousands separators, such as `5 000`.
pub fn group_digits(value: impl Display) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() * 2);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('\u{2009}');
        }
        grouped.push(digit);
    }
    grouped
}

pub fn format_elapsed(elapsed: Duration) -> String {
    if elapsed < Duration::from_secs(1) {
        format!("{} ms", elapsed.as_millis())
    } else {
        format!("{:.2} s", elapsed.as_secs_f64())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_digits_separates_thousands() {
        assert_eq!(group_digits(0), "0");
        assert_eq!(group_digits(999), "999");
        assert_eq!(group_digits(1_000), "1\u{2009}000");
        assert_eq!(group_digits(5_000_usize), "5\u{2009}000");
        assert_eq!(group_digits(1_234_567), "1\u{2009}234\u{2009}567");
    }

    #[test]
    fn format_elapsed_switches_to_seconds_at_one_second() {
        assert_eq!(format_elapsed(Duration::from_millis(27)), "27 ms");
        assert_eq!(format_elapsed(Duration::from_millis(1_234)), "1.23 s");
    }
}
