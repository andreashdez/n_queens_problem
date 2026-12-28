//! Board controls and a live readout. Coordinates are one-based from the top left.

mod controls;

use std::rc::Rc;

use gpui::{Context, Div, FontWeight, Pixels, Role, div, point, prelude::*, px, rgb};
use n_queens_problem::run::Progress;

use super::{
    NQueensApp,
    explain::{self, Room},
    toolbar::TOOLBAR_HEIGHT,
};
use crate::gui::{
    board::{self, Viewport, threats},
    hints::Hinted,
    theme::Theme,
    widgets::{board_size, control, scroll_to_focus},
};

/// The controls and readout always take the same space so selecting a queen
/// never moves the square under the pointer.
pub(super) const INSPECTOR_HEIGHT: f32 = 8.0 + TOOLBAR_HEIGHT + 4.0 + 22.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Density {
    Narrow,
    Compact,
    Wide,
}

impl NQueensApp {
    pub(super) fn has_conflicts(&self) -> bool {
        self.displayed()
            .is_some_and(|p| p.board.get_conflicts_sum() > 0)
    }

    pub(super) fn selected_square(&self) -> Option<(usize, usize)> {
        let column = self.selected_queen?;
        Some((column, usize::from(*self.positions().get(column)?)))
    }

    /// The board in words, for assistive technology.
    pub(super) fn board_description(&self) -> String {
        let attacked = self
            .attacked_count()
            .map(|count| format!("{count} attacked"));
        let selected = self.selected_square().map(|(column, row)| {
            format!("queen selected at column {}, row {}", column + 1, row + 1)
        });
        [
            Some(format!("{} board", board_size(self.config.size))),
            attacked,
            selected,
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
    }

    /// A conflict is a pair. Count each queen only once, including on previews.
    fn attacked_count(&self) -> Option<usize> {
        self.displayed().map(|progress| {
            let board = &progress.board;
            if board.get_conflicts_sum() == 0 {
                0
            } else {
                board.get_conflicts().iter().filter(|&&n| n != 0).count()
            }
        })
    }

    /// Both the attacked-queen keys and an attacker link follow the column to its
    /// current row.
    pub(super) fn inspect_column(&mut self, column: usize, cx: &mut Context<Self>) {
        let Some(&row) = self.positions().get(column) else {
            return;
        };
        self.selected_queen = Some(column);
        // The board's cursor continues from the queen.
        self.hovered_square = None;
        let view = self.viewport();
        if !view.is_full() {
            self.set_viewport(view.centered_on(column, usize::from(row)));
        }
        cx.notify();
    }

    /// Follow a visible queen if a step moves it out of view. Leave the view
    /// alone if the user has panned away or is dragging the board.
    pub(super) fn update_board(&mut self, next: Rc<Progress>) {
        let view = self.viewport();
        if !self.timeline.inspecting()
            && !view.is_full()
            && self.board_drag.is_none()
            && self.map_drag.is_none()
            && let Some((column, row)) = self.selected_square()
            && view.contains_square(column, row)
            && let Some(&next_row) = next.board.get_positions().get(column)
            && !view.contains_square(column, usize::from(next_row))
        {
            self.set_viewport(view.centered_on(column, usize::from(next_row)));
        }
        self.progress = Some(next);
    }

    /// The buttons zoom at the selection, or the center when nothing is selected.
    fn zoom_target(&self, zoom_in: bool) -> Viewport {
        let viewport = self
            .viewport()
            .zoom(point(0.5, 0.5), if zoom_in { 0.5 } else { 2.0 });
        if let Some((column, row)) = self.selected_square() {
            viewport.centered_on(column, row)
        } else {
            viewport
        }
    }

    pub(super) fn can_zoom_in(&self) -> bool {
        self.zoom_target(true).span < self.viewport().span
    }

    pub(super) fn zoom_board(&mut self, zoom_in: bool, cx: &mut Context<Self>) {
        self.set_viewport(self.zoom_target(zoom_in));
        cx.notify();
    }

    fn threat_key(&self) -> Div {
        if !threats::visible(self.viewport()) {
            return div().child("Zoom in for colors");
        }
        div()
            .flex()
            .items_center()
            .gap_1()
            .child("0")
            .child(
                div()
                    .flex()
                    .children(threats::COLORS.map(|color| div().size(px(11.0)).bg(rgb(color)))),
            )
            .child("5+")
    }

    fn square_readout(&self, column: usize, row: usize, narrow: bool) -> String {
        let (col, line) = (column + 1, row + 1);
        if self.overlays.threats {
            let count = threats::count(self.positions(), column, row);
            let unit = if count == 1 { "threat" } else { "threats" };
            if narrow {
                format!("C{col} R{line} · {count} {unit}")
            } else {
                format!("Col {col} · Row {line} · {count} {unit}")
            }
        } else {
            format!("Col {col} · Row {line}")
        }
    }

    fn queen_legend(&self) -> [Div; 2] {
        let colors = self.board_theme.colors();
        [(colors.queen, "Safe"), (colors.attacked, "Attacked")].map(|(color, name)| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .size(px(10.0))
                        .rounded_full()
                        .bg(rgb(color))
                        .border_1()
                        .border_color(rgb(colors.rim)),
                )
                .child(name)
        })
    }

    /// What the pointer or a key can do next, at the end of the line.
    fn inspection_hint(&self, selected: bool, hovered: bool, narrow: bool) -> Option<&'static str> {
        if selected {
            if narrow || hovered {
                None
            } else if self.timeline.inspecting() {
                Some("Esc to latest")
            } else if self.is_idle() {
                Some("Esc to clear")
            } else {
                Some("Click queen to clear")
            }
        } else if !self.viewport().is_full() {
            Some(if narrow {
                "Drag to pan"
            } else {
                "Drag to pan · Double-click to fit"
            })
        } else if self.displayed().is_none() {
            // The prompt on the board says how to start.
            None
        } else if narrow || !self.has_conflicts() {
            Some("Click a queen")
        } else {
            Some("Click a queen to inspect · A cycles conflicts")
        }
    }

    pub(super) fn render_inspector(
        &self,
        hovered: Option<(usize, usize)>,
        attackers: &[usize],
        side: Option<Pixels>,
        has_keys: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let width = side.unwrap_or_default();
        let density = if width >= px(680.0) {
            Density::Wide
        } else if width >= px(540.0) {
            Density::Compact
        } else {
            Density::Narrow
        };
        let narrow = density == Density::Narrow;
        let selected = self.selected_square();
        // The selection already names its own square.
        let hovered = hovered.filter(|square| selected != Some(*square));
        let result = if selected.is_none() {
            self.result_actions(theme, cx)
        } else {
            None
        };
        // A narrow line has room beside these for only one other thing.
        let crowded = narrow && (selected.is_some() || result.is_some());
        let room = match (narrow, result.is_some()) {
            (true, true) => Room::Tight,
            (true, false) => Room::Narrow,
            // The buttons after a run take about 190 of these pixels.
            (false, true) if width < px(620.0) => Room::Narrow,
            (false, _) => Room::Wide,
        };
        // Takes the place of the legend, and gives way on a narrow line to the square
        // under the pointer or the key to the threats.
        let explanation = self.step_explanation(room).filter(|_| {
            selected.is_none() && !(narrow && (hovered.is_some() || self.overlays.threats))
        });
        let explained = explanation.is_some();
        let legend = selected.is_none() && !explained && !self.overlays.threats;
        let line = div()
            .debug_selector(|| "inspection-status".to_owned())
            .flex()
            .items_center()
            .h(px(22.0))
            .gap_2()
            .px_1()
            .text_xs()
            .text_color(rgb(theme.muted_text))
            .whitespace_nowrap()
            .when(
                self.overlays.threats && !(crowded && hovered.is_some()),
                |line| line.child(self.threat_key().debug_selector(|| "threat-key".to_owned())),
            )
            .when(legend && !(crowded && hovered.is_some()), |line| {
                line.children(self.queen_legend())
            })
            .children(explanation.map(|text| explain::line(text, theme)))
            .when_some(selected, |line, (column, row)| {
                line.child(self.selection_line(column, row, attackers, narrow, theme, cx))
            })
            .when_some(hovered, |line, (col, row)| {
                line.child(
                    div()
                        .debug_selector(|| "hover-readout".to_owned())
                        .text_color(rgb(theme.text))
                        .child(self.square_readout(col, row, narrow)),
                )
            })
            .when(
                selected.is_none() && hovered.is_none() && !crowded && !explained,
                |line| {
                    line.child(
                        div()
                            .text_color(rgb(theme.text))
                            .child(board_size(self.config.size)),
                    )
                },
            );
        let hint = if result.is_some() || (explained && (narrow || hovered.is_some())) {
            None
        } else if explained {
            // The explanation leaves room for only the short form.
            self.inspection_hint(false, false, true)
        } else if has_keys && selected.is_none() && !narrow {
            Some(if self.viewport().is_full() {
                "Arrows move · Enter inspects a queen"
            } else {
                "Arrows move · ⇧ arrows pan"
            })
        } else {
            self.inspection_hint(selected.is_some(), hovered.is_some(), narrow)
        };
        div()
            .h(px(INSPECTOR_HEIGHT))
            .flex_shrink_0()
            .pt(px(8.0))
            .gap(px(4.0))
            .flex()
            .flex_col()
            .child(self.inspection_toolbar(density, theme, cx))
            .child(line.children(result).when_some(hint, |line, text| {
                line.child(div().ml_auto().min_w_0().truncate().child(text))
            }))
    }

    fn selection_line(
        &self,
        column: usize,
        row: usize,
        attackers: &[usize],
        narrow: bool,
        theme: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let positions = self.positions();
        let count = attackers.len();
        let status = match count {
            0 => "Safe".to_owned(),
            1 => "1 attacker".to_owned(),
            _ => format!("{count} attackers"),
        };
        let queen = if narrow {
            format!("C{} · R{}", column + 1, row + 1)
        } else {
            format!("Queen · Col {} · Row {}", column + 1, row + 1)
        };
        // Keep the inspected queen visible even when the list scrolls.
        div()
            .flex()
            .items_center()
            .gap_2()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme.text))
                    .child(queen),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(rgb(if count == 0 {
                        theme.solved
                    } else {
                        theme.error
                    }))
                    .child(status),
            )
            .child(
                div()
                    .id(("attackers", column))
                    .track_scroll(&self.attackers_scroll)
                    .on_action(scroll_to_focus(self.attackers_scroll.clone(), px(0.0)))
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .gap_1()
                    .children(attackers.iter().enumerate().map(|(index, &other)| {
                        let row = usize::from(positions[other]);
                        let name = format!("Attacker at column {}, row {}", other + 1, row + 1);
                        control(div().id(("attacker", other)), theme, Role::Link, name, true)
                            .when(index == 0, |link| {
                                link.debug_selector(|| "first-attacker".to_owned())
                            })
                            .flex_shrink_0()
                            .rounded_md()
                            .px(px(6.0))
                            .cursor_pointer()
                            .text_color(rgb(theme.text))
                            .bg(rgb(theme.panel))
                            .border_1()
                            .border_color(rgb(theme.button))
                            .hover(move |style| style.bg(rgb(theme.button)))
                            .hint(theme, "Inspect this attacker")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.inspect_column(other, cx);
                            }))
                            .child(if narrow {
                                format!("({}, {})", other + 1, row + 1)
                            } else {
                                format!("(C{}, R{})", other + 1, row + 1)
                            })
                    })),
            )
    }
}
