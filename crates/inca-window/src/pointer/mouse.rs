// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pointer and mouse events of a move, a press and a release, and the held buttons.

use gpui::{App, Window};
use inca_document::spec_of;
use inca_document::{EventPayload, NO_BUTTON, PointerSource, buttons_mask};
use inca_node::NodeId;

use crate::dispatch::EventDispatcher;

/// `payload` as a pointer event about `button`: the mouse pointer and no click count.
pub(crate) fn pointer_payload(payload: &EventPayload, button: u8) -> EventPayload {
    let mut payload = payload.clone();
    // Every caller passes a mouse payload.
    payload.mouse_mut().into_iter().for_each(|mouse| {
        mouse.button = button;
        mouse.detail = 0;
        mouse.pointer = Some(PointerSource::Mouse);
    });
    payload
}
impl EventDispatcher {
    /// Fires `pointermove` and `mousemove` for a raw move. Boundary events precede them.
    pub(crate) fn pointer_move(
        &self,
        target: NodeId,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        if matches!(payload, EventPayload::Mouse(mouse) if mouse.buttons == 0) {
            self.clear_press(window);
            self.end_bar_drag(None, window, cx);
            // The release was lost, so the recorded buttons are stale.
            self.cells
                .window
                .with_mut(|window, ()| window.held_buttons = 0, ());
            self.state.input_drag.set(None);
            self.state.pointerdown_canceled.set(false);
            self.range_release_lost(payload, window, cx);
        }
        if self.state.bar_drag.get().is_some() {
            return;
        }
        self.range_drag_alive();
        self.begin_pointer(payload, NO_BUTTON, window, cx);
        let target = self.captured_or(target);
        let pointer = pointer_payload(payload, NO_BUTTON);
        self.fire_inner(target, "pointermove", &pointer, window, cx);
        if !self.state.pointerdown_canceled.get() {
            self.fire_inner(target, "mousemove", payload, window, cx);
        }
        if let EventPayload::Mouse(mouse) = payload {
            self.input_drag_to(mouse, window, cx);
            self.range_drag_to(mouse, window, cx);
        }
    }

    /// Fires `pointerdown` for the first button pressed and `pointermove` for another one, then
    /// `mousedown` and the default action of a press.
    pub(crate) fn pointer_down(
        &self,
        target: NodeId,
        button: u8,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        let held = self.cells.window.with(|window, ()| window.held_buttons, ());
        let first = held == 0;
        self.update_held_buttons("mousedown", button);
        self.begin_pointer(payload, button, window, cx);
        let target = self.captured_or(target);
        self.state.press_target.set(Some(target));
        // A second button pressed elsewhere leaves the press on the element of the first one.
        let alone = held & !buttons_mask(button) == 0;
        if button <= 1 && (alone || self.state.pressed_deepest.get().is_none()) {
            self.set_press(target, window);
        }
        let pointer = pointer_payload(payload, button);
        if first {
            let canceled = self.fire_inner(target, "pointerdown", &pointer, window, cx);
            self.state.pointerdown_canceled.set(canceled);
        } else {
            self.fire_inner(target, "pointermove", &pointer, window, cx);
        }
        let mut prevented = self.state.pointerdown_canceled.get();
        if !prevented {
            prevented = self.fire_inner(target, "mousedown", payload, window, cx);
        }
        if button == 0 {
            inca_gpui::set_primary_press_canceled(cx, prevented);
        }
        self.focus_on_press(target, prevented, window, cx);
        self.hold_button(target, window, cx);
        if let (false, EventPayload::Mouse(mouse)) = (prevented, payload) {
            self.input_press(target, mouse, window, cx);
            self.range_press(target, mouse, window, cx);
            self.open_popup_on_press(target, mouse.button, window, cx);
        }
    }

    /// Ends the pressed state, which every release from the page or a scrollbar does, then
    /// releases `button` as [`Self::release_button`] does.
    pub(crate) fn pointer_up(
        &self,
        target: NodeId,
        button: u8,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.clear_press(window);
        self.release_button(target, button, payload, window, cx);
    }

