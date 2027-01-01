// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The capture of the pointer by a node.

use gpui::{App, Window};
use inca_document::EventPayload;
use inca_node::NodeId;

use super::pointer_payload;
use crate::dispatch::EventDispatcher;
use inca_document::EventTargetId;

impl EventDispatcher {
    /// Makes the pending capture the active one. Fires `lostpointercapture` at the old target,
    /// which is `document` when that node left the tree, then `gotpointercapture` at the new one.
    /// The events copy `payload` with the given `button`. Returns whether the capture changed.
    pub(crate) fn process_capture(
        &self,
        payload: &EventPayload,
        button: u8,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let held = self.captured();
        let (pending, lost) = self.cells.document.with_mut(
            |document, held: Option<NodeId>| {
                let pending = document.drop_stale_capture_request();
                let lost = held.map(|node| {
                    if document.tree().is_connected(node) {
                        EventTargetId::Node(node)
                    } else {
                        EventTargetId::Node(document.document())
                    }
                });
                (pending, lost)
            },
            held,
        );
        let got = pending.map(EventTargetId::Node);
        if lost == got {
            return false;
        }
        self.cells
            .window
            .with_mut(|window, pending| window.capture_active = pending, pending);
        let capture = pointer_payload(payload, button);
        for (event, target) in [("lostpointercapture", lost), ("gotpointercapture", got)] {
            match target {
                Some(EventTargetId::Node(node)) => {
                    self.fire(node, event, &capture, window, cx);
                }
                Some(global) => self.fire_at_global(global, event, &capture, window, cx),
                None => {}
            }
        }
        true
    }

    /// The node holding the capture.
    pub(crate) fn captured(&self) -> Option<NodeId> {
        self.cells
            .window
            .with(|window, ()| window.capture_active, ())
    }

    /// The node the pointer events of an input over `target` go to.
    pub(super) fn captured_or(&self, target: NodeId) -> NodeId {
        self.captured().unwrap_or(target)
    }

    /// The deepest container the hover events follow: the capturing node, else `physical`.
    pub(crate) fn hover_target(&self, physical: Option<NodeId>) -> Option<NodeId> {
        self.captured().or(physical)
    }

