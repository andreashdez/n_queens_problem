//! A single-line field for whole numbers on gpui's platform text input: the system
//! delivers typed and pasted text and input-method compositions to
//! [`EntityInputHandler`], and the field keeps only the ASCII digits.
//!
//! [`NumberInput`] holds the text and the selection; [`NumberField`] draws it and
//! routes the editing keys and the pointer to it. Enter and Esc dispatch [`Confirm`]
//! and [`Cancel`], and ↑ and ↓ dispatch [`Increment`] and [`Decrement`], for the
//! field's owner to handle: only it knows the value's steps.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, FocusHandle, Focusable, GlobalElementId,
    InspectorElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ShapedLine, Style, TextAlign, TextInputAction,
    TextInputConfiguration, TextRun, UTF16Selection, UnderlineStyle, Window, div, fill, point,
    prelude::*, px, rgb, size,
};

use super::theme::Theme;

/// The field's key context. Its keys are typed into the field, not taken as shortcuts.
pub const KEY_CONTEXT: &str = "NumberField";
const CARET_WIDTH: f32 = 1.5;

mod actions {
    #![allow(
        clippy::derive_partial_eq_without_eq,
        reason = "gpui's actions! macro derives only PartialEq."
    )]

    gpui::actions!(
        number_input,
        [
            /// Apply the typed value.
            Confirm,
            /// Drop the typed value.
            Cancel,
            /// Step the typed value up.
            Increment,
            /// Step the typed value down.
            Decrement,
            Backspace,
            Delete,
            Left,
            Right,
            SelectLeft,
            SelectRight,
            SelectAll,
            Home,
            End,
            Copy,
            Cut,
            Paste,
        ]
    );
}

use actions::{
    Backspace, Copy, Cut, Delete, End, Home, Left, Paste, Right, SelectAll, SelectLeft, SelectRight,
};
pub use actions::{Cancel, Confirm, Decrement, Increment};

/// The keys a focused field takes.
pub fn key_bindings() -> [KeyBinding; 18] {
    let context = Some(KEY_CONTEXT);
    [
        KeyBinding::new("enter", Confirm, context),
        KeyBinding::new("escape", Cancel, context),
        KeyBinding::new("up", Increment, context),
        KeyBinding::new("down", Decrement, context),
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new("left", Left, context),
        KeyBinding::new("right", Right, context),
        KeyBinding::new("shift-left", SelectLeft, context),
        KeyBinding::new("shift-right", SelectRight, context),
        KeyBinding::new("cmd-a", SelectAll, context),
        KeyBinding::new("home", Home, context),
        KeyBinding::new("cmd-left", Home, context),
        KeyBinding::new("end", End, context),
        KeyBinding::new("cmd-right", End, context),
        KeyBinding::new("cmd-c", Copy, context),
        KeyBinding::new("cmd-x", Cut, context),
        KeyBinding::new("cmd-v", Paste, context),
    ]
}

/// The text of a number field and its selection, as byte offsets. The text holds only
/// ASCII digits, so byte offsets, UTF-16 offsets, and character boundaries coincide.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Digits {
    text: String,
    max_len: usize,
    selection: Range<usize>,
    /// Whether the caret is at the selection's start, as after selecting leftwards.
    reversed: bool,
    /// The part of the text an input method is still composing.
    marked: Option<Range<usize>>,
}

impl Digits {
    const fn new(max_len: usize) -> Self {
        Self {
            text: String::new(),
            max_len,
            selection: 0..0,
            reversed: false,
            marked: None,
        }
    }

    /// Replaces the text and selects all of it, so the next digit typed replaces it.
    fn set(&mut self, text: &str) {
        self.text.clear();
        self.text
            .extend(text.chars().filter(char::is_ascii_digit).take(self.max_len));
        self.marked = None;
        self.select_all();
    }

    const fn select_all(&mut self) {
        self.selection = 0..self.text.len();
        self.reversed = false;
    }

