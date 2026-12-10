//! The typed fields: the seed, the board size, and the solver settings. Click a
//! value to type a new one; Enter applies it and Esc cancels.

use gpui::{Context, Div, ElementId, KeyDownEvent, Stateful, Window, div, prelude::*, px, rgb};
use n_queens_problem::run::RunConfig;

use super::{LOCKED_TIP, MAX_BOARD_SIZE, MIN_BOARD_SIZE, NQueensApp, keys::FIELD_CONTEXT};
use crate::gui::{
    settings::Setting,
    theme::Theme,
    widgets::{group_digits, tip},
};

/// The most digits a field takes: `u64::MAX`, the largest seed, has 20.
const MAX_DIGITS: usize = 20;

/// A value that can be typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Seed,
    Size,
    Setting(Setting),
}

impl Field {
    fn id(self) -> ElementId {
        match self {
            Self::Seed => "seed".into(),
            Self::Size => "size".into(),
            Self::Setting(setting) => ("setting", setting as usize).into(),
        }
    }

    /// The value as the field starts editing it.
    fn digits(self, config: &RunConfig) -> String {
        match self {
            Self::Seed => config.seed.to_string(),
            Self::Size => config.size.to_string(),
            Self::Setting(setting) => setting.digits(config),
        }
    }

    /// `config` with the typed `text` applied, or what the field takes instead.
    fn applied(self, config: &RunConfig, text: &str) -> Result<RunConfig, String> {
        let value = text.parse::<u64>().ok();
        let mut config = *config;
        let accepted = match self {
            Self::Seed => value.map(|seed| config.seed = seed).is_some(),
            Self::Size => value
                .and_then(|size| u16::try_from(size).ok())
                .filter(|size| (MIN_BOARD_SIZE..=MAX_BOARD_SIZE).contains(size))
                .map(|size| config.size = size)
                .is_some(),
            Self::Setting(setting) => value.is_some_and(|value| setting.set(&mut config, value)),
        };
        if accepted {
            return Ok(config);
        }
        Err(match self {
            Self::Seed => format!(
                "The seed is a whole number up to {}.",
                group_digits(u64::MAX)
            ),
            Self::Size => format!(
                "The board size is {}–{}.",
                MIN_BOARD_SIZE,
                group_digits(MAX_BOARD_SIZE)
            ),
            Self::Setting(setting) => format!("{} is {}.", setting.label(), setting.range()),
        })
    }
}

/// A value being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Draft {
    pub(super) field: Field,
    pub(super) text: String,
    /// Whether the whole text is selected, so typing replaces it.
    pub(super) selected: bool,
    /// Set when Enter was pressed on text the field does not take.
    pub(super) invalid: bool,
}

