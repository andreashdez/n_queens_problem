//! Settings use one flexible value column. Read-only rows keep the same footprint.

use gpui::{Context, Div, FontWeight, Role, SharedString, Stateful, div, prelude::*, px, rgb};
use n_queens_problem::{Solver, ga::SelectionStrategy, run::RunConfig};

use super::{
    Dropdown, NQueensApp, Row, field::Field, solver_label, strategy_label, toolbar::icons,
};
use crate::gui::{
    hints::Hinted,
    settings::{Section, Setting},
    theme::Theme,
    widgets::{ROW_LABEL, board_size, control, group_digits, segment},
};

pub(super) const ROW_HEIGHT: f32 = 30.0;
/// Room for the longest label and a reset button, with a gap on both sides of it.
const LABEL_WIDTH: f32 = 134.0;
const RESET_SIZE: f32 = 20.0;

pub(super) fn row(theme: &Theme, name: &'static str, control: impl IntoElement) -> Div {
    div()
        .relative()
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(px(ROW_HEIGHT))
        .debug_selector(move || format!("settings-{name}"))
        .child(
            div()
                .w(px(LABEL_WIDTH))
                .flex_shrink_0()
                .text_size(px(ROW_LABEL))
                .text_color(rgb(theme.muted_text))
                .child(name),
        )
        .child(
            div()
                .id(name)
                .flex()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .max_w(px(340.0))
                .ml_auto()
                .h_full()
                .child(control),
        )
}

/// The line between two sections, apart from both so that neither one's corners nor hover
/// color reach it. Rows fill their height but a header has space around its title, so a
/// line `after_rows` needs more room above it to look centered.
fn section_separator(after_rows: bool, theme: &Theme) -> Div {
    div()
        .flex_shrink_0()
        .h(px(1.0))
        .when(after_rows, Styled::mt_2)
        .bg(rgb(theme.button))
}

pub(super) fn read_only(value: impl Into<SharedString>, color: u32) -> Div {
    div()
        .flex_1()
        .min_w(px(0.0))
        .text_right()
        .truncate()
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(color))
        .child(value.into())
}

pub(super) fn picker(
    theme: &'static Theme,
    id: &'static str,
    name: &'static str,
    value: impl Into<SharedString>,
    open: bool,
) -> Stateful<Div> {
    let value = value.into();
    control(div().id(id), theme, Role::ComboBox, name, true)
        .aria_value(value.clone())
        .flex()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .items_center()
        .gap_1()
        .px_2()
        .rounded_md()
        .border_1()
        .border_color(rgb(if open { theme.accent } else { theme.button }))
        .bg(rgb(theme.background))
        .text_sm()
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(theme.button)))
        .active(move |style| style.bg(rgb(theme.button_active)))
        .child(div().flex_1().truncate().child(value))
        .child(if open { icons::UP } else { icons::DOWN }.paint(theme.muted_text))
}