    const fn cursor(&self) -> usize {
        if self.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    /// `range` within the text.
    fn clamp(&self, range: &Range<usize>) -> Range<usize> {
        let end = range.end.min(self.text.len());
        range.start.min(end)..end
    }

    fn move_to(&mut self, offset: usize) {
        let offset = offset.min(self.text.len());
        self.selection = offset..offset;
        self.reversed = false;
    }

    /// Moves the caret to `offset`, keeping the other end of the selection.
    fn select_to(&mut self, offset: usize) {
        let offset = offset.min(self.text.len());
        if self.reversed {
            self.selection.start = offset;
        } else {
            self.selection.end = offset;
        }
        if self.selection.end < self.selection.start {
            self.reversed = !self.reversed;
            self.selection = self.selection.end..self.selection.start;
        }
    }

    /// Collapses a selection to its left end, or else moves the caret one digit left.
    fn left(&mut self) {
        if self.selection.is_empty() {
            self.move_to(self.cursor().saturating_sub(1));
        } else {
            self.move_to(self.selection.start);
        }
    }

    /// Collapses a selection to its right end, or else moves the caret one digit right.
    fn right(&mut self) {
        if self.selection.is_empty() {
            self.move_to(self.cursor() + 1);
        } else {
            self.move_to(self.selection.end);
        }
    }

    /// Replaces `range`, else the composition, else the selection, with the digits in
    /// `typed`, as many as fit. Returns where they went, or `None` when `typed` is text
    /// without digits, such as a pasted word, which leaves the field as it was.
    fn splice(&mut self, range: Option<Range<usize>>, typed: &str) -> Option<Range<usize>> {
        let digits = typed.chars().filter(char::is_ascii_digit);
        if !typed.is_empty() && digits.clone().next().is_none() {
            return None;
        }
        let range = self.clamp(
            &range
                .or_else(|| self.marked.clone())
                .unwrap_or_else(|| self.selection.clone()),
        );
        let room = self.max_len - (self.text.len() - range.len());
        let digits: String = digits.take(room).collect();
        self.text.replace_range(range.clone(), &digits);
        self.marked = None;
        Some(range.start..range.start + digits.len())
    }

    /// Types `typed` over `range`, else the composition, else the selection, leaving the
    /// caret after it. Returns whether the text changed.
    fn replace(&mut self, range: Option<Range<usize>>, typed: &str) -> bool {
        let Some(inserted) = self.splice(range, typed) else {
            return false;
        };
        self.move_to(inserted.end);
        true
    }

    /// Like [`Self::replace`], but marks the digits as being composed and selects
    /// `selected` within them.
    fn replace_and_mark(
        &mut self,
        range: Option<Range<usize>>,
        typed: &str,
        selected: Option<Range<usize>>,
    ) -> bool {
        let Some(inserted) = self.splice(range, typed) else {
            return false;
        };
        let len = inserted.len();
        self.selection = selected.map_or(inserted.end..inserted.end, |selected| {
            let end = inserted.start + selected.end.min(len);
            (inserted.start + selected.start.min(len)).min(end)..end
        });
        self.reversed = false;
        self.marked = (len > 0).then_some(inserted);
        true
    }

    /// Deletes the selection, else the digit before the caret. Returns whether there
    /// was anything to delete.
    fn delete_backward(&mut self) -> bool {
        if self.selection.is_empty() {
            let cursor = self.cursor();
            if cursor == 0 {
                return false;
            }
            self.select_to(cursor - 1);
        }
        self.replace(None, "")
    }

    /// Deletes the selection, else the digit after the caret. Returns whether there
    /// was anything to delete.
    fn delete_forward(&mut self) -> bool {
        if self.selection.is_empty() {
            let cursor = self.cursor();
            if cursor == self.text.len() {
                return false;
            }
            self.select_to(cursor + 1);
        }
        self.replace(None, "")
    }

    fn selected_text(&self) -> &str {
        &self.text[self.selection.clone()]
    }
}

/// An editable whole number of at most `max_len` digits.
pub struct NumberInput {
    focus_handle: FocusHandle,
    digits: Digits,
    /// Set by the owner when the value was rejected, until the next edit.
    flagged: bool,
    /// Whether a drag from inside the field is selecting.
    selecting: bool,
    /// The text and bounds as last painted, to map the pointer to an offset.
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
}

impl NumberInput {
    pub fn new(max_len: usize, cx: &Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            digits: Digits::new(max_len),
            flagged: false,
            selecting: false,
            last_layout: None,
            last_bounds: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.digits.text
    }

