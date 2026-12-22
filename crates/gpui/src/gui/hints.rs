//! Tooltips that need no pointer. [`Hinted::hint`] gives an element a tooltip, and
//! [`StepHint`] shows them one at a time where they belong. A disabled button, a
//! statistic, or shortened text can explain itself without becoming a stop for Tab.

use std::cell::{Cell, RefCell};

use gpui::{
    App, AvailableSpace, Bounds, Global, Pixels, SharedString, Window, canvas, point, prelude::*,
    px,
};

use super::{
    board::ring,
    theme::Theme,
    widgets::{tip, tooltip_box},
};

/// The gap between an element and its hint.
const GAP: Pixels = px(5.0);

/// Shows the next hint, or the previous one.
#[derive(Clone, PartialEq, Eq, gpui::Action)]
#[action(namespace = hints, no_json)]
pub struct StepHint {
    pub forward: bool,
}

struct Hint {
    bounds: Bounds<Pixels>,
    text: SharedString,
}

/// The hints on screen in the last frame, in reading order.
#[derive(Default)]
pub struct Hints {
    entries: RefCell<Vec<Hint>>,
    /// Where the focused control is, noted on the way to the [`StepHint`] handler.
    focused: Cell<Option<Bounds<Pixels>>>,
}

impl Global for Hints {}

/// The hint on show. It goes away when the layout moves its element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    index: usize,
    bounds: Bounds<Pixels>,
}

impl Hints {
    /// Forgets the last frame's hints, before the elements of this one add theirs.
    pub fn clear(cx: &App) {
        if let Some(hints) = cx.try_global::<Self>() {
            hints.entries.borrow_mut().clear();
        }
    }

    /// Drops the hints under a panel at `bounds` that covers them.
    pub fn cover(bounds: Bounds<Pixels>, cx: &App) {
        if let Some(hints) = cx.try_global::<Self>() {
            hints
                .entries
                .borrow_mut()
                .retain(|hint| !bounds.contains(&hint.bounds.center()));
        }
    }

    pub fn note_focus(bounds: Option<Bounds<Pixels>>, cx: &App) {
        if let Some(hints) = cx.try_global::<Self>() {
            hints.focused.set(bounds);
        }
    }

    fn add(bounds: Bounds<Pixels>, text: SharedString, window: &Window, cx: &App) {
        // One scrolled out of view cannot be pointed at either.
        if let Some(hints) = cx.try_global::<Self>()
            && window.content_mask().bounds.contains(&bounds.center())
        {
            hints.entries.borrow_mut().push(Hint { bounds, text });
        }
    }

    /// The hint after `shown`, or before it unless `forward`, wrapping around. It starts
    /// at the focused control, or else at the first or the last.
    pub fn step(shown: Option<Shown>, forward: bool, cx: &App) -> Option<Shown> {
        let hints = cx.try_global::<Self>()?;
        let focused = hints.focused.take();
        let shown = shown.filter(|shown| Self::text(*shown, cx).is_some());
        let entries = hints.entries.borrow();
        let last = entries.len().checked_sub(1)?;
        let focused = focused.and_then(|control| {
            entries
                .iter()
                .position(|hint| control.contains(&hint.bounds.center()))
        });
        let index = match (shown, focused) {
            (Some(shown), _) if forward => (shown.index + 1) % entries.len(),
            (Some(shown), _) => shown.index.checked_sub(1).unwrap_or(last),
            (None, Some(index)) => index,
            (None, None) if forward => 0,
            (None, None) => last,
        };
        let bounds = entries[index].bounds;
        Some(Shown { index, bounds })
    }

    /// What `shown` says now, unless the layout has moved its element.
    pub fn text(shown: Shown, cx: &App) -> Option<SharedString> {
        let entries = cx.try_global::<Self>()?.entries.borrow();
        let hint = entries.get(shown.index)?;
        (hint.bounds == shown.bounds).then(|| hint.text.clone())
    }
}

pub trait Hinted: StatefulInteractiveElement + ParentElement {
    /// A tooltip for the pointer and [`StepHint`], which assistive technology reads out
    /// after the element's name.
    fn hint(self, theme: &'static Theme, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        self.visual_hint(theme, text.clone()).aria_description(text)
    }

    /// A [`Self::hint`] for an element whose accessible name says the same.
    fn visual_hint(self, theme: &'static Theme, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        self.tooltip(tip(theme, text.clone())).child(
            canvas(
                move |bounds, window, cx| Hints::add(bounds, text, window, cx),
                |_, (), _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    }
}

impl<E: StatefulInteractiveElement + ParentElement> Hinted for E {}

/// Draws `shown` under its element, or above it at the bottom of the window. This goes
/// last in the window, so the hints of this frame are known and nothing covers it.
pub fn overlay(shown: Shown, theme: &'static Theme) -> impl IntoElement {
    canvas(
        move |_, window, cx| {
            let text = Hints::text(shown, cx)?;
            let mut hint = tooltip_box(text, theme).into_any_element();
            let size = hint.layout_as_root(AvailableSpace::min_size(), window, cx);
            let view = window.viewport_size();
            let below = shown.bounds.bottom() + GAP;
            let top = if below + size.height > view.height {
                shown.bounds.top() - GAP - size.height
            } else {
                below
            };
            let left = shown.bounds.left().min(view.width - size.width - GAP);
            hint.prepaint_at(point(left.max(GAP), top.max(GAP)), window, cx);
            Some(hint)
        },
        move |_, hint, window, cx| {
            if let Some(mut hint) = hint {
                let outline = ring(shown.bounds.dilate(px(2.0)), px(1.5), theme.changed_text);
                window.paint_quad(outline.corner_radii(px(5.0)));
                hint.paint(window, cx);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
