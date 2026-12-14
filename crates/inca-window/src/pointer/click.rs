// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `click`, `auxclick` and `dblclick` that the release of a pointer completes.

use gpui::{App, MouseButton, MouseUpEvent, Window};
use inca_gpui::click_payload;
use inca_node::NodeId;

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Fires the `click`, `auxclick` and `dblclick` the release of `event` completes, at the
    /// nearest common ancestor of `pressed` and `released`, or at `captured` when a capture ended.
    pub(crate) fn fire_clicks(
        &self,
        event: &MouseUpEvent,
        pressed: Option<NodeId>,
        released: NodeId,
        captured: Option<NodeId>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(pressed) = pressed else {
            return;
        };
        let Some(start) = captured.or_else(|| self.common_ancestor(pressed, released)) else {
            return;
        };
        let mut payload = click_payload(event);
        if event.button != MouseButton::Left {
            self.fire(start, "auxclick", &payload, window, cx);
            return;
        }
        self.fire(start, "click", &payload, window, cx);
        if event.click_count == 2 {
            // `dblclick` carries the mouse fields only.
            payload
                .mouse_mut()
                .into_iter()
                .for_each(|mouse| mouse.pointer = None);
            self.fire(start, "dblclick", &payload, window, cx);
        }
    }

    /// The nearest node that is `a`, `b` or an ancestor of both.
    fn common_ancestor(&self, a: NodeId, b: NodeId) -> Option<NodeId> {
        let above_b = self.path_from(b);
        self.path_from(a).into_iter().find(|i| above_b.contains(i))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::tests::{Walked, fake_dispatcher, tree_of_three};
    use gpui::{MouseButton, MouseUpEvent, TestAppContext};
    use inca_gpui::EventSink as _;
    use rstest::rstest;

    #[rstest]
    #[case::sibling(2, 3, 1)]
    #[case::parent_of_the_other(2, 1, 1)]
    #[case::the_same_node(2, 2, 2)]
    #[case::ancestor_of_the_other(2, 0, 0)]
    fn common_ancestor_is_the_nearest_node_above_both(
        #[case] a: usize,
        #[case] b: usize,
        #[case] expected: usize,
    ) {
        let (dispatcher, cells, _fake) = fake_dispatcher();
        let [outer, parent, child] = tree_of_three(&cells);
        let other = {
            let mut h = cells.document.borrow_mut();
            let other = h.create_node("div").unwrap();
            h.append_child(&*cells.window.borrow(), parent, other)
                .unwrap();
            other
        };
        let nodes = [outer, parent, child, other];
        assert_eq!(
            dispatcher.common_ancestor(nodes[a], nodes[b]),
            Some(nodes[expected])
        );
    }

    #[gpui::test]
    fn a_left_release_clicks_only_when_both_nodes_share_an_ancestor(cx: &mut TestAppContext) {
        let (dispatcher, cells, fake) = fake_dispatcher();
        let [_, parent, a] = tree_of_three(&cells);
        let (b, apart) = {
            let mut h = cells.document.borrow_mut();
            let b = h.create_node("div").unwrap();
            h.append_child(&*cells.window.borrow(), parent, b).unwrap();
            (b, h.create_node("div").unwrap())
        };
        let release = MouseUpEvent {
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        };
        let cx = cx.add_empty_window();
        let mut clicked = |pressed, released| {
            cx.update(|window, cx| {
                dispatcher.pointer_released(&release, pressed, released, window, cx);
            });
            let walks = fake.take();
            walks
                .iter()
                .filter(|walked| walked.name == "click")
                .map(Walked::target_text)
                .collect::<Vec<_>>()
        };

        assert_eq!(
            clicked(Some(a), b),
            [parent.to_string()],
            "siblings share the parent"
        );
        assert!(clicked(Some(a), apart).is_empty(), "no common ancestor");
        assert!(clicked(None, a).is_empty(), "no press container");

        drop(
            cells
                .document
                .borrow_mut()
                .destroy_node(&mut *cells.window.borrow_mut(), b),
        );
        assert!(clicked(Some(a), b).is_empty(), "the release node is gone");
        assert!(clicked(Some(b), a).is_empty(), "the press node is gone");
    }

    #[gpui::test]
    fn a_release_of_another_button_fires_auxclick_and_no_click(cx: &mut TestAppContext) {
        let (dispatcher, cells, fake) = fake_dispatcher();
        let [_, _, a] = tree_of_three(&cells);
        let release = MouseUpEvent {
            button: MouseButton::Middle,
            click_count: 1,
            ..Default::default()
        };
        let cx = cx.add_empty_window();

        cx.update(|window, cx| dispatcher.pointer_released(&release, Some(a), a, window, cx));

        let names: Vec<_> = fake.take().into_iter().map(|walked| walked.name).collect();
        assert!(names.contains(&"auxclick".to_owned()));
        assert!(!names.contains(&"click".to_owned()));
    }

    #[gpui::test]
    fn the_release_of_a_second_click_fires_click_then_dblclick_without_pointer_fields(
        cx: &mut TestAppContext,
    ) {
        let (dispatcher, cells, fake) = fake_dispatcher();
        let [_, _, a] = tree_of_three(&cells);
        let release = MouseUpEvent {
            button: MouseButton::Left,
            click_count: 2,
            ..Default::default()
        };
        let cx = cx.add_empty_window();

        cx.update(|window, cx| dispatcher.pointer_released(&release, Some(a), a, window, cx));

        let walks: Vec<_> = fake
            .take()
            .into_iter()
            .filter(|walked| matches!(walked.name.as_str(), "click" | "dblclick"))
            .collect();
        assert_eq!(
            walks
                .iter()
                .map(|walked| walked.name.as_str())
                .collect::<Vec<_>>(),
            ["click", "dblclick"]
        );
        assert!(walks[0].mouse().pointer.is_some());
        assert!(walks[1].mouse().pointer.is_none());
    }
}
