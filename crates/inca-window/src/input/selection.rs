// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `select` and `selectionchange` events of a text control, fired before a frame.

use gpui::{App, Window};
use inca_document::EventPayload;

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Fires the `select` and `selectionchange` events that selection changes queued, in the
    /// order they were queued, and requests another frame when a listener queued an event again.
    pub(crate) fn fire_selection_events(&self, window: &mut Window, cx: &mut App) {
        let events = self.cells.document.borrow_mut().take_selection_events();
        for (node, event) in events {
            self.fire(node, event, &EventPayload::None, window, cx);
        }
        if self.cells.document.borrow().has_selection_events() {
            window.request_animation_frame();
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::tests::input::{act_at, input_scene, mouse_of, record, types};
    use gpui::TestAppContext;
    use inca_gpui::InputRequest;
    use inca_test_macros::gpui_cases;

    const EVENTS: [&str; 2] = ["select", "selectionchange"];

    #[gpui::test]
    fn shift_right_fires_select_then_selectionchange_before_the_frame(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        s.focus(cx, s.input);
        s.select(0, 0);
        s.draw(cx);
        record(&s, s.input, &EVENTS);
        s.key(cx, "shift-right");
        assert_eq!(types(&s), ["select", "selectionchange"]);
    }

    #[gpui::test]
    fn a_press_fires_one_selectionchange(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        s.select(0, 0);
        s.draw(cx);
        record(&s, s.input, &EVENTS);
        s.press(cx, 13.0, false);
        s.draw(cx);
        assert_eq!(types(&s), ["selectionchange"]);
    }

    #[gpui::test]
    fn a_drag_fires_selectionchange_for_each_move(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        s.press(cx, 1.0, false);
        s.draw(cx);
        record(&s, s.input, &EVENTS);
        for x in [7.0, 13.0, 19.0] {
            s.pointer(cx, "mousemove", s.input, mouse_of(x, 0, false));
            s.draw(cx);
        }
        assert_eq!(types(&s), ["selectionchange"; 3]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::over_characters(19.0, vec!["select"])]
    #[case::collapsed(1.0, vec![])]
    fn the_release_of_a_drag_fires_select_without_a_listener_on_its_path(
        cx: &mut TestAppContext,
        #[case] drag_to: f32,
        #[case] want: Vec<&str>,
    ) {
        let s = input_scene(cx, "abc");
        s.press(cx, 1.0, false);
        s.draw(cx);
        s.pointer(cx, "mousemove", s.input, mouse_of(drag_to, 0, false));
        s.draw(cx);
        record(&s, s.input, &EVENTS);
        s.draw(cx);
        s.fake.reach_nothing();

        s.release(cx, drag_to);

        assert_eq!(types(&s), want);
    }

    /// The frame callbacks that wait after `keys` pressed in an input with the caret at its start.
    fn frames_after(cx: &mut TestAppContext, keys: &str) -> usize {
        let s = input_scene(cx, "abc");
        s.focus(cx, s.input);
        s.select(0, 0);
        s.draw(cx);
        s.key(cx, keys);
        s.in_window(cx, |_, window, cx| window.simulate_next_frame(cx))
    }

    #[gpui::test]
    fn queued_selection_events_with_no_listener_request_no_extra_frame(cx: &mut TestAppContext) {
        let none_queued = frames_after(cx, "left");

        let queued = frames_after(cx, "shift-right");

        assert_eq!(queued, none_queued);
    }

    #[gpui::test]
    fn tab_into_an_input_fires_select_then_selectionchange(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        s.focus(cx, s.button);
        record(&s, s.input, &EVENTS);
        s.key(cx, "shift-tab");
        assert_eq!(types(&s), ["select", "selectionchange"]);
    }

    #[gpui::test]
    fn tab_into_an_input_with_all_selected_fires_no_selection_event(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        s.focus(cx, s.button);
        s.key(cx, "shift-tab");
        s.focus(cx, s.button);
        record(&s, s.input, &EVENTS);
        s.key(cx, "shift-tab");
        assert_eq!(types(&s), [] as [&str; 0]);
    }

    #[gpui::test]
    fn a_select_request_fires_select_then_selectionchange(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        s.select(0, 0);
        s.draw(cx);
        record(&s, s.input, &EVENTS);
        s.request(cx, InputRequest::Select(0..2));
        s.draw(cx);
        assert_eq!(types(&s), ["select", "selectionchange"]);
    }

    #[gpui::test]
    fn a_listener_that_changes_the_selection_gets_one_more_event_next_frame(
        cx: &mut TestAppContext,
    ) {
        let s = input_scene(cx, "abc");
        let input = s.input;
        act_at(&s, input, "selectionchange", move |cells| {
            let mut document = cells.document.borrow_mut();
            let end = document.text_control(input).unwrap().selection().end;
            document.select_text_control_bytes(input, 0..(end + 1) % 3, false);
        });
        s.select(0, 0);
        s.draw(cx);
        record(&s, s.input, &["selectionchange"]);
        s.draw(cx);
        assert_eq!(types(&s), ["selectionchange"]);
        s.draw(cx);
        assert_eq!(types(&s), ["selectionchange"]);
    }
}
