// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The drag of a range `input`: its press, the moves of the held pointer and its release.

use gpui::{App, Window};
use inca_document::{MousePayload, View as _, client_height, client_width};
use inca_node::NodeId;
use inca_node::form::InputKind;
use inca_style::spec::{ElementTag, THUMB_PX, build_spec, thumb_center, thumb_fraction};

use crate::dispatch::EventDispatcher;

/// The slider of a range in the last drawn frame.
pub(crate) struct Slider {
    disabled: bool,
    /// The left edge and the width of the content box.
    left: f32,
    width: f32,
    /// The center of the thumb.
    thumb: (f32, f32),
}

impl Slider {
    fn on_thumb(&self, x: f32, y: f32) -> bool {
        (x - self.thumb.0).hypot(y - self.thumb.1) <= THUMB_PX / 2.0
    }
}

impl EventDispatcher {
    /// Starts the drag of the enabled range `target` under the left press `mouse`, captures the
    /// pointer unless a script did, and puts the value at the pointer. A press on the thumb keeps
    /// the value.
    pub(crate) fn range_press(
        &self,
        target: NodeId,
        mouse: &MousePayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        // `slider` builds the spec of the whole subtree of a node that is no range.
        if mouse.button != 0 || self.input_kind_of(target) != Some(InputKind::Range) {
            return;
        }
        let Some(slider) = self.slider(target).filter(|slider| !slider.disabled) else {
            return;
        };
        let pressed = self.control_value(target);
        self.state.range_drag.set(Some(target));
        self.set_range_pressed(Some(pressed));
        if self.captured().is_none() {
            self.cells.document.with_mut_viewing(
                &self.cells.window,
                |document, view, node| {
                    if document.drop_stale_capture_request().is_none() {
                        // The range is connected, since it has a box.
                        let _ = document.request_capture(view, node);
                    }
                },
                target,
            );
        }
        if !slider.on_thumb(mouse.client_x, mouse.client_y) {
            self.range_drag_to(mouse, window, cx);
        }
    }

    /// Puts the value of the dragged range at the pointer and fires `input` when it changes.
    pub(crate) fn range_drag_to(&self, mouse: &MousePayload, window: &mut Window, cx: &mut App) {
        let Some((node, slider)) = self.range_drag_alive() else {
            return;
        };
        let changed = self.cells.document.with_mut(
            |document, (node, fraction)| document.set_range_at(node, fraction),
            (
                node,
                thumb_fraction(slider.left, slider.width, mouse.client_x),
            ),
        );
        if changed {
            self.stepped(node, window, cx);
        }
    }

    /// Ends the drag at the release of the left button, and fires `change` when the value differs
    /// from the one at the press.
    pub(crate) fn range_release(&self, button: u8, window: &mut Window, cx: &mut App) {
        if button != 0 {
            return;
        }
        let Some((node, _)) = self.range_drag_alive() else {
            return;
        };
        let pressed = self.range_pressed();
        self.end_range_drag();
        self.commit_range(node, pressed, window, cx);
    }

    /// Fires `change` at `node` when its value differs from `pressed`.
    pub(super) fn commit_range(
        &self,
        node: NodeId,
        pressed: Option<String>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let due = pressed.is_some_and(|pressed| {
            self.cells.document.with_mut(
                |document, (node, pressed): (_, String)| document.commit_range_drag(node, &pressed),
                (node, pressed),
            )
        });
        if due {
            self.fire_change(node, window, cx);
        }
    }

    /// The dragged range and its slider, while it is an enabled range with a box. A drag that lost
    /// its range ends here and releases the capture it asked for.
    pub(crate) fn range_drag_alive(&self) -> Option<(NodeId, Slider)> {
        let node = self.state.range_drag.get()?;
        if let Some(slider) = self.slider(node).filter(|slider| !slider.disabled) {
            return Some((node, slider));
        }
        self.end_range_drag();
        self.cells
            .document
            .with_mut(inca_document::DocumentState::release_capture_request, node);
        None
    }

    /// Forgets the drag of a range.
    pub(crate) fn end_range_drag(&self) {
        self.state.range_drag.set(None);
        self.set_range_pressed(None);
    }