    /// Fires `pointerup` for the last button released and `pointermove` for another one, then
    /// `mouseup`. The last release ends the capture. The pressed state stays as it is.
    pub(crate) fn release_button(
        &self,
        target: NodeId,
        button: u8,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        let last = self.update_held_buttons("mouseup", button) == 0;
        self.range_drag_alive();
        self.begin_pointer(payload, button, window, cx);
        let target = self.captured_or(target);
        let pointer = pointer_payload(payload, button);
        let event = if last { "pointerup" } else { "pointermove" };
        self.fire_inner(target, event, &pointer, window, cx);
        if !self.state.pointerdown_canceled.get() {
            self.fire_inner(target, "mouseup", payload, window, cx);
        }
        self.state.mouse_held.set(None);
        self.input_release(button, window, cx);
        self.range_release(button, window, cx);
        if last {
            self.state.pointerdown_canceled.set(false);
            if self.captured().is_some() {
                self.cells
                    .document
                    .with_mut(|document, ()| document.cancel_capture_request(), ());
                self.process_capture(payload, button, window, cx);
                self.state.captured_release.set(Some((target, button)));
            }
        }
    }

    /// Returns `payload` with its `buttons` bitmask set to
    /// [`WindowState::held_buttons`](crate::WindowState::held_buttons) unless the event carries
    /// the buttons of its own press or release.
    pub(crate) fn with_held_buttons(&self, event: &str, mut payload: EventPayload) -> EventPayload {
        let held = self.cells.window.with(|window, ()| window.held_buttons, ());
        if let Some(mouse) = payload.mouse_mut().filter(|_| !spec_of(event).own_buttons) {
            mouse.buttons = held;
        }
        payload
    }

    /// Updates [`WindowState::held_buttons`](crate::WindowState::held_buttons) for a raw
    /// `"mousedown"` or `"mouseup"` of `button` and returns the new value.
    /// `button` is `MousePayload`'s own field, a public part of `inca-gpui`'s API, so an
    /// out-of-range value (only 0..=4 are ever produced by this crate) is handled:
    /// [`buttons_mask`] maps it to 0.
    pub(crate) fn update_held_buttons(&self, event: &str, button: u8) -> u8 {
        let bit = buttons_mask(button);
        let (down, up) = (event == "mousedown", event == "mouseup");
        self.cells.window.with_mut(
            |window, (bit, down, up)| {
                if down {
                    window.held_buttons |= bit;
                }
                if up {
                    window.held_buttons &= !bit;
                }
                window.held_buttons
            },
            (bit, down, up),
        )
    }

