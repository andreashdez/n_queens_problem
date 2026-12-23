//! A single-line field on gpui's platform text input. Numeric settings accept only
//! ASCII digits; preset names use the same editing and composition support with
//! Unicode text. The platform uses UTF-16 offsets; the buffer and painter use bytes.
//!
//! [`NumberInput`] holds the text and the selection; [`NumberField`] draws it and
//! routes the editing keys and the pointer to it. Enter and Esc dispatch [`Confirm`]
//! and [`Cancel`], and ↑ and ↓ dispatch [`Increment`] and [`Decrement`], for the
//! field's owner to handle: only it knows the value's steps.

use std::{borrow::Cow, ops::Range};

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, FocusHandle, Focusable, GlobalElementId,
    InspectorElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Role, ShapedLine, Style, TextAlign, TextInputAction,
    TextInputConfiguration, TextRun, UTF16Selection, UnderlineStyle, Window, div, fill, point,
    prelude::*, px, rgb, size,
};

use super::{command_key::CommandKey, theme::Theme};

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
pub fn key_bindings(command_key: CommandKey) -> impl Iterator<Item = KeyBinding> {
    let context = Some(KEY_CONTEXT);
    let key = |command, control| command_key.pick(command, control);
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
        KeyBinding::new(key("cmd-a", "ctrl-a"), SelectAll, context),
        KeyBinding::new("home", Home, context),
        KeyBinding::new(key("cmd-left", "ctrl-home"), Home, context),
        KeyBinding::new("end", End, context),
        KeyBinding::new(key("cmd-right", "ctrl-end"), End, context),
        KeyBinding::new(key("cmd-c", "ctrl-c"), Copy, context),
        KeyBinding::new(key("cmd-x", "ctrl-x"), Cut, context),
        // A browser shows the clipboard only to its own paste command, which hands the
        // text to the field. Taking the key would stop that command.
        #[cfg(not(target_family = "wasm"))]
        KeyBinding::new(key("cmd-v", "ctrl-v"), Paste, context),
    ]
    .into_iter()
}

/// Convert a platform offset to a byte boundary, rounding down inside a surrogate pair.
fn byte_offset(text: &str, mut utf16: usize) -> usize {
    for (index, ch) in text.char_indices() {
        let Some(remaining) = utf16.checked_sub(ch.len_utf16()) else {
            return index;
        };
        utf16 = remaining;
    }
    text.len()
}

fn byte_range(text: &str, range: &Range<usize>) -> Range<usize> {
    let end = byte_offset(text, range.end);
    byte_offset(&text[..end], range.start)..end
}

/// The text and its selection, as byte offsets at character boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TextBuffer {
    text: String,
    max_len: usize,
    numbers_only: bool,
    selection: Range<usize>,
    /// Whether the caret is at the selection's start, as after selecting leftwards.
    reversed: bool,
    /// The part of the text an input method is still composing.
    marked: Option<Range<usize>>,
}

impl TextBuffer {
    const fn new(max_len: usize) -> Self {
        Self {
            text: String::new(),
            max_len,
            numbers_only: true,
            selection: 0..0,
            reversed: false,
            marked: None,
        }
    }

    /// Replaces the text and selects all of it, so the next keystroke replaces it.
    fn set(&mut self, text: &str) {
        self.text.clear();
        self.text.extend(
            text.chars()
                .filter(|ch| !self.numbers_only || ch.is_ascii_digit())
                .take(self.max_len),
        );
        self.marked = None;
        self.select_all();
    }

    fn utf16_offset(&self, byte: usize) -> usize {
        self.text[..byte].encode_utf16().count()
    }

    fn utf16_range(&self, bytes: &Range<usize>) -> Range<usize> {
        self.utf16_offset(bytes.start)..self.utf16_offset(bytes.end)
    }

    fn previous(&self) -> usize {
        self.text
            .floor_char_boundary(self.cursor().saturating_sub(1))
    }

