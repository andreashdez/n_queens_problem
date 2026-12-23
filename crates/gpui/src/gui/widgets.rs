//! Small building blocks shared by the window's panels, and value formatting.

use std::{
    cell::Cell,
    fmt::Display,
    rc::Rc,
    sync::{Arc, LazyLock},
    time::Duration,
};

use gpui::{
    AnyView, App, Bounds, BoxShadow, Context, Div, ElementId, FocusHandle, FontFeatures, Pixels,
    Point, Role, ScrollHandle, SharedString, Stateful, Window, canvas, div, fill, point,
    prelude::*, px, rgb, size, transparent_black,
};

use super::{
    hints::{Hints, StepHint},
    theme::Theme,
};

/// The shortest scroll thumb, in pixels, so a long list keeps a thumb to see.
const MIN_THUMB: f32 = 24.0;
const THUMB_WIDTH: f32 = 4.0;

mod actions {
    #![allow(
        clippy::derive_partial_eq_without_eq,
        reason = "gpui's actions! macro derives only PartialEq."
    )]

    gpui::actions!(
        widgets,
        [
            /// Asks the focused control to scroll itself into view.
            RevealFocus,
        ]
    );
}
pub use actions::RevealFocus;

/// Where the focused control is, for the scroll area around it to bring into view.
#[derive(Clone, PartialEq, Eq, gpui::Action)]
#[action(namespace = widgets, no_json)]
pub struct ScrollToFocus(Bounds<Pixels>);

/// The key context of a focused [`control`]. Space and Enter click it.
pub const CONTROL_CONTEXT: &str = "Control";

/// Makes `element` a control with a `name` for assistive technology, which Tab reaches
/// while it is `enabled`. A disabled control keeps the focus it has, so one that is
/// briefly unavailable does not send the user back to the start of the window.
pub fn control(
    element: Stateful<Div>,
    theme: &Theme,
    role: Role,
    name: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    // Inset, because an outer shadow shows through a control without a background.
    let ring = BoxShadow::new(px(0.0), px(0.0), rgb(theme.changed_text).into())
        .spread_radius(px(2.0))
        .inset();
    revealed(element)
        .role(role)
        .aria_label(name)
        .key_context(CONTROL_CONTEXT)
        .tab_index(0)
        .tab_stop(enabled)
        .focus_visible(move |style| style.shadow(vec![ring]))
}

/// Answers [`RevealFocus`] with where `element` was last painted, and has [`StepHint`]
/// start there.
fn revealed(element: Stateful<Div>) -> Stateful<Div> {
    let painted = Rc::new(Cell::new(None));
    let bounds = Rc::clone(&painted);
    let focused = Rc::clone(&painted);
    element
        .child(
            canvas(
                move |bounds, _, _| painted.set(Some(bounds)),
                |_, (), _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .on_action(move |_: &RevealFocus, window, cx| {
            if let Some(bounds) = bounds.get() {
                window.dispatch_action(Box::new(ScrollToFocus(bounds)), cx);
            }
        })
        .on_action(move |_: &StepHint, _, cx| {
            Hints::note_focus(focused.get(), cx);
            cx.propagate();
        })
}

/// Scrolls the area tracked by `handle` just far enough to show the focused control,
/// below the `header` that covers its top.
pub fn scroll_to_focus(
    handle: ScrollHandle,
    header: Pixels,
) -> impl Fn(&ScrollToFocus, &mut Window, &mut App) + 'static {
    /// Room for the focus ring.
    const MARGIN: Pixels = px(4.0);
    move |ScrollToFocus(control), window, _| {
        let view = handle.bounds();
        let shift = |before: Pixels, after: Pixels| {
            if before > px(0.0) {
                before
            } else {
                -after.max(px(0.0))
            }
        };
        let across = shift(
            view.left() + MARGIN - control.left(),
            control.right() + MARGIN - view.right(),
        );
        let down = shift(
            view.top() + header + MARGIN - control.top(),
            control.bottom() + MARGIN - view.bottom(),
        );
        scroll_by(&handle, point(across, down), window);
    }
}

/// Moves the content of the area tracked by `handle`, as far as it goes.
pub fn scroll_by(handle: &ScrollHandle, shift: Point<Pixels>, window: &mut Window) {
    let (offset, max) = (handle.offset(), handle.max_offset());
    let next = point(
        (offset.x + shift.x).clamp(-max.x, px(0.0)),
        (offset.y + shift.y).clamp(-max.y, px(0.0)),
    );
    if next != offset {
        handle.set_offset(next);
        window.refresh();
    }
}

/// Builds a tooltip showing `text`. [`Hinted::hint`](super::hints::Hinted::hint) shows
/// it without a pointer too.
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
        tooltip_box(self.text.clone(), self.theme)
    }
}

