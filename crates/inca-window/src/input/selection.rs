// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `select` and `selectionchange` events of a text control, fired in a task of their own.

use std::rc::Rc;

use gpui::{App, Window};
use inca_document::EventPayload;

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Queues one task that fires the `select` and `selectionchange` events that selection
    /// changes queued. It does nothing without an event or while a task waits.
    pub(crate) fn schedule_selection_events(&self, window: &Window, cx: &mut App) {
        if !self
            .cells
            .document
            .with(|document, ()| document.has_selection_events(), ())
            || self.state.selection_scheduled.replace(true)
        {
            return;
        }
        let handle = window.window_handle();
        // Weak, so a dropped session leaves the task nothing to run.
        let script = Rc::downgrade(&self.script);
        let cells = Rc::downgrade(&self.cells);
        let state = Rc::downgrade(&self.state);
        cx.spawn(async move |cx| {
            cx.update(|cx| {
                // A closed window has no listener left to reach.
                handle
                    .update(cx, |_, window, cx| {
                        let (Some(script), Some(cells), Some(state)) =
                            (script.upgrade(), cells.upgrade(), state.upgrade())
                        else {
                            return;
                        };
                        EventDispatcher {
                            script,
                            cells,
                            state,
                        }
                        .fire_selection_events(window, cx);
                    })
                    .ok();
            });
        })
        .detach();
    }

    /// Fires the queued events in the order they were queued. An event that a listener queues
    /// waits for the next task.
    fn fire_selection_events(&self, window: &mut Window, cx: &mut App) {
        self.state.selection_scheduled.set(false);
        let events = self
            .cells
            .document
            .with_mut(|document, ()| document.take_selection_events(), ());
        for (node, event) in events {
            self.fire(node, event, &EventPayload::None, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::tests::input::{InputScene, act_at, input_scene, mouse_of, record, types};
    use gpui::TestAppContext;
    use inca_document::MousePayload;
    use inca_gpui::InputRequest;
    use inca_test_macros::gpui_cases;

    const EVENTS: [&str; 2] = ["select", "selectionchange"];

    /// Draws a frame and runs the tasks that wait, so no event of the setup is left.
    fn settle(s: &InputScene, cx: &mut TestAppContext) {
        s.draw(cx);
        cx.run_until_parked();
    }

    /// Puts the caret at `caret` and settles.
    fn settle_selection(s: &InputScene, cx: &mut TestAppContext, caret: usize) {
        s.select(caret, caret);
        settle(s, cx);
    }

    #[gpui::test]
    fn shift_right_fires_select_then_selectionchange(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        s.focus(cx, s.input);
        settle_selection(&s, cx, 0);
        record(&s, s.input, &EVENTS);
        s.key(cx, "shift-right");
        assert_eq!(types(&s), ["select", "selectionchange"]);
    }

    #[gpui::test]
    fn a_press_fires_one_selectionchange(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        settle_selection(&s, cx, 0);
        record(&s, s.input, &EVENTS);
        s.press(cx, 13.0, false);
        cx.run_until_parked();
        assert_eq!(types(&s), ["selectionchange"]);
    }

    /// A move at `x` with the left button held.
    fn held_at(x: f32) -> MousePayload {
        MousePayload {
            buttons: 1,
            ..mouse_of(x, 0, false)
        }
    }

    #[gpui::test]
    fn a_drag_fires_selectionchange_for_each_move_without_a_frame(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        s.press(cx, 1.0, false);
        settle(&s, cx);
        record(&s, s.input, &EVENTS);
        for x in [7.0, 13.0, 19.0] {
            s.pointer(cx, "mousemove", s.input, held_at(x));
            cx.run_until_parked();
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
        s.pointer(cx, "mousemove", s.input, held_at(drag_to));
        settle(&s, cx);
        record(&s, s.input, &EVENTS);
        s.fake.reach_nothing();

        s.release(cx, drag_to);
        cx.run_until_parked();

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
        assert_eq!(types(&s), Vec::<&str>::new());
    }

    #[gpui::test]
    fn a_select_request_fires_select_then_selectionchange(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        settle_selection(&s, cx, 0);
        record(&s, s.input, &EVENTS);
        s.request(cx, InputRequest::Select(0..2));
        cx.run_until_parked();
        assert_eq!(types(&s), ["select", "selectionchange"]);
    }

    #[gpui::test]
    fn a_listener_that_changes_the_selection_gets_one_more_event(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        let input = s.input;
        act_at(&s, input, "selectionchange", move |cells| {
            let end = cells.document.with_mut(
                |document, input| document.text_control(input).unwrap().selection().end,
                input,
            );
            cells.document.with_mut(
                |document, (input, end)| {
                    document.select_text_control_bytes(input, 0, (end + 1).min(2));
                },
                (input, end),
            );
        });
        settle_selection(&s, cx, 0);
        record(&s, s.input, &["selectionchange"]);
        settle_selection(&s, cx, 0);
        // The write, then the listener's moves to 0..1 and to 0..2.
        assert_eq!(types(&s), ["selectionchange"; 3]);
    }
}