    fn next(&self) -> usize {
        self.text.ceil_char_boundary(self.cursor() + 1)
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

    /// The platform supplies UTF-16 ranges, possibly beyond the end of the buffer.
    fn clamp(&self, range: &Range<usize>) -> Range<usize> {
        byte_range(&self.text, range)
    }

    fn move_to(&mut self, offset: usize) {
        let offset = self.text.floor_char_boundary(offset);
        self.selection = offset..offset;
        self.reversed = false;
    }

    /// Moves the caret to `offset`, keeping the other end of the selection.
    fn select_to(&mut self, offset: usize) {
        let offset = self.text.floor_char_boundary(offset);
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

    /// Collapses a selection to its left end, or else moves one character left.
    fn left(&mut self) {
        if self.selection.is_empty() {
            self.move_to(self.previous());
        } else {
            self.move_to(self.selection.start);
        }
    }

    /// Collapses a selection to its right end, or else moves one character right.
    fn right(&mut self) {
        if self.selection.is_empty() {
            self.move_to(self.next());
        } else {
            self.move_to(self.selection.end);
        }
    }

    /// Replaces the platform range, composition or selection. A paste into a name
    /// must fit as a whole; never silently save a truncated or multi-line name.
    fn splice(&mut self, range: Option<Range<usize>>, typed: &str) -> Option<Range<usize>> {
        let range = range
            .map(|range| self.clamp(&range))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection.clone());
        let replacement = if self.numbers_only {
            let room = self.max_len - (self.text.len() - range.len());
            if typed.bytes().all(|byte| byte.is_ascii_digit()) {
                Cow::Borrowed(&typed[..room.min(typed.len())])
            } else {
                let digits = typed.chars().filter(char::is_ascii_digit);
                digits.clone().next()?;
                Cow::Owned(digits.take(room).collect::<String>())
            }
        } else {
            let kept =
                self.text[..range.start].chars().count() + self.text[range.end..].chars().count();
            if typed.chars().nth(self.max_len - kept).is_some()
                || typed.chars().any(char::is_control)
            {
                return None;
            }
            Cow::Borrowed(typed)
        };
        self.text.replace_range(range.clone(), &replacement);
        self.marked = None;
        Some(range.start..range.start + replacement.len())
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

    /// Like [`Self::replace`], but marks the text as being composed and selects
    /// `selected` within it.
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
            let selection = byte_range(&self.text[inserted.clone()], &selected);
            inserted.start + selection.start..inserted.start + selection.end
        });
        self.reversed = false;
        self.marked = (len > 0).then_some(inserted);
        true
    }

    /// Deletes the selection, else the character before the caret. Returns whether there
    /// was anything to delete.
    fn delete_backward(&mut self) -> bool {
        if self.selection.is_empty() {
            let cursor = self.cursor();
            if cursor == 0 {
                return false;
            }
            self.select_to(self.previous());
        }
        self.replace(None, "")
    }

    /// Deletes the selection, else the character after the caret. Returns whether there
    /// was anything to delete.
    fn delete_forward(&mut self) -> bool {
        if self.selection.is_empty() {
            let cursor = self.cursor();
            if cursor == self.text.len() {
                return false;
            }
            self.select_to(self.next());
        }
        self.replace(None, "")
    }

    fn selected_text(&self) -> &str {
        &self.text[self.selection.clone()]
    }
}