pub fn tooltip_box(text: SharedString, theme: &Theme) -> Div {
    div()
        .debug_selector(|| "tooltip".to_owned())
        .max_w(px(280.0))
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(theme.button))
        .bg(rgb(theme.panel))
        .text_xs()
        .text_color(rgb(theme.text))
        .child(text)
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
    let text = text.into();
    let button = control(div().id(id), theme, Role::Button, text.clone(), enabled)
        .px_3()
        .py_1()
        .rounded_md()
        .bg(rgb(background))
        .when(accent, |button| button.text_color(rgb(theme.on_accent)))
        .child(text);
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

/// OpenType tabular figures: every digit is as wide as the others, so a number that
/// changes keeps its width, and the text around it stays put.
pub fn tabular_figures() -> FontFeatures {
    static TABULAR: LazyLock<FontFeatures> =
        LazyLock::new(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])));
    TABULAR.clone()
}

/// The key context of a focused [`segmented`] control, which takes ← and →.
pub const SEGMENTED_CONTEXT: &str = "Segmented";

/// Tabs as one strip of joined segments, the selected one raised in the accent
/// color, as macOS draws a segmented control. It takes keyboard focus with `focus`,
/// from Tab or when one of its segments is clicked, and outlines itself while it has it.
pub fn segmented(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    name: &'static str,
    focus: &FocusHandle,
    segments: impl IntoIterator<Item = Stateful<Div>>,
) -> Stateful<Div> {
    revealed(div().id(id))
        .role(Role::TabList)
        .aria_label(name)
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

/// One tab of a [`segmented`] strip. The strip has the focus, so the selected tab is
/// what a screen reader reads out for it.
pub fn tab_segment(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
) -> Stateful<Div> {
    let text = text.into();
    segment(theme, id, text.clone(), selected, enabled)
        .role(Role::Tab)
        .aria_label(text)
        .aria_selected(selected)
        .when(selected, StatefulInteractiveElement::aria_active_descendant)
}

/// The look of one choice among a few. A disabled one is dimmed and ignores the
/// pointer; give it no click handler.
pub fn segment(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
) -> Stateful<Div> {
    // Every strip insets its segments by 3 px, so this follows its 6 px corners.
    let segment = div().id(id).px_2().rounded(px(3.0)).child(text.into());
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

/// Sizes `button` to stand on one line with a [`segmented`] control: [`compact`], and as
/// tall as the strip in a row that stretches its items.
pub fn beside_segmented(button: Stateful<Div>) -> Stateful<Div> {
    compact(button).h_auto()
}

/// A compact button with the same height as the other compact controls.
pub fn compact_button(
    theme: &'static Theme,
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    compact(button(theme, id, text, enabled))
}

/// Gives a button [`compact_button`]'s padding, text size and invisible border.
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

/// The accent bar along the left edge of the list row shown on the board. The row
/// must be positioned, as by `.relative()`.
pub fn selection_bar(theme: &Theme) -> Div {
    div()
        .absolute()
        .left_0()
        .top_1()
        .bottom_1()
        .w(px(3.0))
        .rounded_full()
        .bg(rgb(theme.accent))
}

/// The text size of a label at the start of a row of controls, in pixels.
pub const ROW_LABEL: f32 = 13.0;

pub fn label(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_sm()
        .text_color(rgb(theme.muted_text))
        .child(text.into())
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

pub fn elapsed_parts(elapsed: Duration) -> (String, &'static str) {
    if elapsed < Duration::from_secs(1) {
        (elapsed.as_millis().to_string(), "ms")
    } else {
        (group_digits(format!("{:.2}", elapsed.as_secs_f64())), "s")
    }
}

pub fn format_elapsed(elapsed: Duration) -> String {
    let (mut value, unit) = elapsed_parts(elapsed);
    value.push(' ');
    value.push_str(unit);
    value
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
    fn format_elapsed_switches_to_seconds_at_one_second() {
        assert_eq!(format_elapsed(Duration::from_millis(27)), "27 ms");
        assert_eq!(format_elapsed(Duration::from_millis(1_234)), "1.23 s");
        assert_eq!(
            format_elapsed(Duration::from_millis(1_234_560)),
            "1\u{202f}234.56 s"
        );
    }
}
