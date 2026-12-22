//! Named snapshots in the preset picker. Only applying a snapshot changes the
//! board; naming, renaming and deleting one leave even a finished run alone.

use gpui::{
    Context, Div, Entity, FocusHandle, Focusable, FontWeight, MouseButton, ScrollHandle,
    SharedString, Window, div, prelude::*, px, rgb, rgba,
};
use n_queens_problem::run::RunConfig;

use super::{
    Dropdown, MAX_BOARD_SIZE, MIN_BOARD_SIZE, NQueensApp, Row,
    keys::actions::{FocusNext, FocusPrevious},
    settings_panel::{picker, read_only, row},
    solver_label,
    toolbar::{icons, tool_button},
};
use crate::gui::{
    number_input::{Cancel, Confirm, NumberField, NumberInput},
    presets::Preset,
    store::{SavedConfig, SavedPreset},
    theme::Theme,
    widgets::{board_size, button, label, option_button, tip},
};

const MAX_NAME: usize = 32;
const NAME_LIMIT: &str = "Use one line of up to 32 characters.";
const UNNAMED: &str = "Custom";

struct NamedPreset {
    name: SharedString,
    config: RunConfig,
}

impl NamedPreset {
    const fn with_seed(&self, seed: u64) -> RunConfig {
        RunConfig {
            seed,
            ..self.config
        }
    }
}

struct Dialog {
    kind: DialogKind,
    /// The dialog itself, so Tab can stay inside it.
    focus: FocusHandle,
}

enum DialogKind {
    Name {
        /// `None` for Save as, otherwise the custom preset being renamed.
        index: Option<usize>,
        input: Entity<NumberInput>,
    },
    Delete {
        index: usize,
    },
}

pub(super) struct CustomPresets {
    items: Vec<NamedPreset>,
    /// Multiple presets can have identical settings. Prefer the one just chosen.
    preferred: Option<usize>,
    dialog: Option<Dialog>,
    pub(super) scroll: ScrollHandle,
}

impl CustomPresets {
    pub(super) fn from_saved(saved: &[SavedPreset]) -> Self {
        let mut presets = Self {
            items: Vec::with_capacity(saved.len()),
            preferred: None,
            dialog: None,
            scroll: ScrollHandle::new(),
        };
        for entry in saved {
            let name = entry.name.trim();
            if presets.name_error(name, None).is_none() {
                presets.items.push(NamedPreset {
                    name: name.to_owned().into(),
                    config: entry.config.config(MIN_BOARD_SIZE..=MAX_BOARD_SIZE),
                });
            }
        }
        presets
    }

    pub(super) fn saved(&self) -> Vec<SavedPreset> {
        self.items
            .iter()
            .map(|item| SavedPreset {
                name: item.name.to_string(),
                config: SavedConfig::from(&item.config),
            })
            .collect()
    }

    pub(super) const fn len(&self) -> usize {
        self.items.len()
    }

    pub(super) const fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// Check trimmed names on both load and edit. A case-only rename is fine.
    fn name_error(&self, name: &str, index: Option<usize>) -> Option<&'static str> {
        if name.is_empty() {
            return Some("Enter a preset name.");
        }
        if name.chars().nth(MAX_NAME).is_some() || name.chars().any(char::is_control) {
            return Some(NAME_LIMIT);
        }
        let matches = |other: &str| {
            name.chars()
                .flat_map(char::to_lowercase)
                .eq(other.chars().flat_map(char::to_lowercase))
        };
        if matches(UNNAMED) || Preset::ALL.iter().any(|preset| matches(preset.name())) {
            return Some("That name is reserved. Choose another name.");
        }
        self.items
            .iter()
            .enumerate()
            .any(|(i, item)| Some(i) != index && matches(&item.name))
            .then_some("A preset with that name already exists.")
    }

    fn input_error(&self, input: &NumberInput, index: Option<usize>) -> Option<&'static str> {
        if input.is_flagged() {
            Some(NAME_LIMIT)
        } else {
            self.name_error(input.text().trim(), index)
        }
    }

    fn remove(&mut self, index: usize) {
        self.items.remove(index);
        self.preferred = self
            .preferred
            .and_then(|selected| match selected.cmp(&index) {
                std::cmp::Ordering::Less => Some(selected),
                std::cmp::Ordering::Equal => None,
                std::cmp::Ordering::Greater => Some(selected - 1),
            });
    }
}

impl NQueensApp {
    pub(super) fn matching_preset_row(&self) -> Option<usize> {
        let presets = &self.custom_presets;
        let matches = |item: &NamedPreset| item.with_seed(self.config.seed) == self.config;
        let first = Preset::ALL.len();
        if let Some(index) = presets.preferred
            && matches(&presets.items[index])
        {
            return Some(first + index);
        }
        if let Some(builtin) = Preset::matching(&self.config) {
            return Preset::ALL.iter().position(|preset| *preset == builtin);
        }
        presets.items.iter().position(matches).map(|i| first + i)
    }

