//! The typed fields: the seed, the board size, and the solver settings. Click a
//! value to type a new one into the number input; ↑ and ↓ step it, Enter applies it,
//! and Esc cancels.

use gpui::{
    Context, Div, ElementId, Focusable, MouseButton, Stateful, Window, div, prelude::*, rgb,
};
use n_queens_problem::run::RunConfig;

use super::{LOCKED_TIP, MAX_BOARD_SIZE, MIN_BOARD_SIZE, NQueensApp, step_board_size};
use crate::gui::{
    number_input::{Cancel, Confirm, Decrement, Increment, NumberField},
    settings::{Direction, Setting},
    theme::Theme,
    widgets::{group_digits, tip},
};

/// The most digits a field takes: `u64::MAX`, the largest seed, has 20.
pub(super) const MAX_DIGITS: usize = 20;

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

    /// The typed value one step `direction`, or the current value when the field does
    /// not take the typed one, stepped as the `−` and `+` buttons and shortcuts step it.
    /// `None` at the end of the range.
    fn stepped(self, config: &RunConfig, text: &str, direction: Direction) -> Option<RunConfig> {
        let mut config = self.applied(config, text).unwrap_or(*config);
        let stepped = match self {
            Self::Seed => match direction {
                Direction::Up => config.seed.checked_add(1),
                Direction::Down => config.seed.checked_sub(1),
            }
            .map(|seed| config.seed = seed)
            .is_some(),
            Self::Size => {
                let size = step_board_size(config.size, direction);
                let changed = size != config.size;
                config.size = size;
                changed
            }
            Self::Setting(setting) => setting.step(&mut config, direction),
        };
        stepped.then_some(config)
    }
}

impl NQueensApp {
    /// Starts typing into `field`, its value selected, unless a run holds the settings.
    pub(super) fn start_edit(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_idle() {
            return;
        }
        if self.editing != Some(field) {
            self.editing = Some(field);
            let digits = field.digits(&self.config);
            self.field_input
                .update(cx, |input, cx| input.set_text(&digits, cx));
        }
        self.field_input.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Steps the typed value with ↑ or ↓, keeping the edit open and the new value
    /// selected; Enter still applies it.
    fn step_edit(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.editing else {
            return;
        };
        let Some(config) = field.stepped(&self.config, self.field_input.read(cx).text(), direction)
        else {
            window.play_system_bell();
            return;
        };
        let digits = field.digits(&config);
        self.field_input
            .update(cx, |input, cx| input.set_text(&digits, cx));
        cx.notify();
    }

    /// Applies the typed value, or flags it and says what the field takes.
    fn commit_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.editing else {
            return;
        };
        match field.applied(&self.config, self.field_input.read(cx).text()) {
            Ok(config) => {
                self.editing = None;
                self.focus_handle.focus(window, cx);
                self.update_config(|current| *current = config, cx);
            }
            Err(message) => {
                self.field_input.update(cx, |input, cx| input.flag(cx));
                self.show_notice(message, true, cx);
            }
        }
        cx.notify();
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// When the field loses focus: keeps a value it takes, and drops any other.
    pub(super) fn finish_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.editing else {
            return;
        };
        if field
            .applied(&self.config, self.field_input.read(cx).text())
            .is_ok()
        {
            self.commit_edit(window, cx);
        } else {
            self.cancel_edit(window, cx);
        }
    }

    /// A value that turns into a text field when clicked, showing `shown` until then,
    /// in the side panel dropdowns' smaller text. While a run holds the settings, it is
    /// dimmed and ignores the pointer.
    pub(super) fn render_field(
        &self,
        field: Field,
        shown: String,
        color: u32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let editing = self.editing == Some(field);
        let border = if !editing {
            theme.button
        } else if self.field_input.read(cx).is_flagged() {
            theme.error
        } else {
            theme.accent
        };
        let element = div()
            .id(field.id())
            .px_2()
            .text_sm()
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
        let mut hint = match field {
            Field::Seed => "Click to type a seed; the same seed gives the same run".to_owned(),
            Field::Size => format!(
                "Click to type a size, {MIN_BOARD_SIZE}–{}",
                group_digits(MAX_BOARD_SIZE)
            ),
            Field::Setting(setting) => format!(
                "Click to type a value, {} · shown in blue when it differs from the default",
                setting.range()
            ),
        };
        hint.push_str(" · ↑ ↓ step it while typing · changing it clears the board");
        let element = element
            .text_color(rgb(color))
            .cursor_text()
            .tooltip(tip(theme, hint))
            .on_click(cx.listener(move |this, _, window, cx| this.start_edit(field, window, cx)));
        if editing {
            element
                // A press anywhere in the box places the caret instead of ending the edit.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event, window, cx| {
                        this.field_input
                            .update(cx, |input, cx| input.press(event, window, cx));
                    }),
                )
                .on_action(
                    cx.listener(|this, _: &Confirm, window, cx| this.commit_edit(window, cx)),
                )
                .on_action(cx.listener(|this, _: &Cancel, window, cx| this.cancel_edit(window, cx)))
                .on_action(cx.listener(|this, _: &Increment, window, cx| {
                    this.step_edit(Direction::Up, window, cx);
                }))
                .on_action(cx.listener(|this, _: &Decrement, window, cx| {
                    this.step_edit(Direction::Down, window, cx);
                }))
                .child(NumberField::new(self.field_input.clone(), theme))
        } else {
            element.child(shown)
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
    fn seeds_take_every_u64_and_no_more() {
        let seed = |text: &str| {
            Field::Seed
                .applied(&config(), text)
                .map(|config| config.seed)
        };
        assert_eq!(seed("712"), Ok(712));
        assert_eq!(seed(&u64::MAX.to_string()), Ok(u64::MAX));
        assert!(
            seed(&"9".repeat(MAX_DIGITS)).is_err(),
            "twenty nines do not fit in a u64"
        );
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
        assert_eq!(field.digits(&config()), "16");
        assert_eq!(
            field.applied(&config(), "250"),
            Err("Mutation rate is 0–100 %.".to_owned())
        );
        let applied = field.applied(&config(), "40").unwrap();
        assert_eq!(Setting::MutationRate.value(&applied), "40 %");
    }

    #[test]
    fn arrows_step_the_typed_value_as_the_buttons_do() {
        let stepped =
            |field: Field, text: &str, direction| field.stepped(&config(), text, direction);
        let seed = |text: &str, direction| stepped(Field::Seed, text, direction).map(|c| c.seed);
        assert_eq!(seed("712", Direction::Up), Some(713));
        assert_eq!(seed("712", Direction::Down), Some(711));
        assert_eq!(seed("0", Direction::Down), None);
        assert_eq!(seed(&u64::MAX.to_string(), Direction::Up), None);

        let size = |text: &str, direction| stepped(Field::Size, text, direction).map(|c| c.size);
        assert_eq!(size("1234", Direction::Up), Some(1_300));
        assert_eq!(size("1234", Direction::Down), Some(1_200));
        assert_eq!(size("5000", Direction::Up), None);
        assert_eq!(
            size("3", Direction::Up),
            Some(9),
            "steps from 8, the current size"
        );

        let rate = Field::Setting(Setting::MutationRate);
        let applied = stepped(rate, "40", Direction::Up).unwrap();
        assert_eq!(Setting::MutationRate.value(&applied), "45 %");
        let mut current = config();
        Setting::MutationRate.step(&mut current, Direction::Up);
        assert_eq!(stepped(rate, "250", Direction::Up), Some(current));
    }
}
