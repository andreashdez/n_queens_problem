//! Small building blocks shared by the window's panels, and value formatting.

use std::{fmt::Display, time::Duration};

use gpui::{
    AnyView, App, Bounds, Context, Div, ElementId, FocusHandle, Rgba, ScrollHandle, SharedString,
    Stateful, Window, canvas, div, fill, point, prelude::*, px, rgb, size, transparent_black,
};

use super::theme::Theme;

/// The shortest scroll thumb, in pixels, so a long list keeps a thumb to see.
const MIN_THUMB: f32 = 24.0;
const THUMB_WIDTH: f32 = 4.0;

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

/// The key context of a focused [`segmented`] control, which takes ← and →.
pub const SEGMENTED_CONTEXT: &str = "Segmented";

/// Tabs as one strip of joined segments, the selected one raised in the accent
/// color, as macOS draws a segmented control. It takes keyboard focus with `focus`,
/// as when one of its segments is clicked, and outlines itself while it has it.
pub fn segmented(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    focus: &FocusHandle,
    segments: impl IntoIterator<Item = Stateful<Div>>,
) -> Stateful<Div> {
    div()
        .id(id)
        .track_focus(focus)
        .key_context(SEGMENTED_CONTEXT)
        .flex()
        .items_center()
        .gap(px(2.0))
        .p(px(2.0))
        .rounded_md()
        // A border that is always there, so focus colors it without moving anything.
        .border_1()
        .border_color(transparent_black())
        .focus(move |style| style.border_color(rgb(theme.accent)))
        .bg(rgb(theme.background))
        .text_sm()
        .children(segments)
}

/// One segment of a [`segmented`] control. A disabled one is dimmed and ignores the
/// pointer; give it no click handler.
pub fn segment(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
) -> Stateful<Div> {
    let segment = div().id(id).px_2().rounded_sm().child(text.into());
    if selected {
        segment
            .bg(rgb(theme.accent))
            .text_color(rgb(theme.on_accent))
    } else if enabled {
        segment
            .text_color(rgb(theme.text))
            .hover(move |style| style.bg(rgb(theme.button)))
            .cursor_pointer()
    } else {
        segment.text_color(rgb(theme.disabled_text))
    }
}

/// Sizes `button` to stand on one line with a [`segmented`] control: the strip's text
/// size, and its 1 px border and 2 px padding as padding, so the two are as tall.
pub fn beside_segmented(button: Stateful<Div>) -> Stateful<Div> {
    button.text_sm().px_2().py(px(3.0))
}

/// A compact button for a side panel row: a stepper's `−` or `+`, a dropdown's toggle,
/// or New. An invisible 1 px border makes it as tall as the value boxes beside it.
pub fn compact_button(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    compact(button(theme, id, text, enabled))
}

/// Gives any button the side panel's compact size: [`compact_button`]'s padding,
/// text and invisible border, for an option or accent button among those rows.
pub fn compact(button: Stateful<Div>) -> Stateful<Div> {
    button
        .px_2()
        .py_0()
        .text_sm()
        .border_1()
        .border_color(transparent_black())
}

/// A thin thumb along the right edge of its parent, in the parent's padding, showing
/// where the area tracked by `handle` is scrolled to; nothing when it all fits. The
/// parent must be positioned, as by `.relative()`.
pub fn scroll_indicator(handle: ScrollHandle, theme: &'static Theme) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let hidden: f32 = handle.max_offset().y.into();
            // Layout rounding can leave a fraction of a pixel to scroll.
            if hidden < 1.0 {
                return;
            }
            let shown: f32 = bounds.size.height.into();
            let scrolled = (-f32::from(handle.offset().y)).clamp(0.0, hidden);
            let thumb = (shown * shown / (shown + hidden)).max(MIN_THUMB).min(shown);
            let top = (shown - thumb) * scrolled / hidden;
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(bounds.left(), bounds.top() + px(top)),
                        size(px(THUMB_WIDTH), px(thumb)),
                    ),
                    rgb(theme.button_hover),
                )
                .corner_radii(px(THUMB_WIDTH / 2.0)),
            );
        },
    )
    .absolute()
    .top_0()
    .bottom_0()
    .right(px(-10.0))
    .w(px(THUMB_WIDTH))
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
