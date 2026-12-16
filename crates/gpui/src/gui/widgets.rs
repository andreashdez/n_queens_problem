//! Small building blocks shared by the window's panels, and value formatting.

use std::{
    fmt::Display,
    sync::{Arc, LazyLock},
    time::Duration,
};

use gpui::{
    AnyView, App, Bounds, Context, Div, ElementId, FocusHandle, FontFeatures, FontWeight, Rgba,
    ScrollHandle, SharedString, Stateful, Window, canvas, div, fill, point, prelude::*, px, rgb,
    size, transparent_black,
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
    button
        .flex()
        .flex_col()
        .items_center()
        .children(labels.iter().map(|label| reserve_width(*label)))
}

/// An invisible line as wide as `text`, to keep its parent at least that wide.
pub fn reserve_width(text: impl Into<SharedString>) -> Div {
    div()
        .invisible()
        .h_0()
        .whitespace_nowrap()
        .child(text.into())
}

/// OpenType tabular figures: every digit is as wide as the others, so a number that
/// changes keeps its width, and the text around it stays put.
pub fn tabular_figures() -> FontFeatures {
    static TABULAR: LazyLock<FontFeatures> =
        LazyLock::new(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])));
    TABULAR.clone()
}

/// Joins a readout's or title's parts with ` · `, the spaces inside a part made
/// non-breaking, so the text wraps only between parts and never splits a name from
/// its value.
pub fn join_parts(parts: impl IntoIterator<Item = String>) -> String {
    parts
        .into_iter()
        .map(|part| part.replace(' ', "\u{a0}"))
        .collect::<Vec<_>>()
        .join(" · ")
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

/// Sizes `button` to stand on one line with a [`segmented`] control: [`compact`], with
/// the strip's 2 px padding added, so the two are as tall.
pub fn beside_segmented(button: Stateful<Div>) -> Stateful<Div> {
    compact(button).py(px(2.0))
}

/// A compact button, the size of every button in the app. An invisible 1 px border
/// makes it as tall as the value boxes beside the side panel's steppers.
pub fn compact_button(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    compact(button(theme, id, text, enabled))
}

/// The icon of the button that picks a random seed.
pub const NEW_SEED_ICON: &str = "↻";
/// The icons of the side panel's small buttons, each as wide as the widest of them.
const ICONS: [&str; 3] = ["−", "+", NEW_SEED_ICON];

/// A small [`compact_button`] showing one of [`ICONS`], as wide as every other, so
/// the steppers' `−` and `+` and the seed's new-seed button line up in a column.
pub fn icon_button(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    icon: &'static str,
    enabled: bool,
) -> Stateful<Div> {
    fit_labels(compact_button(theme, id, icon, enabled), &ICONS)
}

/// Gives any button [`compact_button`]'s padding, text size and invisible border, for
/// an option or accent button.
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
            let visible_fraction = shown / (shown + hidden);
            let thumb = (shown * visible_fraction).max(MIN_THUMB).min(shown);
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

/// The value every stat card is at least as wide as: an Epoch or Pass card's at a
/// 50 000 limit, so the cards share one width in a row and a stack alike.
const STAT_WIDEST: &str = "50\u{202f}000 / 50\u{202f}000";

#[derive(Clone, Copy)]
pub enum StatStyle {
    Primary(Rgba),
    Secondary,
    Tertiary,
}

/// Keep a common footprint for the stack and grid. The value never wraps.
/// Add a `reserve_width` child for a longer value the stat can show.
pub fn stat(
    theme: &Theme,
    name: &'static str,
    value: impl Into<SharedString>,
    style: StatStyle,
) -> Div {
    let value = div()
        .whitespace_nowrap()
        .line_height(px(24.0))
        .map(|line| match style {
            StatStyle::Primary(color) => line
                .text_base()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color),
            StatStyle::Secondary => line.text_color(rgb(theme.text)),
            StatStyle::Tertiary => line.text_color(rgb(theme.muted_text)),
        })
        .child(value.into());
    stat_card(theme, name)
        .when(!matches!(style, StatStyle::Tertiary), |card| {
            card.bg(rgb(theme.panel))
        })
        .child(value)
}

pub(super) fn stat_card(theme: &Theme, name: &'static str) -> Div {
    div()
        .debug_selector(|| name.to_owned())
        .flex()
        .flex_col()
        .items_center()
        .px_2()
        .py_1()
        .rounded_md()
        .text_sm()
        .child(reserve_width(STAT_WIDEST))
        .child(
            div()
                .text_xs()
                .text_color(rgb(theme.muted_text))
                .child(name),
        )
}

/// Formats a number with narrow no-break spaces between thousands, such as `5 000` or
/// `3 234.9`, so a wrapping line never splits it. Only the whole part is grouped.
pub fn group_digits(value: impl Display) -> String {
    let text = value.to_string();
    let (whole, fraction) = text.split_at(text.find('.').unwrap_or(text.len()));
    let mut grouped = String::with_capacity(text.len() * 2);
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push('\u{202f}');
        }
        grouped.push(digit);
    }
    grouped.push_str(fraction);
    grouped
}

/// A board's size as its sides, such as `5 000×5 000`, each grouped like a count.
pub fn board_size(size: u16) -> String {
    let dimension = group_digits(size);
    format!("{dimension}×{dimension}")
}

pub fn format_elapsed(elapsed: Duration) -> String {
    if elapsed < Duration::from_secs(1) {
        format!("{} ms", elapsed.as_millis())
    } else {
        format!(
            "{} s",
            group_digits(format!("{:.2}", elapsed.as_secs_f64()))
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_digits_separates_thousands() {
        assert_eq!(group_digits(0), "0");
        assert_eq!(group_digits(999), "999");
        assert_eq!(group_digits(1_000), "1\u{202f}000");
        assert_eq!(group_digits(5_000_usize), "5\u{202f}000");
        assert_eq!(group_digits(1_234_567), "1\u{202f}234\u{202f}567");
        assert_eq!(group_digits("3234.9"), "3\u{202f}234.9");
        assert_eq!(group_digits("127.0"), "127.0");
    }

    #[test]
    fn board_size_groups_each_side() {
        assert_eq!(board_size(18), "18×18");
        assert_eq!(board_size(5_000), "5\u{202f}000×5\u{202f}000");
    }

    #[test]
    fn join_parts_breaks_only_between_parts() {
        assert_eq!(
            join_parts(["Epoch 12".to_owned(), "Diversity 39 %".to_owned()]),
            "Epoch\u{a0}12 · Diversity\u{a0}39\u{a0}%"
        );
    }

    #[test]
    fn format_elapsed_switches_to_seconds_at_one_second() {
        assert_eq!(format_elapsed(Duration::from_millis(27)), "27 ms");
        assert_eq!(format_elapsed(Duration::from_millis(1_234)), "1.23 s");
        assert_eq!(
            format_elapsed(Duration::from_millis(1_234_560)),
            "1\u{202f}234.56 s"
        );
    }
}