    /// Applies a capture change a script requested, and reports the boundary events it causes.
    pub(super) fn begin_pointer(
        &self,
        payload: &EventPayload,
        button: u8,
        window: &mut Window,
        cx: &mut App,
    ) {
        // A drag that lost its range releases its capture before the event goes anywhere.
        self.range_drag_alive();
        if self.process_capture(payload, button, window, cx) {
            self.report_hover_with(self.deepest_hovered(), button, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::test_support::{append, document_node, has_state};
    use crate::tests::input::{down, labels, over, range_scene, record, seen};
    use crate::tests::pointer::{Scene, scene};

    use gpui::{MouseButton, TestAppContext};
    use inca_document::{EventPayload, MousePayload, PointerSource};
    use inca_gpui::EventSink;
    use inca_test_macros::gpui_cases;

    /// A scene where a press on `a` captures `capturer` from its `pointerdown` listener. The
    /// pointer is hovering `a`.
    fn captured(cx: &mut TestAppContext, capturer: &str) -> Scene {
        let mut s = scene(cx);
        let target = if capturer == "a" { s.a } else { s.b };
        s.capture_on_pointerdown(target);
        s.hover(s.a);
        s.down(s.a, 0);
        s.take();
        s
    }

    fn only<'a>(events: &'a [String], prefixes: &[&str]) -> Vec<&'a String> {
        events
            .iter()
            .filter(|e| prefixes.iter().any(|p| e.starts_with(p)))
            .collect()
    }

    #[gpui::test]
    fn pointer_capture_starts_before_the_next_pointer_event(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.capture_on_pointerdown(s.b);
        s.hover(s.a);
        s.take();
        s.down(s.a, 0);
        let (a, b) = (s.a, s.b);
        assert_eq!(
            s.take(),
            [format!("pointerdown@{a}"), format!("mousedown@{a}")]
        );
        s.moved(a, (2.0, 2.0));
        assert_eq!(
            s.take()[..3],
            [
                format!("gotpointercapture@{b}"),
                format!("pointerout@{a}"),
                format!("pointerleave@{a}"),
            ]
        );
    }

    #[gpui::test]
    fn captured_pointer_motion_does_not_follow_physical_boundaries(cx: &mut TestAppContext) {
        let mut s = captured(cx, "a");
        let b = s.b;
        s.moved(b, (5.0, 5.0));
        s.moved(b, (6.0, 6.0));
        let got = s.take();
        assert_eq!(
            only(
                &got,
                &["pointerover", "pointerout", "mouseover", "mouseout"]
            ),
            Vec::<&String>::new()
        );
    }

    #[gpui::test]
    fn pointermove_and_mousemove_keep_capture_target(cx: &mut TestAppContext) {
        let mut s = captured(cx, "a");
        let (a, b) = (s.a, s.b);
        s.moved(b, (5.0, 5.0));
        assert_eq!(
            only(&s.take(), &["pointermove", "mousemove"]),
            [&format!("pointermove@{a}"), &format!("mousemove@{a}")]
        );
    }

    #[gpui::test]
    fn pointer_capture_survives_nonfinal_button_release(cx: &mut TestAppContext) {
        let mut s = captured(cx, "a");
        let (a, b) = (s.a, s.b);
        s.down(a, 2);
        s.up(b, a, 2);
        s.moved(b, (5.0, 5.0));
        let got = s.take();
        assert_eq!(only(&got, &["lostpointercapture"]), Vec::<&String>::new());
        assert!(got.contains(&format!("pointermove@{a}")));
    }

    #[gpui::test]
    fn pointer_capture_ends_after_final_pointerup(cx: &mut TestAppContext) {
        let mut s = captured(cx, "a");
        let (a, b) = (s.a, s.b);
        s.moved(b, (5.0, 5.0));
        s.take();
        s.up(b, a, 0);
        assert_eq!(
            s.take(),
            [
                format!("pointerup@{a}"),
                format!("mouseup@{a}"),
                format!("lostpointercapture@{a}"),
                format!("click@{a}"),
                format!("pointerout@{a}"),
                format!("pointerleave@{a}"),
                format!("pointerover@{b}"),
                format!("pointerenter@{b}"),
                format!("mouseout@{a}"),
                format!("mouseleave@{a}"),
                format!("mouseover@{b}"),
                format!("mouseenter@{b}"),
            ]
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::click(0, "click")]
    #[case::auxclick(1, "auxclick")]
    fn captured_click_and_auxclick_keep_the_pointerup_target(
        cx: &mut TestAppContext,
        button: u8,
        click: &str,
    ) {
        let mut s = scene(cx);
        s.capture_on_pointerdown(s.b);
        s.down(s.a, button);
        s.moved(s.a, (5.0, 5.0));
        s.take();
        s.up(s.a, s.a, button);
        let b = s.b;
        assert!(s.take().contains(&format!("{click}@{b}")));
    }

    #[gpui::test]
    fn captured_dblclick_keeps_the_pointerup_target(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.capture_on_pointerdown(s.b);
        s.down(s.a, 0);
        s.moved(s.a, (5.0, 5.0));
        s.take();
        s.up_counted(s.a, s.a, 0, 2);
        let b = s.b;
        assert!(s.take().contains(&format!("dblclick@{b}")));
    }

    #[gpui::test]
    fn pointer_capture_replacement_releases_previous_target(cx: &mut TestAppContext) {
        let mut s = captured(cx, "a");
        let (a, b) = (s.a, s.b);
        s.moved_held(a, (2.0, 2.0));
        s.take();
        s.set_capture(b);
        s.moved_held(a, (3.0, 3.0));
        assert_eq!(
            only(&s.take(), &["lost", "got"]),
            [
                &format!("lostpointercapture@{a}"),
                &format!("gotpointercapture@{b}")
            ]
        );
    }

    #[gpui::test]
    fn setting_the_same_pointer_capture_is_a_noop(cx: &mut TestAppContext) {
        let mut s = captured(cx, "a");
        let a = s.a;
        s.set_capture(a);
        s.moved(a, (2.0, 2.0));
        s.set_capture(a);
        s.moved(a, (3.0, 3.0));
        let got = s.take();
        assert_eq!(
            only(&got, &["got", "lost"]),
            [&format!("gotpointercapture@{a}")]
        );
    }

    #[gpui::test]
    fn pointer_capture_release_is_pending_until_next_pointer_event(cx: &mut TestAppContext) {
        let mut s = captured(cx, "a");
        let (a, b) = (s.a, s.b);
        s.moved(b, (5.0, 5.0));
        s.take();
        s.release_capture(a);
        assert_eq!(s.take(), Vec::<String>::new());
        s.moved(b, (6.0, 6.0));
        let got = s.take();
        assert_eq!(
            got[..4],
            [
                format!("lostpointercapture@{a}"),
                format!("pointerout@{a}"),
                format!("pointerleave@{a}"),
                format!("pointerover@{b}"),
            ]
        );
        assert_eq!(only(&got, &["pointermove"]), [&format!("pointermove@{b}")]);
    }

    #[gpui::test]
    fn pointer_capture_follows_a_node_that_is_moved(cx: &mut TestAppContext) {
        let mut s = captured(cx, "a");
        let (a, b) = (s.a, s.b);
        s.moved(a, (2.0, 2.0));
        append(&s.cells, b, a);
        s.take();
        s.moved(b, (5.0, 5.0));
        let got = s.take();
        assert_eq!(only(&got, &["lostpointercapture"]), Vec::<&String>::new());
        assert!(got.contains(&format!("pointermove@{a}")));
    }

    #[gpui::test]
    fn the_contextmenu_of_a_captured_press_goes_to_the_pointerdown_target(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.capture_on_pointerdown(s.a);
        s.down(s.a, 2);
        s.moved(s.b, (5.0, 5.0));
        s.down(s.b, 0);
        s.take();
        let sink = s.dispatcher.clone();
        let payload = EventPayload::Mouse(MousePayload {
            pointer: Some(PointerSource::Mouse),
            ..MousePayload::at(1.0, 1.0, inca_document::Modifiers::none())
        });
        s.cx.update(|window, cx| EventSink::fire(&sink, s.b, "contextmenu", &payload, window, cx));
        assert_eq!(s.take(), [format!("contextmenu@{}", s.a)]);
    }

    #[gpui::test]
    fn removed_capture_reports_loss_at_document(cx: &mut TestAppContext) {
        let mut s = captured(cx, "a");
        let (a, b) = (s.a, s.b);
        s.moved(a, (2.0, 2.0));
        let document = document_node(&s.cells);
        s.watch(document);
        s.take();
        drop(s.cells.document.with_mut_both(
            &s.cells.window,
            |document, window, a| document.destroy_node(window, a),
            a,
        ));
        s.moved(b, (5.0, 5.0));
        let got = s.take();
        assert_eq!(
            only(&got, &["lost"]),
            [&format!("lostpointercapture@{document}")]
        );
        assert!(!got.iter().any(|e| e.ends_with(&format!("@{a}"))));
    }

    #[gpui::test]
    fn deactivating_the_window_fires_lostpointercapture_at_the_captured_target(
        cx: &mut TestAppContext,
    ) {
        let mut s = captured(cx, "a");
        let a = s.a;
        s.moved(a, (2.0, 2.0));
        s.take();
        let sink = s.dispatcher.clone();
        s.cx.update(|window, cx| sink.window_activated(false, window, cx));
        assert_eq!(s.take(), [format!("lostpointercapture@{a}")]);
    }

    #[gpui::test]
    fn the_hover_state_follows_the_node_under_the_pointer_while_a_capture_is_active(
        cx: &mut TestAppContext,
    ) {
        let mut s = captured(cx, "b");
        let a = s.a;
        s.moved(a, (2.0, 2.0));
        s.moved(a, (3.0, 3.0));

        assert!(has_state(&s.cells, s.a, ":hover"));
        assert!(!has_state(&s.cells, s.b, ":hover"));
    }

    #[gpui::test]
    fn mouseenter_follows_the_capturing_node_while_the_pointer_is_over_another(
        cx: &mut TestAppContext,
    ) {
        let mut s = captured(cx, "b");
        let (a, b) = (s.a, s.b);
        s.moved(a, (2.0, 2.0));
        let got = s.take();

        assert!(got.contains(&format!("mouseenter@{b}")));
        assert!(!got.contains(&format!("mouseenter@{a}")));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::on_the_page(false)]
    #[case::on_a_bar(true)]
    fn a_second_press_first_ends_a_drag_that_lost_its_range(
        cx: &mut TestAppContext,
        #[case] on_bar: bool,
    ) {
        let s = range_scene(cx, &[]);
        down(&s, cx, over(&s, 50.0), MouseButton::Left);
        s.set_attribute("disabled");
        record(&s, s.input, &[]);
        let button = s.button;

        s.in_window(cx, |s, window, cx| {
            let payload =
                EventPayload::Mouse(MousePayload::at(0.0, 0.0, inca_document::Modifiers::none()));
            if on_bar {
                s.dispatcher.bar_press(button, 2, &payload, window, cx);
            } else {
                s.dispatcher.pointer_down(button, 2, &payload, window, cx);
            }
        });

        let names = ["lostpointercapture"];
        assert_eq!(seen(&s, &names), labels(s.input, &names));
    }
}
