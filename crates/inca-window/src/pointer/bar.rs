// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pointer events of a press on a scrollbar. They go to the scroll container, move no focus
//! and fire no `click`. A press leaves the pressed state as it is, and a release ends it.

use gpui::{App, Window};
use inca_document::{EventPayload, NO_BUTTON};
use inca_node::NodeId;

use super::pointer_payload;
use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Fires `pointerdown` for the first button pressed and `pointermove` for another one, then
    /// `mousedown`, at the container `target` of a bar.
    pub(crate) fn bar_press(
        &self,
        target: NodeId,
        button: u8,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        let first = self.cells.window.with(|window, ()| window.held_buttons, ()) == 0;
        self.update_held_buttons("mousedown", button);
        self.begin_pointer(payload, button, window, cx);
        let target = self.captured_or(target);
        self.state.press_target.set(Some(target));
        let pointer = pointer_payload(payload, button);
        if first {
            let canceled = self.fire_inner(target, "pointerdown", &pointer, window, cx);
            self.state.pointerdown_canceled.set(canceled);
        } else {
            self.fire_inner(target, "pointermove", &pointer, window, cx);
        }
        if !self.state.pointerdown_canceled.get() {
            self.fire_inner(target, "mousedown", payload, window, cx);
        }
    }

    /// Ends the freeze of the pointer moves and the hover state for a thumb drag: the freeze of
    /// the container `only`, or the freeze of any container for `None`. It fires the boundary
    /// events for the pointer's position.
    pub(crate) fn end_bar_drag(&self, only: Option<NodeId>, window: &mut Window, cx: &mut App) {
        let held = self.state.bar_drag.get();
        if held.is_some() && only.is_none_or(|node| held == Some(node)) {
            self.state.bar_drag.set(None);
            self.report_hover_with(self.deepest_hovered(), NO_BUTTON, window, cx);
        }
    }

    /// Releases `button` at the container `target` of a bar as the page does, with no `click`.
    pub(crate) fn bar_release(
        &self,
        target: NodeId,
        button: u8,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.pointer_up(target, button, payload, window, cx);
        // The page reports the hover of an ended capture after its clicks.
        if let Some((_, button)) = self.state.captured_release.take() {
            self.report_hover_with(self.deepest_hovered(), button, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::input::{
        InputScene, down, input_scene, labels, over, range_scene, record, seen, settle, value,
    };
    use crate::tests::pointer::scene;
    use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext};
    use inca_document::{EventPayload, MousePayload};

    #[gpui::test]
    fn a_bar_press_and_release_fire_the_pointer_and_mouse_events_at_the_container(
        cx: &mut TestAppContext,
    ) {
        let mut s = scene(cx);
        s.bar_down(s.a, 0);
        s.bar_up(s.a, 0);
        let a = s.a;
        assert_eq!(
            s.take(),
            [
                format!("pointerdown@{a}"),
                format!("mousedown@{a}"),
                format!("pointerup@{a}"),
                format!("mouseup@{a}"),
            ]
        );
    }

    #[gpui::test]
    fn a_bar_press_during_a_capture_goes_to_the_capturing_node(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.capture_on_pointerdown(s.a);
        s.down(s.a, 0);
        s.moved_held(s.a, (5.0, 5.0));
        s.take();

        s.bar_down(s.b, 2);
        s.bar_up(s.b, 2);

        let a = s.a;
        assert_eq!(
            s.take(),
            [
                format!("pointermove@{a}"),
                format!("mousedown@{a}"),
                format!("pointermove@{a}"),
                format!("mouseup@{a}"),
            ]
        );
    }

    #[gpui::test]
    fn a_canceled_pointerdown_on_a_bar_suppresses_the_mouse_events(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.cancel("pointerdown", std::rc::Rc::new(std::cell::Cell::new(true)));
        s.bar_down(s.a, 0);
        s.bar_up(s.a, 0);
        let a = s.a;
        assert_eq!(
            s.take(),
            [format!("pointerdown@{a}"), format!("pointerup@{a}")]
        );
    }

    #[gpui::test]
    fn a_second_button_on_a_bar_fires_pointermove_until_the_last_release(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.bar_down(s.a, 0);
        s.bar_down(s.a, 2);
        s.bar_up(s.a, 2);
        s.bar_up(s.a, 0);
        let a = s.a;
        let got: Vec<_> = s
            .take()
            .into_iter()
            .filter(|e| e.starts_with("pointer"))
            .collect();
        assert_eq!(
            got,
            [
                format!("pointerdown@{a}"),
                format!("pointermove@{a}"),
                format!("pointermove@{a}"),
                format!("pointerup@{a}"),
            ]
        );
    }

    #[gpui::test]
    fn the_last_release_on_a_bar_ends_a_pointer_capture(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.capture_on_pointerdown(s.a);
        s.bar_down(s.a, 0);
        s.bar_up(s.a, 0);
        let a = s.a;
        assert!(s.take().contains(&format!("lostpointercapture@{a}")));
        assert!(
            !s.cells
                .document
                .with(inca_document::DocumentState::has_capture_request, a)
        );
        assert_eq!(
            s.cells.window.with(|window, ()| window.capture_active, ()),
            None
        );
    }

    /// The events of a move over `b` with the left button held during a drag of `a`.
    fn held_move_during_a_drag(cx: &mut TestAppContext) -> Vec<String> {
        let mut s = scene(cx);
        s.hover(s.a);
        s.take();
        s.bar_drag(s.a, true);
        s.moved_held(s.b, (5.0, 5.0));
        s.take()
    }

    #[gpui::test]
    fn a_thumb_drag_fires_no_pointer_or_mouse_move(cx: &mut TestAppContext) {
        let got = held_move_during_a_drag(cx);
        let moves = |e: &String| e.starts_with("pointermove") || e.starts_with("mousemove");
        assert!(!got.iter().any(moves), "{got:?}");
    }

    #[gpui::test]
    fn a_thumb_drag_fires_no_boundary_event(cx: &mut TestAppContext) {
        let got = held_move_during_a_drag(cx);
        assert!(got.is_empty(), "{got:?}");
    }

    #[gpui::test]
    fn a_move_with_no_button_held_fires_mousemove_during_a_drag(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.hover(s.a);
        s.take();
        s.bar_drag(s.a, true);
        s.moved(s.b, (5.0, 5.0));
        let b = s.b;
        assert!(s.take().contains(&format!("mousemove@{b}")));
    }

    #[gpui::test]
    fn the_end_of_a_drag_fires_the_boundary_events_after_the_mouseup(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.hover(s.a);
        s.take();
        s.bar_down(s.a, 0);
        s.bar_drag(s.a, true);
        s.dispatcher
            .state
            .hovered
            .with_mut(|set, node| *set = [node].into(), s.b);
        s.bar_up(s.a, 0);
        s.bar_drag(s.a, false);
        let (a, b) = (s.a, s.b);
        let got = s.take();
        let order: Vec<_> = [
            format!("mouseup@{a}"),
            format!("mouseout@{a}"),
            format!("mouseleave@{a}"),
            format!("mouseover@{b}"),
            format!("mouseenter@{b}"),
        ]
        .iter()
        .map(|event| got.iter().position(|e| e == event).unwrap())
        .collect();
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{got:?}");
    }

    #[gpui::test]
    fn the_end_of_another_containers_drag_leaves_the_freeze_in_place(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.bar_drag(s.b, true);
        s.bar_drag(s.a, false);
        assert_eq!(s.dispatcher.state.bar_drag.get(), Some(s.b));
    }

    #[gpui::test]
    fn the_release_that_ends_a_capture_fires_the_boundary_events_at_the_pointer(
        cx: &mut TestAppContext,
    ) {
        let mut s = scene(cx);
        s.capture_on_pointerdown(s.a);
        s.hover(s.a);
        s.bar_down(s.a, 0);
        s.dispatcher
            .state
            .hovered
            .with_mut(|set, node| *set = [node].into(), s.b);
        s.take();
        s.bar_up(s.a, 0);
        let b = s.b;
        assert!(s.take().contains(&format!("mouseover@{b}")));
    }

    /// The payload of a bar press or release, whose position no test here reads.
    fn payload() -> EventPayload {
        EventPayload::Mouse(MousePayload::at(0.0, 0.0, inca_document::Modifiers::none()))
    }

    /// Presses the secondary button on the bar of `bar`, then releases `button` there.
    fn press_and_release(s: &InputScene, cx: &mut TestAppContext, button: u8) {
        let bar = s.button;
        s.in_window(cx, |s, window, cx| {
            s.dispatcher.bar_press(bar, 2, &payload(), window, cx);
            s.dispatcher
                .bar_release(bar, button, &payload(), window, cx);
        });
    }

    #[gpui::test]
    fn a_left_release_over_a_scrollbar_ends_the_drag(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        record(&s, s.input, &[]);
        press_and_release(&s, cx, 0);
        let mut visual = VisualTestContext::from_window(s.window.into(), cx);
        visual.simulate_mouse_move(over(&s, 150.0), Some(MouseButton::Right), Modifiers::none());
        settle(&s, cx);

        assert_eq!(value(&s), "23");
        assert_eq!(seen(&s, &["change"]), labels(s.input, &["change"]));
    }

    #[gpui::test]
    fn a_left_release_over_a_scrollbar_ends_a_text_selection_drag(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcdefgh");
        down(&s, cx, over(&s, 0.0), MouseButton::Left);
        press_and_release(&s, cx, 0);
        let before = s.state();

        let mut visual = VisualTestContext::from_window(s.window.into(), cx);
        visual.simulate_mouse_move(over(&s, 60.0), Some(MouseButton::Right), Modifiers::none());
        settle(&s, cx);

        assert_eq!(s.state(), before);
    }

    #[gpui::test]
    fn a_release_on_a_bar_first_ends_a_drag_that_lost_its_range(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        let bar = s.button;
        s.in_window(cx, |s, window, cx| {
            s.dispatcher.bar_press(bar, 2, &payload(), window, cx);
        });
        s.set_attribute("disabled");
        record(&s, s.input, &[]);

        s.in_window(cx, |s, window, cx| {
            s.dispatcher.bar_release(bar, 0, &payload(), window, cx);
        });

        let names = ["lostpointercapture", "pointermove", "mouseup"];
        let mut want = labels(s.input, &names[..1]);
        want.extend(labels(bar, &names[1..]));
        assert_eq!(seen(&s, &names), want);
    }
}
