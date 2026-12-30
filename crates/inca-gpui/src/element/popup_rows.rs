// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The rows of the popup of a `select`, their heights and their drawing.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{FontWeight, MouseButton, Pixels, SharedString, Window, div, px, rgb};
use inca_node::tree::NodeId;
use inca_style::spec::{PopupRow, RowKind};

use super::popup::Popup;
use crate::event_sink::EventSink;

/// The least height of an option row, and the room a row of either kind adds to its line.
const OPTION_ROW: f32 = 24.0;
const OPTION_ROOM: f32 = 8.0;
const GROUP_ROOM: f32 = 5.0;
/// The height of a heading row's line, as a multiple of the font size.
const GROUP_LINE: f32 = 1.2;
/// The distance of a label from the frame: of an option, of an indented option and of a heading.
const OPTION_START: f32 = 4.0;
const INDENT: f32 = 20.0;
const GROUP_START: f32 = 6.0;

/// The fill of a highlighted row and the color of a disabled label.
const HIGHLIGHT: u32 = 0x19_67d2;
const GRAY: u32 = 0x80_8080;

/// The heights of the rows of a popup in the font of its `select`.
#[derive(Clone, Copy)]
pub(super) struct RowHeights {
    option: Pixels,
    group: Pixels,
}

impl RowHeights {
    pub(super) fn new(window: &Window) -> Self {
        let style = window.text_style();
        let size = style.font_size.to_pixels(window.rem_size());
        let system = window.text_system();
        let font = system.resolve_font(&style.font());
        // The descent of a font is negative.
        let line = f32::from(system.ascent(font, size)).round()
            + f32::from(system.descent(font, size)).abs().round();
        Self {
            option: px(OPTION_ROW.max(line + OPTION_ROOM)),
            group: px((GROUP_LINE * f32::from(size) + GROUP_ROOM).round()),
        }
    }

    pub(super) fn of(self, row: &PopupRow) -> Pixels {
        match row.kind {
            RowKind::Group { .. } => self.group,
            RowKind::Option { .. } => self.option,
        }
    }

    pub(super) fn total(self, rows: &[PopupRow]) -> Pixels {
        rows.iter()
            .fold(Pixels::ZERO, |sum, row| sum + self.of(row))
    }
}

/// The color of a row's label.
fn label_color(highlighted: bool, gray: bool) -> u32 {
    if highlighted {
        0xff_ffff
    } else if gray {
        GRAY
    } else {
        0
    }
}