impl NQueensApp {
    pub(super) fn render_settings<E: ParentElement>(
        &self,
        mut panel: E,
        width: f32,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> E {
        let config = &self.config;
        let defaults = RunConfig::new(config.solver, config.size, config.seed);
        let mut after_rows = None;
        for &section in Section::for_solver(config.solver) {
            let expanded = self.expanded_sections.contains(&section);
            if let Some(after_rows) = after_rows.replace(expanded) {
                panel = panel.child(section_separator(after_rows, theme));
            }
            panel = panel.child(self.section_header(section, expanded, &defaults, theme, cx));
            if !expanded {
                continue;
            }
            if section == Section::General {
                panel = panel
                    .child(self.render_preset_picker(theme, cx))
                    .child(self.solver_control(width, theme, cx))
                    .child(row(
                        theme,
                        "Board size",
                        self.render_field(
                            Field::Size,
                            board_size(config.size),
                            theme.text,
                            theme,
                            cx,
                        ),
                    ))
                    .child(row(
                        theme,
                        "Seed",
                        self.render_field(
                            Field::Seed,
                            group_digits(config.seed),
                            theme.text,
                            theme,
                            cx,
                        ),
                    ));
                continue;
            }
            if section == Section::Algorithm && config.solver == Solver::Ga {
                panel =
                    panel.child(self.strategy_control(defaults.ga.selection_strategy, theme, cx));
            }
            for setting in Setting::visible(config).filter(|s| s.section() == section) {
                let changed = setting.is_changed(config);
                let color = if changed {
                    theme.changed_text
                } else {
                    theme.text
                };
                let control = self.render_field(
                    Field::Setting(setting),
                    setting.value(config),
                    color,
                    theme,
                    cx,
                );
                panel = panel.child(row(theme, setting.label(), control).when(
                    changed && self.is_idle(),
                    |row| {
                        row.child(
                            reset_button(setting.label(), setting.value(&defaults), theme)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.update_config(|config| setting.restore(config), cx);
                                })),
                        )
                    },
                ));
            }
        }
        panel
    }

    fn section_header(
        &self,
        section: Section,
        expanded: bool,
        defaults: &RunConfig,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let arrow = if expanded { icons::DOWN } else { icons::NEXT };
        let header = div().id(("settings-section", section as usize));
        let role = Role::DisclosureTriangle;
        control(header, theme, role, section.label(), true)
            .aria_expanded(expanded)
            .debug_selector(|| section.label().to_owned())
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .h(px(28.0))
            .px_1()
            .rounded_md()
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(theme.button)))
            .active(move |style| style.bg(rgb(theme.button_active)))
            .child(arrow.paint(theme.muted_text))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(section.label()),
            )
            .when(!expanded, |row| {
                let config = &self.config;
                let strategy_changed = section == Section::Algorithm
                    && config.solver == Solver::Ga
                    && config.ga.selection_strategy != defaults.ga.selection_strategy;
                let changed = Setting::visible(config)
                    .filter(|s| s.section() == section && s.is_changed(config))
                    .count()
                    + usize::from(strategy_changed);
                let summary = match section {
                    Section::General => format!(
                        "{} · {}",
                        solver_label(config.solver),
                        board_size(config.size)
                    ),
                    Section::Algorithm => match config.solver {
                        Solver::Ga => format!("{} epochs max", group_digits(config.ga.max_epochs)),
                        Solver::MinConflicts => {
                            format!("{} passes max", group_digits(config.max_passes))
                        }
                    },
                    Section::Advanced if changed > 0 => String::new(),
                    Section::Advanced => "Defaults".to_owned(),
                    Section::LocalSearch if config.ga.local_search_rate == 0.0 => "Off".to_owned(),
                    Section::LocalSearch => Setting::LocalSearchRate.value(config),
                };
                row.child(
                    div()
                        .ml_auto()
                        .min_w(px(0.0))
                        .truncate()
                        .text_xs()
                        .text_color(rgb(theme.muted_text))
                        .when(
                            matches!(section, Section::LocalSearch)
                                || section == Section::Advanced && changed == 0,
                            |badge| badge.rounded_full().px_2().bg(rgb(theme.button)),
                        )
                        .child(summary),
                )
                .when(changed > 0, |row| {
                    row.child(
                        div()
                            .flex_shrink_0()
                            .rounded_full()
                            .px_2()
                            .text_xs()
                            .bg(rgb(theme.accent).alpha(0.14))
                            .text_color(rgb(theme.changed_text))
                            .child(format!("{changed} changed")),
                    )
                })
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.expanded_sections.remove(&section) {
                    this.expanded_sections.insert(section);
                }
                cx.notify();
            }))
    }

    fn solver_control(&self, width: f32, theme: &'static Theme, cx: &Context<Self>) -> Div {
        let selected = self.config.solver;
        if !self.is_idle() {
            return row(
                theme,
                "Solver",
                read_only(solver_label(selected), theme.text),
            );
        }
        let choices = Solver::ALL.map(|solver| {
            let (id, label, hint) = match solver {
                Solver::Ga => (
                    "solver-ga",
                    if width < 400.0 {
                        "Genetic"
                    } else {
                        solver_label(solver)
                    },
                    "Genetic algorithm (G)",
                ),
                Solver::MinConflicts => (
                    "solver-repair",
                    solver_label(solver),
                    "Min-conflicts repair (M)",
                ),
            };
            let choice = segment(theme, id, label, selected == solver, true);
            control(choice, theme, Role::RadioButton, solver_label(solver), true)
                .aria_toggled((selected == solver).into())
                .debug_selector(move || id.to_owned())
                .px_1()
                .flex_grow(1.0)
                .flex()
                .items_center()
                .justify_center()
                .h_full()
                .whitespace_nowrap()
                .text_sm()
                .hint(theme, hint)
                .on_click(cx.listener(move |this, _, _, cx| this.select_solver(solver, cx)))
        });
        row(
            theme,
            "Solver",
            div()
                .flex()
                .flex_1()
                .h_full()
                .gap(px(2.0))
                .p(px(3.0))
                .rounded_md()
                .bg(rgb(theme.background))
                .children(choices),
        )
    }

    fn strategy_control(
        &self,
        default: SelectionStrategy,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let strategy = self.config.ga.selection_strategy;
        let changed = strategy != default;
        let color = if changed {
            theme.changed_text
        } else {
            theme.text
        };
        if !self.is_idle() {
            return row(
                theme,
                "Selection",
                read_only(strategy_label(strategy), color),
            );
        }
        let toggle = picker(
            theme,
            "strategy",
            "Selection",
            strategy_label(strategy),
            self.is_open(Dropdown::Strategy),
        )
        .debug_selector(|| "strategy".to_owned())
        .text_color(rgb(color));
        let rows = SelectionStrategy::ALL.into_iter().map(|strategy| Row {
            label: match strategy {
                SelectionStrategy::Roulette => "Roulette: a chance in proportion to fitness",
                SelectionStrategy::Tournament => "Tournament: the fewest conflicts of a random few",
            }
            .into(),
            shortcut: None,
        });
        let control = self.dropdown(
            Dropdown::Strategy,
            toggle,
            "How to pick parents. Tournament size sets how many boards compete.",
            rows,
            theme,
            cx,
        );
        row(theme, "Selection", control).when(changed, |row| {
            row.child(
                reset_button("Selection", strategy_label(default), theme)
                    .on_click(cx.listener(move |this, _, _, cx| this.select_strategy(default, cx))),
            )
        })
    }
}

/// The dot and reset arrow share a hit area, so hovering never moves the value.
fn reset_button(
    name: &'static str,
    default: impl std::fmt::Display,
    theme: &'static Theme,
) -> Stateful<Div> {
    let hint = format!("Reset {name} to its default: {default}");
    let button = div().id(SharedString::from(format!("reset-{name}")));
    control(button, theme, Role::Button, hint.clone(), true)
        .debug_selector(move || format!("reset-{name}"))
        .absolute()
        .left(px(LABEL_WIDTH - 4.0 - RESET_SIZE))
        .top(px((ROW_HEIGHT - RESET_SIZE) / 2.0))
        .size(px(RESET_SIZE))
        .rounded_md()
        .group(name)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(theme.button)))
        .active(move |style| style.bg(rgb(theme.button_active)))
        .visual_hint(theme, hint)
        .child(
            div()
                .size(px(6.0))
                .rounded_full()
                .bg(rgb(theme.changed_text))
                .group_hover(name, gpui::Styled::invisible),
        )
        .child(
            div()
                .absolute()
                .top(px(2.0))
                .left(px(2.0))
                .invisible()
                .group_hover(name, gpui::Styled::visible)
                .child(icons::RESET.paint(theme.changed_text)),
        )
}