    pub(super) fn choose_builtin(&mut self, preset: Preset, cx: &mut Context<Self>) {
        if self.custom_presets.preferred.take().is_some() {
            cx.notify();
        }
        self.apply_preset(preset, cx);
    }

    pub(super) fn choose_preset_row(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(&preset) = Preset::ALL.get(row) {
            self.choose_builtin(preset, cx);
        } else {
            let index = row - Preset::ALL.len();
            let config = self.custom_presets.items[index].with_seed(self.config.seed);
            self.custom_presets.preferred = Some(index);
            self.update_config(|current| *current = config, cx);
        }
    }

    pub(super) fn render_preset_picker(&self, theme: &'static Theme, cx: &Context<Self>) -> Div {
        let current = self.matching_preset_row().map_or_else(
            || SharedString::from(UNNAMED),
            |row| {
                Preset::ALL.get(row).map_or_else(
                    || {
                        self.custom_presets.items[row - Preset::ALL.len()]
                            .name
                            .clone()
                    },
                    |preset| preset.name().into(),
                )
            },
        );
        if !self.is_idle() {
            return row(theme, "Preset", read_only(current, theme.text));
        }
        let which = match self.dropdown.map(|open| open.which) {
            Some(menu @ Dropdown::ManagePreset(_)) => menu,
            _ => Dropdown::Presets,
        };
        let toggle = picker(
            theme,
            "preset-picker",
            "Preset",
            current,
            self.is_open(which),
        )
        .debug_selector(|| "Preset picker".to_owned());
        let hint = "Set the solver, size and settings, keeping the seed";
        let toggle = if let Dropdown::ManagePreset(index) = which {
            let actions = ["Rename…", "Delete…"].into_iter().map(|name| Row {
                label: name.into(),
                shortcut: None,
            });
            self.dropdown(
                which,
                toggle,
                self.custom_presets.items[index].name.clone(),
                actions,
                theme,
                cx,
            )
        } else {
            let names = Preset::ALL
                .iter()
                .map(|preset| SharedString::from(preset.name()))
                .chain(
                    self.custom_presets
                        .items
                        .iter()
                        .map(|item| item.name.clone()),
                );
            self.dropdown(
                which,
                toggle,
                hint,
                names.map(|label| Row {
                    label,
                    shortcut: None,
                }),
                theme,
                cx,
            )
        };
        let save = tool_button(
            theme,
            "save-preset",
            "Save preset",
            icons::SAVE,
            true,
            false,
        )
        .debug_selector(|| "Save preset".to_owned())
        .tooltip(tip(
            theme,
            "Save this solver, board size and settings as a named preset",
        ))
        .on_click(cx.listener(|this, _, window, cx| this.name_preset(None, window, cx)));
        row(
            theme,
            "Preset",
            div()
                .flex()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .items_center()
                .gap_1()
                .child(toggle)
                .child(save),
        )
    }

    pub(super) fn preset_name(&self, index: usize) -> SharedString {
        self.custom_presets.items[index].name.clone()
    }