impl Draft {
    fn new(field: Field, config: &RunConfig) -> Self {
        Self {
            field,
            text: field.digits(config),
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
            if self.text.len() < MAX_DIGITS {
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
}

impl NQueensApp {
    /// Starts typing into `field`, unless a run holds the settings.
    pub(super) fn start_edit(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_idle() {
            return;
        }
        if self.draft.as_ref().is_none_or(|draft| draft.field != field) {
            self.draft = Some(Draft::new(field, &self.config));
        }
        self.field_focus.focus(window, cx);
        cx.notify();
    }

    /// Types into the field: digits, Backspace, ⌘V, Enter to apply, Esc to cancel.
    fn field_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        let keystroke = &event.keystroke;
        match keystroke.key.as_str() {
            "enter" => self.commit_edit(window, cx),
            "escape" => self.cancel_edit(window, cx),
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

    /// Applies the typed value, or flags it and says what the field takes.
    fn commit_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        match draft.field.applied(&self.config, &draft.text) {
            Ok(config) => {
                self.draft = None;
                self.focus_handle.focus(window, cx);
                self.update_config(|current| *current = config, cx);
            }
            Err(message) => {
                draft.invalid = true;
                self.show_notice(message, true, cx);
            }
        }
        cx.notify();
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// When the field loses focus: keeps a value it takes, and drops any other.
    pub(super) fn finish_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &self.draft else {
            return;
        };
        if draft.field.applied(&self.config, &draft.text).is_ok() {
            self.commit_edit(window, cx);
        } else {
            self.cancel_edit(window, cx);
        }
    }

    /// A value that turns into a text field when clicked, showing `shown` until then.
    /// While a run holds the settings, it is dimmed and ignores the pointer.
    pub(super) fn render_field(
        &self,
        field: Field,
        shown: String,
        color: u32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let draft = self.draft.as_ref().filter(|draft| draft.field == field);
        let border = match draft {
            None => theme.button,
            Some(draft) if draft.invalid => theme.error,
            Some(_) => theme.accent,
        };
        let element = div()
            .id(field.id())
            .px_2()
            .flex()
            .items_center()
            .rounded_md()
            .border_1()
            .border_color(rgb(border));
        if !self.is_idle() {
            return element
                .text_color(rgb(theme.disabled_text))
                .tooltip(tip(theme, LOCKED_TIP))
                .child(shown);
        }
        let hint = match field {
            Field::Seed => "Click to type a seed; the same seed gives the same run".to_owned(),
            Field::Size => format!(
                "Click to type a size, {MIN_BOARD_SIZE}–{}",
                group_digits(MAX_BOARD_SIZE)
            ),
            Field::Setting(setting) => format!("Click to type a value, {}", setting.range()),
        };
        let element = element
            .text_color(rgb(color))
            .cursor_text()
            .tooltip(tip(theme, hint))
            .on_click(cx.listener(move |this, _, window, cx| this.start_edit(field, window, cx)));
        match draft {
            None => element.child(shown),
            Some(draft) => {
                let text = div()
                    .child(draft.text.clone())
                    .when(draft.selected, |text| {
                        text.bg(rgb(theme.accent)).text_color(rgb(theme.on_accent))
                    });
                element
                    .track_focus(&self.field_focus)
                    .key_context(FIELD_CONTEXT)
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        this.field_key(event, window, cx);
                    }))
                    .child(text)
                    .child(div().w(px(1.5)).h(px(16.0)).bg(rgb(theme.text)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use n_queens_problem::Solver;

    use super::*;

    fn config() -> RunConfig {
        RunConfig::new(Solver::Ga, 8, 42)
    }

    #[test]
    fn typing_replaces_the_selected_value_and_keeps_only_digits() {
        let mut draft = Draft::new(Field::Seed, &config());
        draft.insert("7");
        assert_eq!(draft.text, "7");
        draft.insert("a1-2 ");
        assert_eq!(draft.text, "712");
        assert_eq!(
            Field::Seed
                .applied(&config(), &draft.text)
                .map(|config| config.seed),
            Ok(712)
        );
    }

    #[test]
    fn pasting_text_without_digits_keeps_the_value() {
        let mut draft = Draft::new(Field::Seed, &config());
        draft.insert("seed");
        assert_eq!(draft.text, "42");
        assert!(
            draft.selected,
            "the value stays selected for the next keystroke"
        );
    }

    #[test]
    fn the_field_stops_at_twenty_digits_and_rejects_seeds_past_u64() {
        let mut draft = Draft::new(Field::Seed, &config());
        draft.insert(&"9".repeat(25));
        assert_eq!(draft.text.len(), 20);
        assert!(
            Field::Seed.applied(&config(), &draft.text).is_err(),
            "twenty nines do not fit in a u64"
        );
        let applied = Field::Seed.applied(&config(), &u64::MAX.to_string());
        assert_eq!(applied.map(|config| config.seed), Ok(u64::MAX));
    }

    #[test]
    fn backspace_clears_a_selected_value_or_deletes_one_digit() {
        let mut draft = Draft::new(Field::Seed, &config());
        draft.backspace();
        assert_eq!(draft.text, "");
        draft.insert("45");
        draft.backspace();
        assert_eq!(draft.text, "4");
    }

    #[test]
    fn the_board_size_takes_the_supported_range() {
        let size = |text: &str| {
            Field::Size
                .applied(&config(), text)
                .map(|config| config.size)
        };
        assert_eq!(size("4"), Ok(4));
        assert_eq!(size("5000"), Ok(5_000));
        assert_eq!(size("1234"), Ok(1_234), "any size, not only the steps");
        assert!(size("3").is_err());
        assert!(size("5001").is_err());
        assert!(size("70000").is_err(), "past u16");
        assert!(size("").is_err());
    }

    #[test]
    fn a_rejected_setting_says_what_it_takes() {
        let field = Field::Setting(Setting::MutationRate);
        assert_eq!(Draft::new(field, &config()).text, "16");
        assert_eq!(
            field.applied(&config(), "250"),
            Err("Mutation rate is 0–100 %.".to_owned())
        );
        let applied = field.applied(&config(), "40").unwrap();
        assert_eq!(Setting::MutationRate.value(&applied), "40 %");
    }
}