    pub const fn is_flagged(&self) -> bool {
        self.flagged
    }

    /// Shows the value as rejected until it is edited.
    pub fn flag(&mut self, cx: &mut Context<Self>) {
        self.flagged = true;
        cx.notify();
    }

    /// Starts editing `text`, all of it selected.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.digits.set(text);
        self.flagged = false;
        cx.notify();
    }

    fn text_changed(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.flagged = false;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn selection_changed(&self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.digits.delete_backward() {
            self.text_changed(window, cx);
        } else {
            window.play_system_bell();
        }
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.digits.delete_forward() {
            self.text_changed(window, cx);
        } else {
            window.play_system_bell();
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        self.digits.left();
        self.selection_changed(window, cx);
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        self.digits.right();
        self.selection_changed(window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.digits
            .select_to(self.digits.cursor().saturating_sub(1));
        self.selection_changed(window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.digits.select_to(self.digits.cursor() + 1);
        self.selection_changed(window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.digits.select_all();
        self.selection_changed(window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.digits.move_to(0);
        self.selection_changed(window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.digits.move_to(self.digits.text.len());
        self.selection_changed(window, cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.digits.selection.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.digits.selected_text().to_owned(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.digits.selection.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.digits.selected_text().to_owned(),
            ));
            self.digits.replace(None, "");
            self.text_changed(window, cx);
        }
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
            && self.digits.replace(None, &text)
        {
            self.text_changed(window, cx);
        }
    }

    /// Places the caret at the pointer; shift extends the selection, and a double
    /// click selects the whole number. An owner drawing the field inside a larger box
    /// can pass it presses on the rest of the box.
    pub fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Keep the window from taking focus, which would end the edit.
        cx.stop_propagation();
        if event.click_count > 1 {
            self.digits.select_all();
        } else {
            let offset = self.offset_at(event.position);
            if event.modifiers.shift {
                self.digits.select_to(offset);
            } else {
                self.digits.move_to(offset);
            }
            self.selecting = true;
        }
        self.selection_changed(window, cx);
    }

    /// Extends the selection to the pointer while a press that began in the field lasts.
    fn drag(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.selecting = false;
        } else if self.selecting {
            self.digits.select_to(self.offset_at(event.position));
            self.selection_changed(window, cx);
        }
    }

    /// The offset nearest `position`'s x in the text as last painted; the field is one
    /// line, so presses above or below it count too.
    fn offset_at(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(line)) = (self.last_bounds, self.last_layout.as_ref()) else {
            return self.digits.text.len();
        };
        line.closest_index_for_x(position.x - bounds.left())
    }

    /// The current text as last painted, if it has been painted since it changed.
    fn painted_line(&self) -> Option<(&ShapedLine, Bounds<Pixels>)> {
        let line = self.last_layout.as_ref()?;
        (line.text.as_ref() == self.digits.text).then_some((line, self.last_bounds?))
    }
}

impl Focusable for NumberInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EntityInputHandler for NumberInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.digits.clamp(&range);
        let text = self.digits.text[range.clone()].to_owned();
        *adjusted_range = Some(range);
        Some(text)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.digits.selection.clone(),
            reversed: self.digits.reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.digits.selection = self.digits.clamp(&range);
        self.digits.reversed = false;
        self.selection_changed(window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.digits.text.len())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.digits.marked.clone()
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.digits.marked = None;
        self.text_changed(window, cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.digits.replace(range, text) {
            self.text_changed(window, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.digits.replace_and_mark(range, text, selected) {
            self.text_changed(window, cx);
        }
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (line, _) = self.painted_line()?;
        let range = self.digits.clamp(&range);
        Some(Bounds::from_corners(
            point(
                element_bounds.left() + line.x_for_index(range.start),
                element_bounds.top(),
            ),
            point(
                element_bounds.left() + line.x_for_index(range.end),
                element_bounds.bottom(),
            ),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        element_bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range, element_bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let (line, bounds) = self.painted_line()?;
        let local = bounds.localize(&point)?;
        Some(line.closest_index_for_x(local.x))
    }

    fn text_input_configuration(
        &mut self,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> TextInputConfiguration {
        TextInputConfiguration {
            input_action: TextInputAction::Done,
            ..TextInputConfiguration::default()
        }
    }
}

/// The editable text of `input`, in the text style it inherits: the selection on the
/// accent color, the composition underlined, and a caret while it has focus.
#[derive(IntoElement)]
pub struct NumberField {
    input: Entity<NumberInput>,
    theme: &'static Theme,
}

impl NumberField {
    pub const fn new(input: Entity<NumberInput>, theme: &'static Theme) -> Self {
        Self { input, theme }
    }
}

impl RenderOnce for NumberField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let input = &self.input;
        div()
            .track_focus(&input.focus_handle(cx))
            .key_context(KEY_CONTEXT)
            .cursor(CursorStyle::IBeam)
            .on_action(window.listener_for(input, NumberInput::backspace))
            .on_action(window.listener_for(input, NumberInput::delete))
            .on_action(window.listener_for(input, NumberInput::left))
            .on_action(window.listener_for(input, NumberInput::right))
            .on_action(window.listener_for(input, NumberInput::select_left))
            .on_action(window.listener_for(input, NumberInput::select_right))
            .on_action(window.listener_for(input, NumberInput::select_all))
            .on_action(window.listener_for(input, NumberInput::home))
            .on_action(window.listener_for(input, NumberInput::end))
            .on_action(window.listener_for(input, NumberInput::copy))
            .on_action(window.listener_for(input, NumberInput::cut))
            .on_action(window.listener_for(input, NumberInput::paste))
            .on_mouse_down(
                MouseButton::Left,
                window.listener_for(input, NumberInput::press),
            )
            .child(NumberText {
                input: self.input,
                theme: self.theme,
            })
    }
}

/// The text itself, as wide as it is plus the caret. It registers the platform input
/// handler while painted.
struct NumberText {
    input: Entity<NumberInput>,
    theme: &'static Theme,
}

impl Element for NumberText {
    type RequestLayoutState = Option<ShapedLine>;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let digits = &self.input.read(cx).digits;
        let style = window.text_style();
        let base = TextRun {
            len: 0,
            font: style.font(),
            color: style.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        // One run per stretch with the same look: selected or not, composed or not.
        let mut ends = [
            digits.selection.start,
            digits.selection.end,
            digits.marked.as_ref().map_or(0, |marked| marked.start),
            digits.marked.as_ref().map_or(0, |marked| marked.end),
            digits.text.len(),
        ];
        ends.sort_unstable();
        let mut start = 0;
        let mut runs = Vec::with_capacity(ends.len());
        for end in ends {
            if end <= start {
                continue;
            }
            let selected = digits.selection.start <= start && end <= digits.selection.end;
            let marked = digits
                .marked
                .as_ref()
                .is_some_and(|marked| marked.start <= start && end <= marked.end);
            runs.push(TextRun {
                len: end - start,
                color: if selected {
                    rgb(self.theme.on_accent).into()
                } else {
                    base.color
                },
                underline: marked.then(|| UnderlineStyle {
                    color: Some(base.color),
                    thickness: px(1.0),
                    wavy: false,
                }),
                ..base.clone()
            });
            start = end;
        }
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line =
            window
                .text_system()
                .shape_line(digits.text.clone().into(), font_size, &runs, None);

        let mut layout = Style::default();
        layout.size.width = (line.width + px(CARET_WIDTH)).into();
        layout.size.height = window.line_height().into();
        (window.request_layout(layout, [], cx), Some(line))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        line: &mut Self::RequestLayoutState,
        (): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(line) = line.take() else {
            return;
        };
        let input = self.input.read(cx);
        let focus_handle = input.focus_handle.clone();
        let selection = input.digits.selection.clone();
        let cursor = input.digits.cursor();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );

        let x = |offset: usize| bounds.left() + line.x_for_index(offset);
        if !selection.is_empty() {
            window.paint_quad(fill(
                Bounds::from_corners(
                    point(x(selection.start), bounds.top()),
                    point(x(selection.end), bounds.bottom()),
                ),
                rgb(self.theme.accent),
            ));
        }
        let line_height = bounds.size.height;
        if let Err(error) = line.paint(
            bounds.origin,
            line_height,
            TextAlign::Left,
            None,
            window,
            cx,
        ) {
            log::warn!("could not paint a number field: {error}");
        }
        if selection.is_empty() && focus_handle.is_focused(window) {
            window.paint_quad(fill(
                Bounds::new(
                    point(x(cursor), bounds.top()),
                    size(px(CARET_WIDTH), line_height),
                ),
                rgb(self.theme.text),
            ));
        }
        // Anywhere in the window, so a drag can run past the field.
        let input = self.input.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && input.read(cx).selecting {
                input.update(cx, |input, cx| input.drag(event, window, cx));
            }
        });
        let input = self.input.clone();
        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Bubble && input.read(cx).selecting {
                input.update(cx, |input, _| input.selecting = false);
            }
        });

        self.input.update(cx, |input, _| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digits(text: &str) -> Digits {
        let mut digits = Digits::new(20);
        digits.set(text);
        digits
    }

    #[test]
    fn typing_replaces_the_selected_value_and_keeps_only_digits() {
        let mut field = digits("42");
        assert!(field.replace(None, "7"));
        assert_eq!(field.text, "7");
        assert!(field.replace(None, "a1-2 "));
        assert_eq!(field.text, "712");
        assert_eq!(field.selection, 3..3);
    }

    #[test]
    fn text_without_digits_keeps_the_value_and_its_selection() {
        let mut field = digits("42");
        assert!(!field.replace(None, "seed"));
        assert_eq!(field.text, "42");
        assert_eq!(
            field.selection,
            0..2,
            "the next keystroke still replaces it"
        );
    }

    #[test]
    fn the_field_stops_at_its_length() {
        let mut field = digits("42");
        field.replace(None, &"9".repeat(25));
        assert_eq!(field.text.len(), 20);
        field.move_to(10);
        assert!(
            field.replace(None, "1"),
            "typing into a full field is no error"
        );
        assert_eq!(field.text, "9".repeat(20));
    }

    #[test]
    fn backspace_clears_a_selected_value_or_deletes_one_digit() {
        let mut field = digits("42");
        assert!(field.delete_backward());
        assert_eq!(field.text, "");
        assert!(!field.delete_backward(), "nothing left to delete");
        field.replace(None, "456");
        field.left();
        assert!(field.delete_backward());
        assert_eq!(field.text, "46");
        assert!(field.delete_forward());
        assert_eq!(field.text, "4");
        assert!(!field.delete_forward());
    }

    #[test]
    fn digits_insert_and_select_at_the_caret() {
        let mut field = digits("1234");
        field.left();
        assert_eq!(field.cursor(), 0, "left collapses a selection to its start");
        field.right();
        field.right();
        field.replace(None, "9");
        assert_eq!(field.text, "12934");
        field.select_to(1);
        assert_eq!((field.selection.clone(), field.reversed), (1..3, true));
        assert_eq!(field.selected_text(), "29");
        field.select_to(5);
        assert_eq!((field.selection.clone(), field.reversed), (3..5, false));
        field.right();
        assert_eq!(field.selection, 5..5);
    }

    #[test]
    fn a_composition_is_marked_until_it_is_committed() {
        let mut field = digits("10");
        field.move_to(1);
        assert!(field.replace_and_mark(None, "23", Some(2..2)));
        assert_eq!(field.text, "1230");
        assert_eq!(field.marked, Some(1..3));
        assert_eq!(field.selection, 3..3);
        assert!(
            field.replace(None, "4"),
            "committing replaces the composition"
        );
        assert_eq!(field.text, "140");
        assert_eq!(
            (field.marked.clone(), field.selection.clone()),
            (None, 2..2)
        );
    }

    #[test]
    fn ranges_from_the_platform_are_kept_within_the_text() {
        let mut field = digits("12");
        assert!(field.replace(Some(1..99), "5"));
        assert_eq!(field.text, "15");
        assert_eq!(field.clamp(&(7..9)), 2..2);
    }
}