    pub(super) fn range_pressed(&self) -> Option<String> {
        self.state
            .range_pressed
            .with(|pressed, ()| pressed.clone(), ())
    }

    pub(super) fn set_range_pressed(&self, value: Option<String>) {
        self.state
            .range_pressed
            .with_mut(|pressed, value| *pressed = value, value);
    }

    pub(super) fn control_value(&self, node: NodeId) -> String {
        self.cells
            .document
            .with(inca_document::DocumentState::text_control_value, node)
    }

    /// The slider of `node`, `None` for a node that left the tree, is no range or has no box.
    fn slider(&self, node: NodeId) -> Option<Slider> {
        let area = self.cells.window.with(crate::WindowState::node_box, node)?;
        let spec = self.cells.document.with(
            |document, node| {
                let tree = document.tree();
                let connected = tree.is_connected(node);
                connected
                    .then(|| build_spec(tree, document.style(), node))
                    .flatten()
            },
            node,
        )?;
        let ElementTag::Range(range) = spec.tag else {
            return None;
        };
        let padding = spec.style.padding;
        #[allow(clippy::cast_possible_truncation)]
        let [top, right, bottom, left] = [padding.top, padding.right, padding.bottom, padding.left]
            .map(|side| side.unwrap_or(0.0) as f32);
        // The slider is painted inside the padding box that a scrollbar gutter narrows.
        #[allow(clippy::cast_possible_truncation)]
        let [box_width, box_height] =
            [client_width(&area), client_height(&area)].map(|side| side as f32);
        let left_edge = area.rect.x + area.border + left;
        let width = box_width - left - right;
        Some(Slider {
            disabled: range.disabled,
            left: left_edge,
            width,
            thumb: (
                thumb_center(left_edge, width, range.position, range.rtl),
                area.rect.y + area.border + top + (box_height - top - bottom) / 2.0,
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::{
        Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size,
    };
    use inca_document::MousePayload;
    use inca_test_macros::gpui_cases;

    use crate::test_support::{document_node, has_state, remove};
    use crate::tests::input::{
        InputScene, act_at, cancel, down, drag, labels, over, point_at, range_scene, record, seen,
        set_style, settle, up, value,
    };
    use crate::tests::request_capture;

    const DRAG: &[&str] = &["input", "change"];

    #[gpui::test]
    fn a_press_on_the_track_puts_the_value_there(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        record(&s, s.input, &[]);
        let to = over(&s, 50.0);

        down(&s, cx, to, MouseButton::Left);

        assert_eq!(value(&s), "23");
        assert_eq!(seen(&s, DRAG), labels(s.input, &["input"]));
    }

    #[gpui::test]
    fn the_release_fires_change_between_mouseup_and_click(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        record(&s, s.input, &[]);
        let to = over(&s, 150.0);

        drag(&s, cx, to);
        up(&s, cx, to);

        assert_eq!(value(&s), "77");
        assert_eq!(
            seen(&s, &["input", "mouseup", "change", "click"]),
            labels(s.input, &["input", "mouseup", "change", "click"])
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::left(-300.0, "0")]
    #[case::right(900.0, "100")]
    fn a_drag_past_an_end_stays_at_that_end(cx: &mut TestAppContext, offset: f32, want: &str) {
        let s = range_scene(cx, &[]);
        down(&s, cx, over(&s, 50.0), MouseButton::Left);

        drag(&s, cx, over(&s, offset));

        assert_eq!(value(&s), want);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::pointerdown(Some("pointerdown"), MouseButton::Left, None)]
    #[case::mousedown(Some("mousedown"), MouseButton::Left, None)]
    #[case::right_button(None, MouseButton::Right, None)]
    #[case::disabled(None, MouseButton::Left, Some("disabled"))]
    fn a_press_that_the_range_ignores_keeps_the_value(
        cx: &mut TestAppContext,
        canceled: Option<&str>,
        button: MouseButton,
        attribute: Option<&str>,
    ) {
        let s = range_scene(cx, &[]);
        if let Some(event) = canceled {
            cancel(&s, s.input, event);
        }
        if let Some(name) = attribute {
            s.set_attribute(name);
            s.draw(cx);
        }

        down(&s, cx, over(&s, 50.0), button);
        drag(&s, cx, over(&s, 150.0));

        assert_eq!(value(&s), "50");
    }

    #[gpui::test]
    fn a_right_release_during_a_drag_leaves_the_drag_running(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        record(&s, s.input, &[]);

        let mut visual = VisualTestContext::from_window(s.window.into(), cx);
        visual.simulate_mouse_up(over(&s, 50.0), MouseButton::Right, Modifiers::none());
        settle(&s, cx);
        drag(&s, cx, over(&s, 150.0));

        assert_eq!(value(&s), "77");
        assert_eq!(seen(&s, DRAG), labels(s.input, &["input"]));
    }

    #[gpui::test]
    fn a_range_narrower_than_the_thumb_slot_puts_the_value_at_its_minimum(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        set_style(&s.cells, s.input, "width", 16.0);
        s.draw(cx);

        // Past the thumb, which spans 1 to 15.
        down(&s, cx, over(&s, 15.5), MouseButton::Left);

        assert_eq!(value(&s), "0");
    }

    #[gpui::test]
    fn a_press_on_the_thumb_keeps_the_value_until_the_first_move(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);

        down(&s, cx, over(&s, 105.0), MouseButton::Left);
        let pressed = value(&s);
        drag(&s, cx, over(&s, 106.0));

        assert_eq!((pressed.as_str(), value(&s).as_str()), ("50", "53"));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::left_edge(0.0, "100")]
    #[case::right_edge(199.0, "0")]
    #[case::a_quarter(50.0, "77")]
    fn an_rtl_range_counts_from_the_right(cx: &mut TestAppContext, offset: f32, want: &str) {
        let s = range_scene(cx, &[("dir", "rtl")]);

        down(&s, cx, over(&s, offset), MouseButton::Left);

        assert_eq!(value(&s), want);
    }

    #[gpui_cases]
    #[gpui::test]
    // The thumb at 0 is at the left end.
    #[case::no_move(8.0, &[], 8.0, &[])]
    #[case::there_and_back(50.0, &[-10.0], -10.0, &["input", "input"])]
    fn a_drag_that_ends_at_the_pressed_value_fires_no_change(
        cx: &mut TestAppContext,
        press: f32,
        moves: &[f32],
        release: f32,
        events: &[&str],
    ) {
        let s = range_scene(cx, &[("value", "0")]);
        record(&s, s.input, &[]);

        down(&s, cx, over(&s, press), MouseButton::Left);
        for &offset in moves {
            drag(&s, cx, over(&s, offset));
        }
        up(&s, cx, over(&s, release));

        assert_eq!(value(&s), "0");
        assert_eq!(seen(&s, DRAG), labels(s.input, events));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::thumb_press(&[], &["change"])]
    #[case::drag_back(&[100.0], &["input", "change"])]
    fn after_a_key_step_the_release_compares_with_the_value_at_the_press(
        cx: &mut TestAppContext,
        moves: &[f32],
        events: &[&str],
    ) {
        let s = range_scene(cx, &[]);
        s.focus(cx, s.input);
        s.key(cx, "up");
        record(&s, s.input, &[]);

        down(&s, cx, over(&s, 102.0), MouseButton::Left);
        for &offset in moves {
            drag(&s, cx, over(&s, offset));
        }
        up(&s, cx, over(&s, moves.last().copied().unwrap_or(102.0)));
        s.focus(cx, s.button);

        assert_eq!(seen(&s, DRAG), labels(s.input, events));
    }

    const HELD: &[&str] = &[
        "gotpointercapture",
        "pointermove",
        "mousemove",
        "pointerover",
        "pointerout",
        "pointerenter",
        "pointerleave",
        "mouseover",
        "mouseout",
        "mouseenter",
        "mouseleave",
    ];

    #[gpui::test]
    fn a_drag_keeps_the_pointer_on_the_range(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        // The hover report of the frame after the press applies the capture.
        assert_eq!(
            seen(&s, &["pointerdown", "gotpointercapture"]),
            labels(s.input, &["pointerdown", "gotpointercapture"])
        );
        record(&s, s.input, &[]);

        drag(&s, cx, point_at(&s, s.button, 2.0));

        assert_eq!(
            seen(&s, HELD),
            labels(s.input, &["pointermove", "mousemove"])
        );
        for state in [":hover", ":active"] {
            assert!(has_state(&s.cells, s.input, state), "range {state}");
            assert!(!has_state(&s.cells, s.button, state));
        }
    }

    #[gpui::test]
    fn a_release_outside_clicks_the_range_before_the_hover_moves(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        let to = point_at(&s, s.button, 2.0);
        drag(&s, cx, to);
        record(&s, s.input, &[]);

        up(&s, cx, to);

        let (range, button) = (s.input, s.button);
        let release = [
            "pointerup",
            "mouseup",
            "change",
            "lostpointercapture",
            "click",
        ];
        let left = ["pointerout", "pointerleave", "mouseout", "mouseleave"];
        let entered = ["pointerover", "pointerenter", "mouseover", "mouseenter"];
        let names = [&release[..], &left[..], &entered[..]].concat();
        let want = [
            labels(range, &release),
            labels(range, &left[..2]),
            labels(button, &entered[..2]),
            labels(range, &left[2..]),
            labels(button, &entered[2..]),
        ]
        .concat();
        assert_eq!(seen(&s, &names), want);
        assert!(has_state(&s.cells, s.button, ":hover"));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::pointerdown("pointerdown")]
    #[case::mousedown("mousedown")]
    fn a_capture_that_a_listener_set_wins(cx: &mut TestAppContext, event: &'static str) {
        let s = range_scene(cx, &[]);
        let button = s.button;
        act_at(&s, s.input, event, move |cells| {
            request_capture(cells, button);
        });
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        record(&s, s.input, &[]);

        drag(&s, cx, over(&s, 100.0));

        assert_eq!(seen(&s, &["pointermove"]), labels(button, &["pointermove"]));
        assert!(
            !s.cells
                .document
                .with(inca_document::DocumentState::has_capture_request, s.input)
        );
    }

    #[gpui::test]
    fn a_range_disabled_by_a_move_listener_keeps_its_value(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        let input = s.input;
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        act_at(&s, input, "pointermove", move |cells| {
            cells.document.with_mut(
                |document, input| document.set_attribute(input, "disabled", true).unwrap(),
                input,
            );
        });

        record(&s, input, &[]);
        drag(&s, cx, over(&s, 150.0));
        let after_move = value(&s);
        assert_eq!(
            seen(&s, &["change", "blur"]),
            labels(input, &["change", "blur"])
        );
        record(&s, input, &[]);
        drag(&s, cx, over(&s, 160.0));
        up(&s, cx, over(&s, 160.0));

        assert_eq!(after_move, "23");
        assert_eq!(
            seen(&s, &["lostpointercapture", "pointermove", "change"]),
            labels(input, &["lostpointercapture", "pointermove"])
        );
        assert_eq!(s.dispatcher.state.range_drag.get(), None);
    }

    #[gpui::test]
    fn a_removed_range_ends_its_drag(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        let to = over(&s, 150.0);
        remove(&s.cells, s.parent, s.input);
        record(&s, s.input, &[]);

        drag(&s, cx, to);
        up(&s, cx, to);

        assert_eq!(
            seen(&s, &["input", "change", "lostpointercapture"]),
            labels(document_node(&s.cells), &["lostpointercapture"])
        );
        assert_eq!(s.dispatcher.state.range_drag.get(), None);
        assert_eq!(s.dispatcher.range_pressed(), None);
    }

    #[gpui::test]
    fn a_move_after_the_range_is_removed_reaches_the_element_under_the_pointer(
        cx: &mut TestAppContext,
    ) {
        let s = range_scene(cx, &[]);
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        record(&s, s.input, &[]);
        remove(&s.cells, s.parent, s.input);
        s.draw(cx);
        cx.run_until_parked();
        // The button takes the place of the range.
        let to = point_at(&s, s.button, 2.0);

        drag(&s, cx, to);

        let button = s.button;
        let at_range: Vec<_> = seen(&s, HELD)
            .into_iter()
            .filter(|label| label.ends_with(&format!("@{}", s.input)))
            .collect();
        assert_eq!(at_range, Vec::<String>::new());
        for name in ["pointerover", "pointerenter", "pointermove"] {
            assert!(
                seen(&s, &[name]).contains(&format!("{name}@{button}")),
                "{name}"
            );
        }
        assert_eq!(
            seen(&s, &["lostpointercapture"]),
            labels(document_node(&s.cells), &["lostpointercapture"])
        );
        assert!(has_state(&s.cells, button, ":hover"));
    }

    #[gpui::test]
    fn a_capture_released_at_a_second_press_is_not_asked_again(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        let input = s.input;
        act_at(&s, input, "pointerdown", move |cells| {
            request_capture(cells, input);
        });
        down(&s, cx, over(&s, 50.0), MouseButton::Right);
        act_at(&s, input, "mousedown", move |cells| {
            cells
                .document
                .with_mut(inca_document::DocumentState::release_capture_request, input);
        });

        let mut visual = VisualTestContext::from_window(s.window.into(), cx);
        visual.simulate_mouse_down(over(&s, 50.0), MouseButton::Left, Modifiers::none());

        assert_eq!(s.dispatcher.state.range_drag.get(), Some(input));
        assert!(
            !s.cells
                .document
                .with(inca_document::DocumentState::has_capture_request, input)
        );
    }

    #[gpui::test]
    fn a_press_on_a_padded_range_counts_from_its_content_box(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        // A native range drops its padding.
        set_style(&s.cells, s.input, "appearance", "none");
        set_style(&s.cells, s.input, "padding_left", 20.0);
        set_style(&s.cells, s.input, "padding_right", 20.0);
        s.draw(cx);

        down(&s, cx, over(&s, 50.0), MouseButton::Left);

        assert_eq!(value(&s), "15");
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::pointerdown("pointerdown")]
    #[case::mousedown("mousedown")]
    fn a_canceled_press_leaves_the_range_unfocused(cx: &mut TestAppContext, event: &str) {
        let s = range_scene(cx, &[]);
        cancel(&s, s.input, event);
        record(&s, s.input, &[]);

        down(&s, cx, over(&s, 50.0), MouseButton::Left);

        assert_eq!(seen(&s, &["focus"]), Vec::<String>::new());
    }

    #[gpui::test]
    fn a_range_hidden_by_a_move_listener_moves_once_more_then_ends_its_drag(
        cx: &mut TestAppContext,
    ) {
        let s = range_scene(cx, &[]);
        let input = s.input;
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        act_at(&s, input, "pointermove", move |cells| {
            set_style(cells, input, "display", "none");
        });
        let (second, third) = (over(&s, 150.0), over(&s, 160.0));

        drag(&s, cx, second);
        record(&s, input, &[]);
        drag(&s, cx, third);
        up(&s, cx, third);

        assert_eq!(value(&s), "77");
        assert_eq!(s.dispatcher.state.range_drag.get(), None);
        let names = [
            "lostpointercapture",
            "pointermove",
            "pointerup",
            "change",
            "click",
        ];
        let want = [
            labels(input, &names[..1]),
            labels(s.parent, &["pointermove", "pointerup", "click"]),
        ]
        .concat();
        assert_eq!(seen(&s, &names), want);
    }

    const RELEASED: &[&str] = &[
        "input",
        "pointerup",
        "mouseup",
        "change",
        "lostpointercapture",
        "click",
    ];
    const UNMOVED: &[&str] = &[
        "change",
        "pointerup",
        "mouseup",
        "lostpointercapture",
        "click",
    ];
    const MOVED: &[&str] = &[
        "change",
        "input",
        "pointerup",
        "mouseup",
        "change",
        "lostpointercapture",
        "click",
    ];

    #[gpui_cases]
    #[gpui::test]
    #[case::itself(false, Some(180.0), MOVED)]
    #[case::its_parent(true, Some(180.0), MOVED)]
    #[case::not_moved(false, None, UNMOVED)]
    fn an_invisible_range_keeps_its_drag(
        cx: &mut TestAppContext,
        on_parent: bool,
        moved: Option<f32>,
        want: &[&str],
    ) {
        let s = range_scene(cx, &[]);
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        // The points are taken while the range is drawn.
        let (start, next) = (over(&s, 50.0), moved.map(|offset| over(&s, offset)));
        record(&s, s.input, &[]);
        let node = if on_parent { s.parent } else { s.input };
        set_style(&s.cells, node, "visibility", "hidden");
        s.draw(cx);
        cx.run_until_parked();

        if let Some(next) = next {
            drag(&s, cx, next);
        }
        up(&s, cx, next.unwrap_or(start));

        // The blur fires the first `change`, which the release compares with.
        assert_eq!(seen(&s, RELEASED), labels(s.input, want));
    }

    /// Reserves a scrollbar gutter in the recorded box of the input, since the test window
    /// draws overlay bars.
    fn reserve(s: &InputScene, width: f32, height: f32) {
        s.cells.window.with(
            |window, (input, width, height)| {
                window.layout.with_mut(
                    |layout, (input, width, height)| {
                        layout.get_mut(&input).unwrap().gutter = size(px(width), px(height));
                    },
                    (input, width, height),
                );
            },
            (s.input, width, height),
        );
    }

    /// Runs a left press at `to` on the recorded boxes, with no frame.
    fn press_at(s: &InputScene, cx: &mut TestAppContext, to: Point<Pixels>) {
        s.in_window(cx, |s, window, cx| {
            let mouse = MousePayload::at(
                f32::from(to.x),
                f32::from(to.y),
                inca_document::Modifiers::none(),
            );
            s.dispatcher.range_press(s.input, &mouse, window, cx);
        });
    }

    #[gpui::test]
    fn a_press_beside_a_scrollbar_gutter_measures_the_narrower_track(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        let to = over(&s, 150.0);
        reserve(&s, 15.0, 0.0);

        press_at(&s, cx, to);

        assert_eq!(value(&s), "84");
    }

    #[gpui::test]
    fn the_thumb_above_a_horizontal_gutter_takes_a_press_on_it(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        // The raised thumb reaches this point and the thumb of the full box does not.
        let to = point(over(&s, 104.0).x, over(&s, 104.0).y - px(7.5));
        reserve(&s, 0.0, 15.0);

        press_at(&s, cx, to);

        assert_eq!(value(&s), "50");
    }

    #[gpui::test]
    fn a_window_that_loses_the_drag_fires_change_by_its_blur(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        record(&s, s.input, &[]);

        s.deactivate(cx);
        drag(&s, cx, over(&s, 150.0));

        assert_eq!(value(&s), "23");
        assert_eq!(
            seen(&s, &["change", "blur"])[..2],
            labels(s.input, &["change", "blur"])
        );
    }

    #[gpui::test]
    fn a_window_that_loses_a_drag_back_to_the_focus_value_fires_no_change(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        s.focus(cx, s.input);
        // The focus value is 50 and the value at the press is 51.
        s.key(cx, "up");
        down(&s, cx, over(&s, 102.0), MouseButton::Left);
        drag(&s, cx, over(&s, 100.0));
        record(&s, s.input, &[]);

        s.deactivate(cx);

        assert_eq!(value(&s), "50");
        assert_eq!(seen(&s, &["change"]), Vec::<String>::new());
    }

    #[gpui::test]
    fn a_deactivation_in_the_press_frame_fires_change_before_blur(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        record(&s, s.input, &[]);

        s.press_and_deactivate(cx, over(&s, 50.0));

        assert_eq!(value(&s), "23");
        let mut want = labels(s.input, &["focus", "change", "blur"]);
        want.push("blur@$window".to_owned());
        assert_eq!(seen(&s, &["focus", "change", "blur"]), want);
    }

    #[gpui::test]
    fn a_focus_move_after_a_press_frame_deactivation_fires_no_second_change(
        cx: &mut TestAppContext,
    ) {
        let s = range_scene(cx, &[]);
        record(&s, s.input, &[]);
        s.press_and_deactivate(cx, over(&s, 50.0));
        s.in_window(cx, |scene, window, cx| {
            scene.dispatcher.window_activated(true, window, cx);
        });

        s.focus(cx, s.button);

        assert_eq!(seen(&s, &["change"]), labels(s.input, &["change"]));
    }
}