impl<E: EventSink + Clone + 'static> Popup<E> {
    /// The row of `row`, which notes in `seen` the option the pointer highlights.
    pub(super) fn row(
        &self,
        row: &PopupRow,
        height: Pixels,
        seen: &Rc<Cell<Option<NodeId>>>,
    ) -> impl IntoElement {
        let (select, id) = (self.select, row.id);
        let (start, gray, enabled) = match row.kind {
            RowKind::Group { disabled } => (GROUP_START, disabled, false),
            RowKind::Option {
                disabled, indented, ..
            } => (
                OPTION_START + if indented { INDENT } else { 0.0 },
                disabled,
                !disabled,
            ),
        };
        let highlighted = enabled && self.spec.highlighted == Some(id);
        let color = label_color(highlighted, gray);
        let seen = seen.clone();
        let (moved, released) = (self.dispatch.clone(), self.dispatch.clone());
        div()
            .debug_selector(move || format!("popup-row-{id}"))
            .flex()
            .flex_none()
            .items_center()
            .h(height)
            .pl(px(start))
            .pr(px(OPTION_START))
            .whitespace_nowrap()
            .text_color(rgb(color))
            .when(matches!(row.kind, RowKind::Group { .. }), |el| {
                el.font_weight(FontWeight::BOLD)
            })
            .when(highlighted, |el| el.bg(rgb(HIGHLIGHT)))
            .when(enabled, |el| {
                el.on_mouse_move(move |_, window, cx| {
                    seen.set(Some(id));
                    moved.popup_highlight(select, id, window, cx);
                })
            })
            .when(enabled, |el| {
                [MouseButton::Left, MouseButton::Right]
                    .into_iter()
                    .fold(el, |el, button| {
                        let released = released.clone();
                        el.on_mouse_up(button, move |_, window, cx| {
                            released.popup_choose(select, id, window, cx);
                        })
                    })
            })
            .when(row.visible, |el| {
                el.child(
                    div()
                        .debug_selector(move || format!("popup-label-{id}"))
                        .child(SharedString::from(&*row.label)),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::{TestAppContext, px};
    use inca_style::set_style;
    use inca_test_macros::gpui_cases;

    use crate::tests::*;

    #[gpui_cases]
    #[gpui::test]
    #[case::primary(gpui::MouseButton::Left, 0)]
    #[case::secondary(gpui::MouseButton::Right, 2)]
    fn a_row_reports_the_pointer_to_the_popup_alone(
        cx: &mut TestAppContext,
        button: gpui::MouseButton,
        code: u32,
    ) {
        let mut tree = select_page(&[], &[], &LABELS);
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);
        let row = drawn(&mut scene, "popup-row-3").unwrap().center();
        let at = (f32::from(row.x), f32::from(row.y));

        scene.move_to(at);
        scene.press(at, button);
        scene.release(at, button);

        let popups = scene.probe.popups.borrow();
        let reports: Vec<_> = popups.iter().filter(|call| call.0 != "rows").collect();
        assert_eq!(
            reports,
            [&("highlight", 3), &("pressed", code), &("choose", 3)]
        );
        assert_eq!(scene.events(), []);
    }

    #[gpui::test]
    fn a_disabled_option_row_reports_nothing(cx: &mut TestAppContext) {
        let mut tree = select_page(&[], &[], &LABELS);
        tree.set_attribute(3, "disabled", "").unwrap();
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);
        let row = drawn(&mut scene, "popup-row-3").unwrap().center();
        let at = (f32::from(row.x), f32::from(row.y));

        scene.move_to(at);
        scene.release(at, gpui::MouseButton::Left);

        let popups = scene.probe.popups.borrow();
        assert!(popups.iter().all(|call| call.0 == "rows"));
    }

    #[gpui::test]
    fn an_optgroup_adds_a_21px_heading_row_to_a_popup(cx: &mut TestAppContext) {
        let mut tree = select_page(&[], &[], &["a"]);
        let group = tree.create_node("optgroup").unwrap();
        tree.append_child(1, group).unwrap();
        let inner = tree.create_node("option").unwrap();
        tree.append_child(group, inner).unwrap();
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);
        let heading = drawn(&mut scene, "popup-row-3").unwrap();
        let option = drawn(&mut scene, "popup-row-4").unwrap();

        assert_eq!(heading.size.height, px(21.));
        assert_eq!(option.size.height, px(26.));
        assert_eq!(option.top(), heading.bottom());
    }

    #[gpui::test]
    fn the_highlighted_row_alone_is_filled_blue(cx: &mut TestAppContext) {
        let mut tree = select_page(&[], &[], &LABELS);
        open_popup(&mut tree, Some(3));
        let mut scene = scene_of(cx, tree);
        let row = drawn(&mut scene, "popup-row-3").unwrap();

        let filled = scene.cx.update(|window, _| {
            let scale = window.scale_factor();
            let blue = gpui::Background::from(gpui::rgb(super::HIGHLIGHT));
            window
                .painted_quads()
                .iter()
                .filter(|quad| quad.background == blue)
                .map(|quad| quad.bounds.origin.y.0 / scale)
                .collect::<Vec<_>>()
        });

        assert_eq!(filled, [f32::from(row.top())]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::at_the_least_height("8px", 24., 15.)]
    #[case::large("32px", 50., 43.)]
    fn the_rows_of_a_popup_take_their_height_from_the_font_size(
        cx: &mut TestAppContext,
        font_size: &str,
        option: f32,
        heading: f32,
    ) {
        let mut tree = select_page(&[], &[("text_size", font_size)], &["a"]);
        let group = tree.create_node("optgroup").unwrap();
        tree.append_child(1, group).unwrap();
        let inner = tree.create_node("option").unwrap();
        tree.append_child(group, inner).unwrap();
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);

        assert_eq!(
            drawn(&mut scene, "popup-row-2").unwrap().size.height,
            px(option)
        );
        assert_eq!(
            drawn(&mut scene, "popup-row-3").unwrap().size.height,
            px(heading)
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::shown("visible", true)]
    #[case::blank("hidden", false)]
    fn only_a_visible_row_draws_its_label(
        cx: &mut TestAppContext,
        visibility: &str,
        drawn_label: bool,
    ) {
        let mut tree = select_page(&[], &[], &LABELS);
        set_style(&mut tree, 3, "visibility", visibility).unwrap();
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);

        assert!(drawn(&mut scene, "popup-row-3").is_some());
        assert_eq!(drawn(&mut scene, "popup-label-3").is_some(), drawn_label);
    }

    #[gpui::test]
    fn the_labels_of_a_popup_are_inset_by_their_kind(cx: &mut TestAppContext) {
        let mut tree = select_page(&[], &[], &["a"]);
        let group = tree.create_node("optgroup").unwrap();
        tree.set_attribute(group, "label", "g").unwrap();
        tree.append_child(1, group).unwrap();
        let inner = tree.create_node("option").unwrap();
        tree.set_attribute(inner, "label", "b").unwrap();
        tree.append_child(group, inner).unwrap();
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);
        let left = drawn(&mut scene, "popup-1").unwrap().left();

        let insets = ["popup-label-2", "popup-label-3", "popup-label-4"]
            .map(|label| drawn(&mut scene, label).unwrap().left() - left);

        // 1px of frame before each inset.
        assert_eq!(insets, [px(5.), px(7.), px(25.)]);
    }

    #[rstest::rstest]
    #[case::normal(false, false, 0)]
    #[case::disabled(false, true, 0x80_8080)]
    #[case::highlighted(true, false, 0xff_ffff)]
    fn a_row_colors_its_label_by_its_state(
        #[case] highlighted: bool,
        #[case] gray: bool,
        #[case] want: u32,
    ) {
        assert_eq!(super::label_color(highlighted, gray), want);
    }
}
