// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The end of a range drag whose release the window never saw.

use gpui::{App, Window};
use inca_document::{EventPayload, NO_BUTTON};

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Ends a drag whose release the window never saw, when the move `payload` arrives with no
    /// button held. The events of the release that the capture and the value
    /// cause fire before the hover follows the pointer.
    pub(crate) fn range_release_lost(
        &self,
        payload: &EventPayload,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some((node, _)) = self.range_drag_alive() else {
            return;
        };
        let pressed = self.range_pressed();
        self.end_range_drag();
        self.cells
            .document
            .with_mut(inca_document::DocumentState::release_capture_request, node);
        let released = self.process_capture(payload, NO_BUTTON, window, cx);
        self.commit_range(node, pressed, window, cx);
        if released {
            self.report_hover(self.deepest_hovered(), window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::rc::Rc;

    use gpui::{Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
    use inca_jsfence::ScopedCell;

    use crate::test_support::has_state;
    use crate::tests::input::{
        InputScene, act_at, down, drag, labels, on_walk, over, point_at, range_scene, record, seen,
        settle, up, value,
    };
    use crate::tests::request_capture;

    /// A move of the pointer with the button `pressed`.
    fn hover_to(
        s: &InputScene,
        cx: &mut TestAppContext,
        to: Point<Pixels>,
        pressed: Option<MouseButton>,
    ) {
        let mut visual = VisualTestContext::from_window(s.window.into(), cx);
        visual.simulate_mouse_move(to, pressed, Modifiers::none());
        settle(s, cx);
    }

    /// A range pressed and dragged to 77.
    fn dragged_to_77(cx: &mut TestAppContext) -> InputScene {
        let s = range_scene(cx, &[]);
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        drag(&s, cx, over(&s, 150.0));
        record(&s, s.input, &[]);
        s
    }

    const LOST: &[&str] = &[
        "input",
        "lostpointercapture",
        "change",
        "pointerout",
        "pointerleave",
        "pointerover",
        "pointerenter",
        "mouseout",
        "mouseleave",
        "mouseover",
        "mouseenter",
        "pointermove",
        "mousemove",
    ];

    #[gpui::test]
    fn a_move_with_no_button_over_the_range_ends_its_drag(cx: &mut TestAppContext) {
        let s = dragged_to_77(cx);
        let to = over(&s, 100.0);

        hover_to(&s, cx, to, None);

        let names = ["lostpointercapture", "change", "pointermove", "mousemove"];
        assert_eq!(seen(&s, LOST), labels(s.input, &names));
        assert_eq!(value(&s), "77");
        assert!(!has_state(&s.cells, s.input, ":active"));
        assert!(has_state(&s.cells, s.input, ":hover"));
    }

    #[gpui::test]
    fn a_move_with_no_button_off_the_range_moves_the_hover_after_change(cx: &mut TestAppContext) {
        let s = dragged_to_77(cx);
        let to = point_at(&s, s.button, 2.0);

        hover_to(&s, cx, to, None);

        let (range, button) = (s.input, s.button);
        let want = [
            labels(range, &["lostpointercapture", "change"]),
            labels(range, &["pointerout", "pointerleave"]),
            labels(button, &["pointerover", "pointerenter"]),
            labels(range, &["mouseout", "mouseleave"]),
            labels(button, &["mouseover", "mouseenter"]),
            labels(button, &["pointermove", "mousemove"]),
        ]
        .concat();
        assert_eq!(seen(&s, LOST), want);
        assert_eq!(value(&s), "77");
        assert!(!has_state(&s.cells, s.input, ":active"));
        assert!(has_state(&s.cells, s.button, ":hover"));
    }

    #[gpui::test]
    fn a_move_with_no_button_reports_buttons_0(cx: &mut TestAppContext) {
        let s = dragged_to_77(cx);
        let buttons = Rc::new(ScopedCell::new(Vec::new()));
        let log = Rc::clone(&buttons);
        on_walk(&s, move |walked| {
            if ["pointermove", "mousemove"].contains(&walked.name.as_str()) {
                log.with_mut(Vec::push, walked.mouse().buttons);
            }
            false
        });

        hover_to(&s, cx, over(&s, 100.0), None);

        assert_eq!(buttons.with(|log, ()| log.clone(), ()), [0, 0]);
    }

    #[gpui::test]
    fn a_drag_ended_by_a_lost_release_fires_change_once(cx: &mut TestAppContext) {
        let s = dragged_to_77(cx);

        hover_to(&s, cx, over(&s, 100.0), None);
        hover_to(&s, cx, over(&s, 110.0), None);
        s.focus(cx, s.button);

        assert_eq!(seen(&s, &["change"]), labels(s.input, &["change"]));
    }

    #[gpui::test]
    fn a_late_release_after_a_lost_one_fires_no_change(cx: &mut TestAppContext) {
        let s = dragged_to_77(cx);
        let to = over(&s, 100.0);
        hover_to(&s, cx, to, None);
        record(&s, s.input, &[]);

        up(&s, cx, to);

        assert_eq!(
            seen(&s, &["pointerup", "mouseup", "change"]),
            labels(s.input, &["pointerup", "mouseup"])
        );
    }

    #[gpui::test]
    fn a_press_after_a_lost_release_starts_a_drag_from_the_kept_value(cx: &mut TestAppContext) {
        let s = dragged_to_77(cx);
        hover_to(&s, cx, over(&s, 100.0), None);
        record(&s, s.input, &[]);
        // The thumb at 77 is 150 px in.
        let thumb = over(&s, 150.0);

        down(&s, cx, thumb, MouseButton::Left);
        drag(&s, cx, over(&s, 50.0));
        drag(&s, cx, thumb);
        up(&s, cx, thumb);

        assert_eq!(value(&s), "77");
        assert_eq!(
            seen(&s, &["pointerdown", "input", "change"]),
            labels(s.input, &["pointerdown", "input", "input"])
        );
    }

    #[gpui::test]
    fn a_lost_release_at_the_pressed_value_fires_no_change(cx: &mut TestAppContext) {
        let s = dragged_to_77(cx);
        drag(&s, cx, over(&s, 100.0));
        record(&s, s.input, &[]);

        hover_to(&s, cx, over(&s, 100.0), None);

        assert_eq!(value(&s), "50");
        assert_eq!(seen(&s, &["change"]), Vec::<String>::new());
    }

    #[gpui::test]
    fn a_lost_release_under_a_script_capture_keeps_that_capture(cx: &mut TestAppContext) {
        let s = range_scene(cx, &[]);
        let button = s.button;
        act_at(&s, s.input, "pointerdown", move |cells| {
            request_capture(cells, button);
        });
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        drag(&s, cx, over(&s, 150.0));
        record(&s, s.input, &[]);

        hover_to(&s, cx, over(&s, 100.0), None);

        assert_eq!(
            seen(&s, &["lostpointercapture", "change", "pointermove"]),
            [
                labels(s.input, &["change"]),
                labels(button, &["pointermove"])
            ]
            .concat()
        );
        assert_eq!(s.dispatcher.state.range_drag.get(), None);
    }

    #[gpui::test]
    fn a_move_with_the_right_button_held_keeps_the_drag(cx: &mut TestAppContext) {
        let s = dragged_to_77(cx);

        hover_to(&s, cx, over(&s, 100.0), Some(MouseButton::Right));

        assert_eq!(value(&s), "50");
        assert_eq!(s.dispatcher.state.range_drag.get(), Some(s.input));
    }
}
