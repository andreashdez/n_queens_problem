//! The typed fields: the seed, the board size, and the solver settings. Click a
//! value to type a new one into the number input; ↑ and ↓ step it, Enter applies it,
//! and Esc cancels.

use gpui::{
    Context, Div, ElementId, Focusable, FontWeight, MouseButton, Role, SharedString, Stateful,
    Window, div, prelude::*, px, rgb,
};
use n_queens_problem::run::RunConfig;

use super::{
    LOCKED_TIP, MAX_BOARD_SIZE, MIN_BOARD_SIZE, NQueensApp,
    settings_panel::read_only,
    step_board_size,
    toolbar::{button_base, icons},
};
use crate::gui::{
    hints::Hinted,
    number_input::{Cancel, Confirm, Decrement, Increment, NumberField, NumberInput},
    settings::{Direction, Setting},
    theme::Theme,
    widgets::{control, group_digits},
};

/// The most digits a field takes: `u64::MAX`, the largest seed, has 20.
pub(super) const MAX_DIGITS: usize = 20;
/// The corner radius inside a field's border: its 6 px corners less the 1 px border.
const INNER_RADIUS: f32 = 5.0;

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

    const fn name(self) -> &'static str {
        match self {
            Self::Seed => "Seed",
            Self::Size => "Board size",
            Self::Setting(setting) => setting.label(),
        }
    }

    /// What clicking the value does, and what it takes.
    fn hint(self, config: &RunConfig) -> String {
        let mut hint = match self {
            Self::Seed => "Click to type a seed; the same seed gives the same run".to_owned(),
            Self::Size => format!(
                "Click to type a size, {MIN_BOARD_SIZE}–{}",
                group_digits(MAX_BOARD_SIZE)
            ),
            Self::Setting(setting) => format!(
                "Click to type a value, {} · default {}",
                setting.range(),
                setting.value(&RunConfig::new(config.solver, config.size, config.seed))
            ),
        };
        hint.push_str(" · ↑ ↓ step it while typing · changing it clears the board");
        hint
    }

    pub(super) fn disabled_reason(self, app: &NQueensApp) -> Option<&'static str> {
        if !app.is_idle() {
            Some(LOCKED_TIP)
        } else if self == Self::Setting(Setting::LocalSearchAttempts)
            && app.config.ga.local_search_rate == 0.0
        {
            Some("Set a local search rate above 0 % to change the number of tries")
        } else {
            None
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

    /// `config` with the typed `text` applied, or `None` when the field does not take it.
    fn applied(self, config: &RunConfig, text: &str) -> Option<RunConfig> {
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
        accepted.then_some(config)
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
        if field.disabled_reason(self).is_some() {
            return;
        }
        if self.editing != Some(field) {
            self.remember_focus(window, cx);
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
    fn step_edit(&self, direction: Direction, window: &Window, cx: &mut Context<Self>) {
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

    /// Applies the typed value, or flags it; the field's tooltip says what it takes.
    fn commit_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.editing else {
            return;
        };
        match field.applied(&self.config, self.field_input.read(cx).text()) {
            Some(config) => {
                self.end_edit(window, cx);
                self.update_config(|current| *current = config, cx);
            }
            None => self.field_input.update(cx, NumberInput::flag),
        }
        cx.notify();
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_edit(window, cx);
        cx.notify();
    }

    /// Hands focus back, unless it has already moved on, as with Tab.
    fn end_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        if self.field_input.focus_handle(cx).is_focused(window) {
            self.restore_focus(window, cx);
        }
    }

    /// When the field loses focus: keeps a value it takes, and drops any other.
    pub(super) fn finish_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.editing else {
            return;
        };
        if field
            .applied(&self.config, self.field_input.read(cx).text())
            .is_some()
        {
            self.commit_edit(window, cx);
        } else {
            self.cancel_edit(window, cx);
        }
    }

    /// The field and its buttons share a border, including focus and validation feedback.
    pub(super) fn render_field(
        &self,
        field: Field,
        shown: String,
        color: u32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        if !self.is_idle() {
            return read_only(shown.clone(), color)
                .when(is_long_seed(field, &shown), |value| {
                    value.text_size(px(12.0))
                })
                .debug_selector(move || field.name().to_owned());
        }
        let border = if self.editing != Some(field) {
            theme.button
        } else if self.field_input.read(cx).is_flagged() {
            theme.error
        } else {
            theme.accent
        };
        let value = self.field_value(field, shown, color, theme, cx);
        let group = div()
            .flex()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .items_center()
            .rounded_md()
            .border_1()
            .border_color(rgb(border))
            .bg(rgb(theme.background));
        let divider = || {
            div()
                .flex_shrink_0()
                .w(px(1.0))
                .h(px(16.0))
                .bg(rgb(theme.button_hover))
        };
        if field == Field::Seed {
            return group
                .child(value.rounded_l(px(INNER_RADIUS)))
                .child(divider())
                .child(
                    inner_button(theme, "new-seed", "Random seed", icons::SHUFFLE, true)
                        .rounded_r(px(INNER_RADIUS))
                        .hint(theme, "Pick a random seed (N)")
                        .on_click(cx.listener(|this, _, _, cx| this.new_seed(cx))),
                );
        }
        group
            .child(self.step_button(field, Direction::Down, theme, cx))
            .child(divider())
            .child(value)
            .child(divider())
            .child(self.step_button(field, Direction::Up, theme, cx))
    }

    /// The value, or the number input while it is being typed.
    fn field_value(
        &self,
        field: Field,
        shown: String,
        color: u32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let editing = self.editing == Some(field);
        let disabled = field.disabled_reason(self);
        // While typing, Tab stops at the number input inside instead.
        let stops = disabled.is_none() && !editing;
        let element = div().id(field.id());
        let element = control(element, theme, Role::SpinButton, field.name(), stops)
            .aria_value(shown.clone())
            .debug_selector(move || field.name().to_owned())
            .flex()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_sm()
            .when(is_long_seed(field, &shown), |value| {
                value.text_size(px(12.0))
            })
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(if disabled.is_some() {
                theme.disabled_text
            } else {
                color
            }));
        if let Some(reason) = disabled {
            return element.hint(theme, reason).child(shown);
        }
        let element = element
            .cursor_text()
            .when(!editing, |value| {
                value.hover(move |style| style.bg(rgb(theme.button)))
            })
            .hint(theme, field.hint(&self.config))
            .on_click(cx.listener(move |this, _, window, cx| this.start_edit(field, window, cx)));
        if !editing {
            return element.child(shown);
        }
        element
            // A press anywhere in the box places the caret instead of ending the edit.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event, window, cx| {
                    this.field_input
                        .update(cx, |input, cx| input.press(event, window, cx));
                }),
            )
            .on_action(cx.listener(|this, _: &Confirm, window, cx| this.commit_edit(window, cx)))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.cancel_edit(window, cx)))
            .on_action(cx.listener(|this, _: &Increment, window, cx| {
                this.step_edit(Direction::Up, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Decrement, window, cx| {
                this.step_edit(Direction::Down, window, cx);
            }))
            .child(NumberField::new(self.field_input.clone(), theme))
    }

    /// The `−` or `+` beside the board size or a setting. The seed has neither.
    fn step_button(
        &self,
        field: Field,
        direction: Direction,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let name = field.name();
        let disabled = field.disabled_reason(self);
        let (id, icon, action) = match direction {
            Direction::Down => ("decrease", icons::MINUS, "Decrease"),
            Direction::Up => ("increase", icons::PLUS, "Increase"),
        };
        let enabled = disabled.is_none()
            && match field {
                Field::Size => step_board_size(self.config.size, direction) != self.config.size,
                Field::Setting(setting) => setting.can_step(&self.config, direction),
                Field::Seed => unreachable!(),
            };
        let hint = match (disabled, enabled, field, direction) {
            (Some(reason), ..) => reason.to_owned(),
            (_, false, _, Direction::Down) => format!("{name} is at its minimum"),
            (_, false, _, Direction::Up) => format!("{name} is at its maximum"),
            (_, _, Field::Size, Direction::Down) => "Smaller board (↓ or −)".to_owned(),
            (_, _, Field::Size, Direction::Up) => "Larger board (↑ or =)".to_owned(),
            _ => format!("{action} {name}"),
        };
        inner_button(theme, id, format!("{action} {name}"), icon, enabled)
            .map(|button| match direction {
                Direction::Down => button.rounded_l(px(INNER_RADIUS)),
                Direction::Up => button.rounded_r(px(INNER_RADIUS)),
            })
            .debug_selector(move || format!("{id}-{name}"))
            .hint(theme, hint)
            .when(enabled, |button| {
                button.on_click(cx.listener(move |this, _, _, cx| match field {
                    Field::Size => this.resize(direction, cx),
                    Field::Setting(setting) => this.step_setting(setting, direction, cx),
                    Field::Seed => unreachable!(),
                }))
            })
    }
}