    pub(super) fn preset_details(
        &self,
        index: usize,
        name: SharedString,
        highlighted: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let custom = index.checked_sub(Preset::ALL.len());
        let (size, detail) = custom.map_or_else(
            || {
                let preset = Preset::ALL[index];
                (preset.config(0).size, preset.description())
            },
            |index| {
                let config = &self.custom_presets.items[index].config;
                (config.size, solver_label(config.solver))
            },
        );
        let color = if highlighted {
            theme.on_accent
        } else {
            theme.muted_text
        };
        div()
            .flex()
            .flex_1()
            .min_w(px(0.0))
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(div().truncate().child(name))
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(rgb(color))
                            .child(detail),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(rgb(color))
                    .child(board_size(size)),
            )
            .child(
                div()
                    .w(px(30.0))
                    .flex_shrink_0()
                    .when_some(custom, |slot, index| {
                        slot.child(
                            div()
                                .id(("manage-preset", index))
                                .debug_selector(move || format!("Manage preset {index}"))
                                .flex()
                                .size(px(30.0))
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .cursor_pointer()
                                .hover(move |style| style.bg(rgb(color).alpha(0.15)))
                                .tooltip(tip(theme, "Rename or delete this preset (→)"))
                                .child(icons::MORE.paint(color))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.toggle_dropdown(Dropdown::ManagePreset(index), window, cx);
                                })),
                        )
                    }),
            )
    }

    pub(super) fn manage_preset(
        &mut self,
        index: usize,
        action: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if action == 0 {
            self.name_preset(Some(index), window, cx);
        } else {
            self.remember_focus(window, cx);
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            self.custom_presets.dialog = Some(Dialog {
                kind: DialogKind::Delete { index },
                focus,
            });
            cx.notify();
        }
    }

    fn name_preset(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            let mut input = NumberInput::name(MAX_NAME, cx);
            if let Some(index) = index {
                input.set_text(&self.custom_presets.items[index].name, cx);
            }
            input
        });
        self.remember_focus(window, cx);
        input.focus_handle(cx).focus(window, cx);
        self.dropdown = None;
        self.custom_presets.dialog = Some(Dialog {
            kind: DialogKind::Name { index, input },
            focus: cx.focus_handle(),
        });
        cx.notify();
    }

    fn close_preset_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.custom_presets.dialog = None;
        self.restore_focus(window, cx);
        cx.notify();
    }

    /// Moves through the dialog's controls, skipping the window behind it. Cancel is
    /// always there to stop at.
    fn move_dialog_focus(&self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &self.custom_presets.dialog else {
            return;
        };
        loop {
            if forward {
                window.focus_next(cx);
            } else {
                window.focus_prev(cx);
            }
            if dialog.focus.contains_focused(window, cx) {
                return;
            }
        }
    }

    fn accept_preset_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let presets = &mut self.custom_presets;
        match presets.dialog.as_ref().map(|dialog| &dialog.kind) {
            Some(DialogKind::Name { index, input }) => {
                let input = input.read(cx);
                if presets.input_error(input, *index).is_some() {
                    return;
                }
                let name = input.text().trim().to_owned().into();
                if let Some(index) = *index {
                    presets.items[index].name = name;
                } else {
                    presets.preferred = Some(presets.items.len());
                    presets.items.push(NamedPreset {
                        name,
                        config: self.config,
                    });
                }
            }
            Some(&DialogKind::Delete { index }) => presets.remove(index),
            None => return,
        }
        self.persist(cx);
        self.close_preset_dialog(window, cx);
    }

    /// Modal, so a click or menu command cannot change the run being named.
    /// Deletion starts on neither button, so Enter or a second press of Delete does
    /// nothing until the user moves to one.
    pub(super) fn preset_dialog(&self, theme: &'static Theme, cx: &Context<Self>) -> Option<Div> {
        let dialog = self.custom_presets.dialog.as_ref()?;
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_3()
            .w(px(480.0))
            .p_4()
            .rounded_lg()
            .shadow_lg()
            .bg(rgb(theme.panel))
            .text_sm()
            .key_context("PresetDialog")
            .track_focus(&dialog.focus)
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| {
                this.move_dialog_focus(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| {
                this.move_dialog_focus(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                this.close_preset_dialog(window, cx);
            }));
        let heading = |title: &'static str| div().font_weight(FontWeight::SEMIBOLD).child(title);
        let (action, enabled) =
            match &dialog.kind {
                DialogKind::Name { index, input } => {
                    let rename = index.is_some();
                    let value = input.read(cx);
                    let error = self.custom_presets.input_error(value, *index);
                    panel = panel
                    .child(heading(if rename { "Rename preset" } else { "Save preset" }))
                    .child(label(theme, if rename {
                        "Choose a new name. The saved settings will not change."
                    } else {
                        "Save the solver, board size and settings. Applying keeps your seed."
                    }))
                    .child(preset_name_field(input, theme))
                    .child(label(theme, error.unwrap_or(NAME_LIMIT)).when(
                        error.is_some() && (!value.text().is_empty() || value.is_flagged()),
                        |hint| hint.text_color(rgb(theme.error)),
                    ))
                    .on_action(cx.listener(|this, _: &Confirm, window, cx| {
                        this.accept_preset_dialog(window, cx);
                    }));
                    (if rename { "Rename" } else { "Save" }, error.is_none())
                }
                DialogKind::Delete { index } => {
                    panel = panel
                        .child(heading("Delete preset?"))
                        .child(self.custom_presets.items[*index].name.clone())
                        .child(label(
                            theme,
                            "This cannot be undone. Your current settings will not change.",
                        ));
                    ("Delete", true)
                }
            };
        let actions = Self::dialog_actions(
            action,
            enabled,
            matches!(dialog.kind, DialogKind::Delete { .. }),
            theme,
            cx,
        );
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .bg(rgba(0x00_00_00_66))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(panel.child(actions)),
        )
    }

    fn dialog_actions(
        action: &'static str,
        enabled: bool,
        delete: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .flex()
            .justify_end()
            .gap_2()
            .child(
                button(theme, "cancel-preset", "Cancel", true).on_click(
                    cx.listener(|this, _, window, cx| this.close_preset_dialog(window, cx)),
                ),
            )
            .child(
                option_button(theme, "confirm-preset", action, !delete, enabled)
                    .debug_selector(|| "Confirm preset".to_owned())
                    .when(delete, |button| button.text_color(rgb(theme.error)))
                    .when(enabled, |button| {
                        button.on_click(cx.listener(|this, _, window, cx| {
                            this.accept_preset_dialog(window, cx);
                        }))
                    }),
            )
    }
}

fn preset_name_field(input: &Entity<NumberInput>, theme: &'static Theme) -> Div {
    let field = input.clone();
    div()
        .bg(rgb(theme.background))
        .p_2()
        .border_1()
        .border_color(rgb(theme.accent))
        .rounded_md()
        .cursor_text()
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            field.update(cx, |input, cx| input.press(event, window, cx));
        })
        .child(NumberField::new(input.clone(), theme))
}

#[cfg(test)]
mod tests;