    /// Returns `payload` with `movementX`/`movementY` set to the delta of the
    /// raw pointer move being dispatched, for `mousemove`. Every other event
    /// keeps 0.
    pub(crate) fn with_movement(&self, mut payload: EventPayload, event: &str) -> EventPayload {
        if spec_of(event).movement
            && let EventPayload::Mouse(mouse) = &mut payload
        {
            let (movement_x, movement_y) = self.state.current_movement.get().unwrap_or((0.0, 0.0));
            mouse.movement_x = movement_x;
            mouse.movement_y = movement_y;
        }
        payload
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::test_support::{body_of, remove};
    use std::cell::Cell;
    use std::rc::Rc;

    use crate::tests::pointer::{Scene, scene};
    use crate::tests::{at, fake_dispatcher, mouse_at, request_capture, wheel_at};
    use gpui::TestAppContext;
    use inca_document::EventPayload;
    use inca_gpui::EventSink as _;
    use inca_test_macros::gpui_cases;

    #[gpui::test]
    fn pointerdown_precedes_mousedown(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.down(s.a, 0);
        assert_eq!(
            s.take(),
            [format!("pointerdown@{}", s.a), format!("mousedown@{}", s.a)]
        );
    }

    #[gpui::test]
    fn pointerdown_fires_only_when_first_button_is_pressed(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.down(s.a, 0);
        s.down(s.a, 2);
        let got = s.take();
        let count = |name: &str| got.iter().filter(|e| e.starts_with(name)).count();
        assert_eq!((count("pointerdown"), count("mousedown")), (1, 2));
    }

    #[gpui::test]
    fn pointerup_fires_only_when_last_button_is_released(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.down(s.a, 0);
        s.down(s.a, 2);
        s.take();
        s.up(s.a, s.a, 2);
        let after_first = s
            .take()
            .iter()
            .filter(|e| e.starts_with("pointerup"))
            .count();
        s.up(s.a, s.a, 0);
        let after_last = s
            .take()
            .iter()
            .filter(|e| e.starts_with("pointerup"))
            .count();
        assert_eq!((after_first, after_last), (0, 1));
    }

    #[gpui::test]
    fn pointerup_precedes_mouseup(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.down(s.a, 0);
        s.take();
        s.up(s.a, s.a, 0);
        let a = s.a;
        assert_eq!(
            s.take(),
            [
                format!("pointerup@{a}"),
                format!("mouseup@{a}"),
                format!("click@{a}")
            ]
        );
    }

    #[gpui::test]
    fn extra_button_changes_fire_pointermove(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.down(s.a, 0);
        s.take_walks();
        s.down(s.a, 2);
        s.up(s.a, s.a, 0);
        let got: Vec<_> = s
            .take_walks()
            .iter()
            .filter(|walked| walked.name == "pointermove")
            .map(|walked| (walked.mouse().button, walked.mouse().buttons))
            .collect();
        assert_eq!(got, [(2, 3), (0, 2)]);
    }

    #[gpui::test]
    fn pointermove_shares_movement_with_mousemove(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.moved(s.a, (10.0, 10.0));
        s.take_walks();
        s.moved(s.a, (30.0, 5.0));
        let got: Vec<_> = s
            .take_walks()
            .iter()
            .filter(|walked| walked.name.ends_with("move"))
            .map(|walked| {
                let mouse = walked.mouse();
                (walked.name.clone(), mouse.movement_x, mouse.movement_y)
            })
            .collect();
        assert_eq!(
            got,
            [
                ("pointermove".to_owned(), 20.0, -5.0),
                ("mousemove".to_owned(), 20.0, -5.0)
            ]
        );
    }

    #[gpui::test]
    fn pointer_boundary_events_report_related_targets(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.hover(s.a);
        s.take_walks();
        s.hover(s.b);
        let (a, b) = (s.a, s.b);
        let got: Vec<_> = s
            .take_walks()
            .iter()
            .filter(|walked| walked.name.starts_with("pointer"))
            .map(|walked| {
                format!(
                    "{}@{}<{}:{}",
                    walked.name,
                    walked.target_text(),
                    walked.related().unwrap(),
                    walked.bubbles
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                format!("pointerout@{a}<{b}:true"),
                format!("pointerleave@{a}<{b}:false"),
                format!("pointerover@{b}<{a}:true"),
                format!("pointerenter@{b}<{a}:false"),
            ]
        );
    }

    #[gpui::test]
    fn pointer_boundary_events_come_before_mouse_boundary_events(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.hover(s.a);
        s.take();
        s.moved(s.b, (5.0, 5.0));
        let (a, b) = (s.a, s.b);
        assert_eq!(
            s.take(),
            [
                format!("pointerout@{a}"),
                format!("pointerleave@{a}"),
                format!("pointerover@{b}"),
                format!("pointerenter@{b}"),
                format!("mouseout@{a}"),
                format!("mouseleave@{a}"),
                format!("mouseover@{b}"),
                format!("mouseenter@{b}"),
                format!("pointermove@{b}"),
                format!("mousemove@{b}"),
            ]
        );
    }

    #[gpui::test]
    fn a_canceled_pointerdown_suppresses_mouse_events_until_pointerup(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        let cancel = Rc::new(Cell::new(true));
        s.cancel("pointerdown", Rc::clone(&cancel));
        let root = body_of(&s.cells);
        s.watch(root);
        s.hover(s.a);
        s.take();
        s.down(s.a, 0);
        s.moved_held(s.b, (5.0, 5.0));
        s.up(s.b, s.a, 0);
        let (a, b) = (s.a, s.b);
        let held = s.take();
        cancel.set(false);
        s.moved(s.b, (6.0, 6.0));
        let after_up = s.take();
        s.down(s.a, 0);
        let next = s.take();
        assert_eq!(
            held,
            [
                format!("pointerdown@{a}"),
                format!("pointerout@{a}"),
                format!("pointerleave@{a}"),
                format!("pointerover@{b}"),
                format!("pointerenter@{b}"),
                format!("mouseout@{a}"),
                format!("mouseleave@{a}"),
                format!("mouseover@{b}"),
                format!("mouseenter@{b}"),
                format!("pointermove@{b}"),
                format!("pointerup@{b}"),
                format!("click@{root}"),
            ]
        );
        assert_eq!(
            after_up,
            [format!("pointermove@{b}"), format!("mousemove@{b}")]
        );
        assert_eq!(next, [format!("pointerdown@{a}"), format!("mousedown@{a}")]);
    }

    #[gpui::test]
    fn a_move_with_no_button_ends_the_mouse_event_suppression(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.cancel("pointerdown", Rc::new(Cell::new(true)));
        s.hover(s.a);
        s.down(s.a, 0);
        s.take();
        s.moved_held(s.a, (5.0, 5.0));
        let held = s.take();
        s.moved(s.a, (6.0, 6.0));
        let a = s.a;
        assert_eq!(held, [format!("pointermove@{a}")]);
        assert_eq!(
            s.take(),
            [format!("pointermove@{a}"), format!("mousemove@{a}")]
        );
    }

    #[gpui::test]
    fn deactivating_the_window_resets_the_pointer_state(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        let cells = Rc::clone(&s.cells);
        let a = s.a;
        s.on_walk(move |walked| {
            if walked.name == "pointerdown" {
                request_capture(&cells, a);
                return true;
            }
            false
        });
        s.moved(s.b, (5.0, 5.0));
        s.down(s.a, 0);
        s.moved_held(s.b, (6.0, 6.0));
        s.take();
        let sink = s.dispatcher.clone();
        s.cx.update(|window, cx| sink.window_activated(false, window, cx));
        s.take();
        s.moved(s.b, (7.0, 7.0));
        let b = s.b;
        let got = s.take();
        assert_eq!(
            got.iter()
                .filter(|e| e.starts_with("pointermove") || e.starts_with("mousemove"))
                .collect::<Vec<_>>(),
            [&format!("pointermove@{b}"), &format!("mousemove@{b}")]
        );
        assert!(!got.iter().any(|e| e.starts_with("lostpointercapture")));
        assert!(
            !s.cells
                .document
                .with(inca_document::DocumentState::has_capture_request, a)
        );
        assert_eq!(
            (
                s.cells.window.with(|window, ()| window.held_buttons, ()),
                s.cells.window.with(|window, ()| window.capture_active, ())
            ),
            (0, None)
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::by_pointerdown("pointerdown", true)]
    #[case::by_mousedown("mousedown", true)]
    #[case::by_no_listener("pointerup", false)]
    fn a_primary_press_is_recorded_as_canceled(
        cx: &mut TestAppContext,
        #[case] event: &'static str,
        #[case] want: bool,
    ) {
        let mut s = scene(cx);
        s.cancel(event, Rc::new(Cell::new(true)));
        s.down(s.a, 0);
        // A second button leaves the record of the primary press.
        s.down(s.a, 1);

        assert_eq!(
            s.cx.update(|_, cx| inca_gpui::primary_press_canceled(cx)),
            want
        );
    }

    #[gpui::test]
    fn a_canceled_mousedown_still_clicks(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.cancel("mousedown", Rc::new(Cell::new(true)));
        s.down(s.a, 0);
        s.up(s.a, s.a, 0);
        let a = s.a;
        assert_eq!(
            s.take(),
            [
                format!("pointerdown@{a}"),
                format!("mousedown@{a}"),
                format!("pointerup@{a}"),
                format!("mouseup@{a}"),
                format!("click@{a}")
            ]
        );
    }

    #[gpui::test]
    fn a_move_with_the_left_button_held_reports_buttons_1(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.down(s.a, 0);
        s.take_walks();
        s.moved_held(s.b, (5.0, 5.0));
        let got: Vec<_> = s
            .take_walks()
            .iter()
            .filter(|walked| walked.name.ends_with("move"))
            .map(|walked| (walked.name.clone(), walked.mouse().buttons))
            .collect();
        assert_eq!(
            got,
            [("pointermove".to_owned(), 1), ("mousemove".to_owned(), 1)]
        );
    }

    fn movement_of(payload: &EventPayload) -> (f32, f32) {
        match payload {
            EventPayload::Mouse(mouse) => (mouse.movement_x, mouse.movement_y),
            EventPayload::Wheel(wheel) => (wheel.mouse.movement_x, wheel.mouse.movement_y),
            other => panic!("expected a mouse or wheel payload, got {other:?}"),
        }
    }

    #[gpui::test]
    fn a_second_pointer_moved_in_one_cycle_keeps_the_first_delta(cx: &mut TestAppContext) {
        let (dispatcher, _host, _fake) = fake_dispatcher();
        let cx = cx.add_empty_window();
        cx.update(|_, cx| dispatcher.pointer_moved(at(10.0, 10.0), cx));

        let seen = cx.update(|_, cx| {
            dispatcher.pointer_moved(at(30.0, 5.0), cx);
            dispatcher.pointer_moved(at(100.0, 100.0), cx);
            dispatcher.state.current_movement.get()
        });

        assert_eq!(seen, Some((20.0, -5.0)));
        assert_eq!(dispatcher.state.last_position.get(), Some((30.0, 5.0)));
    }

    #[gpui::test]
    fn pointer_left_makes_the_next_move_report_zero(cx: &mut TestAppContext) {
        let (dispatcher, _host, _fake) = fake_dispatcher();
        let cx = cx.add_empty_window();
        cx.update(|_, cx| dispatcher.pointer_moved(at(10.0, 10.0), cx));

        dispatcher.pointer_left();
        assert_eq!(dispatcher.state.last_position.get(), None);

        let seen = cx.update(|_, cx| {
            dispatcher.pointer_moved(at(50.0, 60.0), cx);
            dispatcher.state.current_movement.get()
        });
        assert_eq!(seen, Some((0.0, 0.0)));
    }

    #[gpui::test]
    fn only_mousemove_takes_the_movement_of_the_raw_move(cx: &mut TestAppContext) {
        let (dispatcher, _host, _fake) = fake_dispatcher();
        let cx = cx.add_empty_window();
        cx.update(|_, cx| dispatcher.pointer_moved(at(10.0, 10.0), cx));

        let (moved, others) = cx.update(|_, cx| {
            dispatcher.pointer_moved(at(30.0, 5.0), cx);
            let moved = dispatcher.with_movement(mouse_at(30.0, 5.0), "mousemove");
            let others = [
                "mouseenter",
                "mouseleave",
                "mouseover",
                "mouseout",
                "mousedown",
                "mouseup",
            ]
            .map(|event| movement_of(&dispatcher.with_movement(mouse_at(30.0, 5.0), event)));
            let wheel = dispatcher.with_movement(wheel_at(30.0, 5.0), "wheel");
            (movement_of(&moved), (others, movement_of(&wheel)))
        });

        assert_eq!(moved, (20.0, -5.0));
        assert_eq!(others, ([(0.0, 0.0); 6], (0.0, 0.0)));
    }

    #[test]
    fn a_mousemove_with_no_raw_move_reports_zero() {
        let (dispatcher, _host, _fake) = fake_dispatcher();

        let payload = dispatcher.with_movement(mouse_at(90.0, 90.0), "mousemove");

        assert_eq!(movement_of(&payload), (0.0, 0.0));
    }

    #[test]
    fn a_click_or_key_payload_is_left_alone() {
        let (dispatcher, _host, _fake) = fake_dispatcher();
        dispatcher.state.last_position.set(Some((10.0, 10.0)));

        let payload = dispatcher.with_movement(EventPayload::None, "click");
        assert_eq!(payload, EventPayload::None);
    }

    /// The pointer rests over `a`, which is removed, and `b` takes its place under the pointer.
    /// Returns the mouse boundary events of the move to `b` as `type@target<related`.
    fn shift_under_pointer(s: &mut Scene) -> Vec<String> {
        s.hover(s.a);
        let root = body_of(&s.cells);
        remove(&s.cells, root, s.a);
        s.take_walks();
        s.hover(s.b);
        mouse_boundary_events(s)
    }

    fn mouse_boundary_events(s: &Scene) -> Vec<String> {
        s.take_walks()
            .iter()
            .filter(|walked| walked.name.starts_with("mouse"))
            .map(|walked| format!("{}<{}", walked.label(), walked.related().unwrap()))
            .collect()
    }

    #[gpui::test]
    fn a_node_shifted_under_a_still_pointer_gets_over_and_enter(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        let root = body_of(&s.cells);

        let got = shift_under_pointer(&mut s);

        let b = s.b;
        assert_eq!(
            got,
            [
                format!("mouseover@{b}<{root}"),
                format!("mouseenter@{b}<{root}")
            ]
        );
    }

    #[gpui::test]
    fn a_move_after_the_shift_leaves_from_the_node_that_took_the_removed_place(
        cx: &mut TestAppContext,
    ) {
        let mut s = scene(cx);
        shift_under_pointer(&mut s);
        let c = crate::tests::node_under_body(&s.cells);

        s.hover(c);

        let b = s.b;
        assert_eq!(
            mouse_boundary_events(&s),
            [
                format!("mouseout@{b}<{c}"),
                format!("mouseleave@{b}<{c}"),
                format!("mouseover@{c}<{b}"),
                format!("mouseenter@{c}<{b}"),
            ]
        );
    }
}