/// A button at one end of a field, inside its border. It is square where it meets the
/// value, so round only the corners at the field's end. Its hover color is the border's.
fn inner_button(
    theme: &'static Theme,
    id: &'static str,
    name: impl Into<SharedString>,
    icon: icons::Icon,
    enabled: bool,
) -> Stateful<Div> {
    let color = if enabled {
        theme.text
    } else {
        theme.disabled_text
    };
    button_base(theme, id, name, enabled)
        .h_full()
        .px(px(7.0))
        .rounded_none()
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(move |style| style.bg(rgb(theme.button)))
                .active(move |style| style.bg(rgb(theme.button_active)))
        })
        .child(icon.paint(color))
}

/// Reserve room for all 20 seed digits and the grouping spaces at minimum width.
fn is_long_seed(field: Field, shown: &str) -> bool {
    field == Field::Seed && shown.len() > 19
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
        assert_eq!(seed("712"), Some(712));
        assert_eq!(seed(&u64::MAX.to_string()), Some(u64::MAX));
        assert!(
            seed(&"9".repeat(MAX_DIGITS)).is_none(),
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
        assert_eq!(size("4"), Some(4));
        assert_eq!(size("5000"), Some(5_000));
        assert_eq!(size("1234"), Some(1_234), "any size, not only the steps");
        assert!(size("3").is_none());
        assert!(size("5001").is_none());
        assert!(size("70000").is_none(), "past u16");
        assert!(size("").is_none());
    }

    #[test]
    fn a_setting_takes_only_its_range() {
        let field = Field::Setting(Setting::MutationRate);
        assert_eq!(field.digits(&config()), "16");
        assert_eq!(field.applied(&config(), "250"), None);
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