/// A single-line input, numeric by default.
pub struct NumberInput {
    focus_handle: FocusHandle,
    buffer: TextBuffer,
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
            focus_handle: cx.focus_handle().tab_stop(true),
            buffer: TextBuffer::new(max_len),
            flagged: false,
            selecting: false,
            last_layout: None,
            last_bounds: None,
        }
    }

    /// A preset name, accepting up to `max_len` characters on one line.
    pub fn name(max_len: usize, cx: &Context<Self>) -> Self {
        let mut input = Self::new(max_len, cx);
        input.buffer.numbers_only = false;
        input
    }

    pub fn text(&self) -> &str {
        &self.buffer.text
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
        self.buffer.set(text);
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
        if self.buffer.delete_backward() {
            self.text_changed(window, cx);
        } else {
            window.play_system_bell();
        }
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.buffer.delete_forward() {
            self.text_changed(window, cx);
        } else {
            window.play_system_bell();
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.left();
        self.selection_changed(window, cx);
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.right();
        self.selection_changed(window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.select_to(self.buffer.previous());
        self.selection_changed(window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.select_to(self.buffer.next());
        self.selection_changed(window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.select_all();
        self.selection_changed(window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_to(0);
        self.selection_changed(window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.move_to(self.buffer.text.len());
        self.selection_changed(window, cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.buffer.selection.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.buffer.selected_text().to_owned(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.buffer.selection.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.buffer.selected_text().to_owned(),
            ));
            self.buffer.replace(None, "");
            self.text_changed(window, cx);
        }
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    /// Places the caret at the pointer; shift extends the selection, and a double
    /// click selects the whole number. An owner drawing the field inside a larger box
    /// can pass it presses on the rest of the box.
    pub fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Keep the window from taking focus, which would end the edit.
        cx.stop_propagation();
        if event.click_count > 1 {
            self.buffer.select_all();
        } else {
            let offset = self.offset_at(event.position);
            if event.modifiers.shift {
                self.buffer.select_to(offset);
            } else {
                self.buffer.move_to(offset);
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
            self.buffer.select_to(self.offset_at(event.position));
            self.selection_changed(window, cx);
        }
    }

    /// The offset nearest `position`'s x in the text as last painted; the field is one
    /// line, so presses above or below it count too.
    fn offset_at(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(line)) = (self.last_bounds, self.last_layout.as_ref()) else {
            return self.buffer.text.len();
        };
        line.closest_index_for_x(position.x - bounds.left())
    }

    /// The current text as last painted, if it has been painted since it changed.
    fn painted_line(&self) -> Option<(&ShapedLine, Bounds<Pixels>)> {
        let line = self.last_layout.as_ref()?;
        (line.text.as_ref() == self.buffer.text).then_some((line, self.last_bounds?))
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
        let range = self.buffer.clamp(&range);
        let text = self.buffer.text[range.clone()].to_owned();
        *adjusted_range = Some(self.buffer.utf16_range(&range));
        Some(text)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.buffer.utf16_range(&self.buffer.selection),
            reversed: self.buffer.reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.selection = self.buffer.clamp(&range);
        self.buffer.reversed = false;
        self.selection_changed(window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.buffer.text.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.buffer
            .marked
            .as_ref()
            .map(|range| self.buffer.utf16_range(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.marked = None;
        self.text_changed(window, cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.buffer.replace(range, text) {
            self.text_changed(window, cx);
        } else if !self.buffer.numbers_only {
            self.flag(cx);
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
        if self.buffer.replace_and_mark(range, text, selected) {
            self.text_changed(window, cx);
        } else if !self.buffer.numbers_only {
            self.flag(cx);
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
        let range = self.buffer.clamp(&range);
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
        Some(self.buffer.utf16_offset(line.closest_index_for_x(local.x)))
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
        let buffer = &input.read(cx).buffer;
        let (name, numbers_only) = if buffer.numbers_only {
            ("New value", true)
        } else {
            ("Name", false)
        };
        div()
            .id("text-input")
            .role(Role::TextInput)
            .aria_label(name)
            .aria_value(buffer.text.clone())
            .track_focus(&input.focus_handle(cx))
            .when(!numbers_only, |field| field.w_full().overflow_hidden())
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
        let digits = &self.input.read(cx).buffer;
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
        layout.size.width = if digits.numbers_only {
            (line.width + px(CARET_WIDTH)).into()
        } else {
            gpui::relative(1.0).into()
        };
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
        let selection = input.buffer.selection.clone();
        let cursor = input.buffer.cursor();
        // Scroll a long name just far enough to keep the caret in view.
        let mut bounds = bounds;
        if !input.buffer.numbers_only {
            let hidden =
                (line.x_for_index(cursor) + px(CARET_WIDTH) - bounds.size.width).max(px(0.0));
            bounds.origin.x -= hidden;
            bounds.size.width += hidden;
        }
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
            log::warn!("could not paint an input field: {error}");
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

    fn digits(text: &str) -> TextBuffer {
        let mut digits = TextBuffer::new(20);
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
    fn names_edit_whole_characters_and_translate_composition_ranges() {
        let mut field = TextBuffer {
            numbers_only: false,
            ..TextBuffer::new(8)
        };
        field.set("aé𝄞b");
        field.right();
        field.left();
        assert_eq!(field.utf16_offset(field.cursor()), 4);
        assert!(field.delete_backward());
        assert_eq!(field.text, "aéb");
        assert!(field.replace_and_mark(Some(1..2), "𝄞é", Some(2..3)));
        assert_eq!(field.selected_text(), "é");
        assert_eq!(field.utf16_range(field.marked.as_ref().unwrap()), 1..4);
        assert!(field.replace(None, "森"));
        assert!(field.delete_forward());
        assert_eq!(field.text, "a森");
    }

    #[test]
    fn rejected_name_pastes_preserve_the_selection() {
        let mut field = TextBuffer {
            numbers_only: false,
            ..TextBuffer::new(4)
        };
        field.set("old");
        assert!(!field.replace(None, "abcde"));
        assert!(!field.replace(None, "a\nb"));
        assert_eq!(field.selected_text(), "old");
        assert!(field.replace(None, "été!"));
        assert_eq!(field.text, "été!");
    }

    #[test]
    fn ranges_from_the_platform_are_kept_within_the_text() {
        let mut field = digits("12");
        assert!(field.replace(Some(1..99), "5"));
        assert_eq!(field.text, "15");
        assert_eq!(field.clamp(&(7..9)), 2..2);
    }
}
