//! The seed field: click the seed to type a new one.

use gpui::{Context, KeyDownEvent, Window, div, prelude::*, px, rgb};

use super::{NQueensApp, keys::SEED_CONTEXT};
use crate::gui::theme::Theme;

/// The most digits a seed can have: `u64::MAX` has 20.
const MAX_SEED_DIGITS: usize = 20;

/// A seed being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SeedDraft {
    pub(super) text: String,
    /// Whether the whole text is selected, so typing replaces it.
    pub(super) selected: bool,
    /// Set when Enter was pressed on text that is not a valid seed.
    pub(super) invalid: bool,
}

impl SeedDraft {
    fn new(seed: u64) -> Self {
        Self {
            text: seed.to_string(),
            selected: true,
            invalid: false,
        }
    }

    /// Types the digits in `typed`, ignoring anything else and digits past the 20th.
    /// Text without digits, such as a pasted word, leaves the field as it was.
    fn insert(&mut self, typed: &str) {
        let mut digits = typed.chars().filter(char::is_ascii_digit).peekable();
        if digits.peek().is_none() {
            return;
        }
        if self.selected {
            self.text.clear();
            self.selected = false;
        }
        for digit in digits {
            if self.text.len() < MAX_SEED_DIGITS {
                self.text.push(digit);
            }
        }
        self.invalid = false;
    }

    fn backspace(&mut self) {
        if self.selected {
            self.text.clear();
            self.selected = false;
        } else {
            self.text.pop();
        }
        self.invalid = false;
    }

    fn seed(&self) -> Option<u64> {
        self.text.parse().ok()
    }
}

impl NQueensApp {
    pub(super) fn start_seed_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.seed_draft.is_none() {
            self.seed_draft = Some(SeedDraft::new(self.config.seed));
        }
        self.seed_focus.focus(window);
        cx.notify();
    }

    /// Types into the seed field: digits, Backspace, ⌘V, Enter to apply, Esc to cancel.
    fn seed_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.seed_draft else {
            return;
        };
        let keystroke = &event.keystroke;
        match keystroke.key.as_str() {
            "enter" => self.commit_seed(window, cx),
            "escape" => self.cancel_seed_edit(window, cx),
            "backspace" => draft.backspace(),
            "v" if keystroke.modifiers.platform => {
                let pasted = cx
                    .read_from_clipboard()
                    .and_then(|item| item.text())
                    .unwrap_or_default();
                draft.insert(&pasted);
            }
            key if !keystroke.modifiers.modified()
                && key.len() == 1
                && key.chars().all(|key| key.is_ascii_digit()) =>
            {
                draft.insert(key);
            }
            // Leave other keys, such as ⌘Q, to the rest of the window.
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Applies the typed seed, or flags it if it is not a whole number that fits.
    fn commit_seed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.seed_draft else {
            return;
        };
        match draft.seed() {
            Some(seed) => {
                self.seed_draft = None;
                self.focus_handle.focus(window);
                self.update_config(|config| config.seed = seed, cx);
            }
            None => draft.invalid = true,
        }
        cx.notify();
    }

    fn cancel_seed_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.seed_draft = None;
        self.focus_handle.focus(window);
        cx.notify();
    }

    /// When the field loses focus: keeps a valid typed seed, and drops an invalid one.
    pub(super) fn finish_seed_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.seed_draft.as_ref().map(SeedDraft::seed) {
            None => {}
            Some(Some(_)) => self.commit_seed(window, cx),
            Some(None) => self.cancel_seed_edit(window, cx),
        }
    }

    /// The seed, which turns into a text field when clicked.
    pub(super) fn render_seed_field(
        &self,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let border = match &self.seed_draft {
            None => theme.button,
            Some(draft) if draft.invalid => theme.error,
            Some(_) => theme.accent,
        };
        let field = div()
            .id("seed")
            .track_focus(&self.seed_focus)
            .key_context(SEED_CONTEXT)
            .w(px(184.0))
            .h(px(28.0))
            .px_2()
            .flex()
            .items_center()
            .rounded_md()
            .border_1()
            .border_color(rgb(border))
            .cursor_text()
            .on_click(cx.listener(|this, _, window, cx| this.start_seed_edit(window, cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.seed_key(event, window, cx);
            }));
        match &self.seed_draft {
            None => field.child(self.config.seed.to_string()),
            Some(draft) => {
                let text = div()
                    .child(draft.text.clone())
                    .when(draft.selected, |text| {
                        text.bg(rgb(theme.accent)).text_color(rgb(theme.on_accent))
                    });
                field
                    .child(text)
                    .child(div().w(px(1.5)).h(px(16.0)).bg(rgb(theme.text)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_replaces_the_selected_seed_and_keeps_only_digits() {
        let mut draft = SeedDraft::new(42);
        draft.insert("7");
        assert_eq!(draft.text, "7");
        draft.insert("a1-2 ");
        assert_eq!(draft.text, "712");
        assert_eq!(draft.seed(), Some(712));
    }

    #[test]
    fn pasting_text_without_digits_keeps_the_seed() {
        let mut draft = SeedDraft::new(42);
        draft.insert("seed");
        assert_eq!(draft.text, "42");
        assert!(
            draft.selected,
            "the seed stays selected for the next keystroke"
        );
    }

    #[test]
    fn the_field_stops_at_twenty_digits_and_flags_seeds_past_u64() {
        let mut draft = SeedDraft::new(0);
        draft.insert(&"9".repeat(25));
        assert_eq!(draft.text.len(), 20);
        assert_eq!(draft.seed(), None, "twenty nines do not fit in a u64");

        let mut draft = SeedDraft::new(0);
        draft.insert(&u64::MAX.to_string());
        assert_eq!(draft.seed(), Some(u64::MAX));
    }

    #[test]
    fn backspace_clears_a_selected_seed_or_deletes_one_digit() {
        let mut draft = SeedDraft::new(123);
        draft.backspace();
        assert_eq!(draft.text, "");
        draft.insert("45");
        draft.backspace();
        assert_eq!(draft.text, "4");
    }
}
