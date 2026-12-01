//! Small building blocks shared by the window's panels, and value formatting.

use std::{fmt::Display, time::Duration};

use gpui::{
    AnyView, App, Context, Div, ElementId, Rgba, SharedString, Stateful, Window, div, prelude::*,
    px, rgb,
};

use super::theme::Theme;

/// Builds a tooltip showing `text`, for an element's `.tooltip()`.
pub fn tip(
    theme: &'static Theme,
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| {
        let text = text.clone();
        cx.new(|_| Tooltip { text, theme }).into()
    }
}

struct Tooltip {
    text: SharedString,
    theme: &'static Theme,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(280.0))
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(self.theme.button))
            .bg(rgb(self.theme.panel))
            .text_xs()
            .text_color(rgb(self.theme.text))
            .child(self.text.clone())
    }
}

/// A button. A disabled one is dimmed and ignores the pointer; give it no click handler.
pub fn button(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    styled_button(theme, id, text, enabled, false)
}

/// An enabled button, highlighted when `accent` is set: the selected option of a
/// group, or the main action.
pub fn accent_button(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    accent: bool,
) -> Stateful<Div> {
    styled_button(theme, id, text, true, accent)
}

/// One option of a group, highlighted when selected. A disabled one is dimmed and
/// ignores the pointer; give it no click handler.
pub fn option_button(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
) -> Stateful<Div> {
    styled_button(theme, id, text, enabled, selected)
}

// gpui allows one hover and one active style per element, so each is set exactly once.
fn styled_button(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    enabled: bool,
    accent: bool,
) -> Stateful<Div> {
    let (background, hover, active) = if accent {
        (theme.accent, theme.accent_hover, theme.accent)
    } else {
        (theme.button, theme.button_hover, theme.button_active)
    };
    let button = div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_md()
        .bg(rgb(background))
        .when(accent, |button| button.text_color(rgb(theme.on_accent)))
        .child(text.into());
    if enabled {
        button
            .hover(move |style| style.bg(rgb(hover)))
            .active(move |style| style.bg(rgb(active)))
            .cursor_pointer()
    } else if accent {
        // A selected option that cannot change keeps its colors, faded, so it stays legible.
        button.opacity(0.5)
    } else {
        button.text_color(rgb(theme.disabled_text))
    }
}

/// Widens `button` to fit the longest of `labels`, centering its own label, so a
/// button whose label changes keeps its width and the controls beside it stay put.
pub fn fit_labels(button: Stateful<Div>, labels: &[&'static str]) -> Stateful<Div> {
    button.flex().flex_col().items_center().children(
        labels
            .iter()
            .map(|label| div().invisible().h_0().child(*label)),
    )
}

/// A small `−` / `+` button for a stepper.
pub fn step_button(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    text: &'static str,
    enabled: bool,
) -> Stateful<Div> {
    button(theme, id, text, enabled).px_2().py_0()
}

pub fn label(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_sm()
        .text_color(rgb(theme.muted_text))
        .child(text.into())
}

/// A named value in the stats row.
pub fn stat(
    theme: &Theme,
    name: &'static str,
    value: impl Into<SharedString>,
    color: Option<Rgba>,
) -> Div {
    div()
        .w(px(108.0))
        .flex()
        .flex_col()
        .items_center()
        .px_2()
        .py_1()
        .rounded_md()
        .bg(rgb(theme.panel))
        .child(
            div()
                .text_xs()
                .text_color(rgb(theme.muted_text))
                .child(name),
        )
        .child(
            div()
                .text_color(color.unwrap_or_else(|| rgb(theme.text)))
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
