// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The focus handle of each node that can take focus, and the focus events of a transition.

use std::cell::Cell;
use std::collections::HashMap;

use gpui::{App, FocusHandle, Window};

use inca_document::{EventPayload, FocusPlan, FocusStep, FocusTransition};
use inca_gpui::EventSink;
use inca_node::NodeId;

/// Dispatches `blur`, `focusout`, `focus` and `focusin`, in that order, for whichever of
/// `blurred`/`focused` `transition` carries. Each carries the other node as `relatedTarget`. Call
/// after releasing whatever borrow produced the transition. See
/// [`crate::Cells::apply_focus`].
pub fn dispatch_transition(
    transition: &FocusTransition,
    dispatch: &(impl EventSink + Clone + 'static),
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(blurred) = transition.blurred() {
        let payload = EventPayload::Focus {
            related_target: transition.focused(),
        };
        for event in ["blur", "focusout"] {
            dispatch.fire(blurred, event, &payload, window, cx);
        }
    }
    if let Some(focused) = transition.focused() {
        let payload = EventPayload::Focus {
            related_target: transition.blurred(),
        };
        for event in ["focus", "focusin"] {
            dispatch.fire(focused, event, &payload, window, cx);
        }
    }
}

/// The `FocusHandle` of each node that can take focus. Only [`Self::apply`] writes the handles,
/// and a freed node drops its handle.
#[derive(Debug, Default)]
pub struct FocusRegistry {
    pub(super) handles: HashMap<NodeId, FocusHandle>,
    // Holds the window's focus while no node does, so key events reach the
    // top element. It maps to no node.
    pub(super) parked: Option<FocusHandle>,
    /// The node [`Self::focused_node`] found last, which the next call tries first.
    last_focused: Cell<Option<NodeId>>,
}

impl FocusRegistry {
    /// Applies `plan` to the handles and to the focus of `window`: creates the handle of each
    /// gained node that has none, runs the steps, drops the handles of the lost nodes and parks.
    pub fn apply(&mut self, plan: &FocusPlan, window: &mut Window, cx: &mut App) {
        for &node in &plan.gained {
            get_or_create(&mut self.handles, node, cx);
        }
        for step in &plan.steps {
            match *step {
                FocusStep::Focus(node) => {
                    let handle = self.handles.get(&node);
                    // A plan focuses only a node it tracks, and each tracked node has a handle.
                    debug_assert!(
                        handle.is_some(),
                        "the focus plan names {node}, which has no handle"
                    );
                    if let Some(handle) = handle {
                        handle.focus(window, cx);
                    }
                }
                FocusStep::Blur => window.blur(cx),
            }
        }
        for node in &plan.lost {
            self.handles.remove(node);
        }
        if plan.park {
            let parked = self.parked.get_or_insert_with(|| cx.focus_handle());
            if window.focused(cx).is_none() {
                parked.focus(window, cx);
            }
        }
    }
}

fn get_or_create(
    handles: &mut HashMap<NodeId, FocusHandle>,
    node_id: NodeId,
    cx: &mut App,
) -> FocusHandle {
    handles
        .entry(node_id)
        .or_insert_with(|| cx.focus_handle())
        .clone()
}

fn node_for(handles: &HashMap<NodeId, FocusHandle>, handle: &FocusHandle) -> Option<NodeId> {
    handles
        .iter()
        .find(|(_, h)| *h == handle)
        .map(|(&id, _)| id)
}

impl FocusRegistry {
    /// The handle to `.track_focus(...)` `node_id` with, if it has one.
    /// This is the handle an [`EventSink`] returns from [`EventSink::focus_handle`].
    #[must_use]
    pub fn handle(&self, node_id: NodeId) -> Option<FocusHandle> {
        self.handles.get(&node_id).cloned()
    }

    /// Whether any node can take focus.
    #[must_use]
    pub fn has_handles(&self) -> bool {
        !self.handles.is_empty()
    }

    /// The node whose handle `window` focuses right now.
    #[must_use]
    pub fn focused_node(&self, window: &Window, cx: &App) -> Option<NodeId> {
        let handle = window.focused(cx)?;
        if self.parked.as_ref() == Some(&handle) {
            return None;
        }
        let node = self
            .last_focused
            .get()
            .filter(|last| self.handles.get(last) == Some(&handle))
            .or_else(|| node_for(&self.handles, &handle));
        self.last_focused.set(node);
        node
    }

    /// The handle the top element tracks, once a frame [`Self::apply`] has
    /// run. It holds the window's focus while no node is focused.
    #[must_use]
    pub fn parked_handle(&self) -> Option<FocusHandle> {
        self.parked.clone()
    }

    /// Drops `node_id`'s handle. Call it for every node a destroyed subtree freed, with the
    /// `forget` of the document.
    pub(crate) fn forget(&mut self, node_id: NodeId) {
        self.handles.remove(&node_id);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::Cells;
    use crate::test_support::body;
    use crate::tests::*;
    use gpui::TestAppContext;
    use std::rc::Rc;

    #[gpui::test]
    fn a_frame_gives_a_handle_to_the_nodes_with_a_tab_index_only(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(2);
        cells
            .document
            .borrow_mut()
            .remove_attribute(ids[1], "tabindex")
            .unwrap();

        frame(cx, &cells);

        assert!(cells.focus_handle(ids[0]).is_some());
        assert!(cells.focus_handle(ids[1]).is_none());
    }

    #[gpui::test]
    fn a_focus_request_for_a_node_without_a_handle_is_ignored(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(1);
        cells
            .document
            .borrow_mut()
            .remove_attribute(ids[0], "tabindex")
            .unwrap();
        cells.document.borrow_mut().request_focus(ids[0], true);

        let transitions = frame(cx, &cells);

        assert!(transitions.is_empty());
        assert_eq!(held(cx, &cells), None);
    }

    #[gpui::test]
    fn changing_tabindex_keeps_the_focused_handle(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(1);
        cells.document.borrow_mut().request_focus(ids[0], true);
        frame(cx, &cells);
        let before = cells.focus_handle(ids[0]).unwrap();

        cells
            .document
            .borrow_mut()
            .set_attribute(ids[0], "tabindex", "-1")
            .unwrap();
        let transitions = frame(cx, &cells);

        assert_eq!(cells.focus_handle(ids[0]), Some(before));
        assert!(transitions.is_empty());
        assert!(handle_focused(cx, &cells, ids[0]));
    }

    #[gpui::test]
    fn removing_tabindex_drops_the_handle_and_releases_the_window(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(1);
        cells.document.borrow_mut().request_focus(ids[0], true);
        frame(cx, &cells);
        let held_handle = cells.focus_handle(ids[0]).unwrap();

        cells
            .document
            .borrow_mut()
            .remove_attribute(ids[0], "tabindex")
            .unwrap();
        let transitions = frame(cx, &cells);

        assert!(cells.focus_handle(ids[0]).is_none());
        assert!(!cx.update(|window, _| held_handle.is_focused(window)));
        assert_eq!(events(&transitions), [(Some(ids[0]), None)]);
    }

    /// Focuses the only stop, removes it and appends it again before the next frame.
    fn remove_and_add_before_a_frame(
        cx: &mut gpui::VisualTestContext,
    ) -> (Rc<Cells>, NodeId, FocusHandle, Vec<FocusTransition>) {
        let (cells, ids) = stops(1);
        cells.document.borrow_mut().request_focus(ids[0], false);
        frame(cx, &cells);
        let before = cells.focus_handle(ids[0]).unwrap();

        let parent = body(&cells.document.borrow());
        let mut document = cells.document.borrow_mut();
        document
            .remove_child(&*cells.window.borrow(), parent, ids[0])
            .unwrap();
        document
            .append_child(&*cells.window.borrow(), parent, ids[0])
            .unwrap();
        drop(document);
        let transitions = frame(cx, &cells);
        (cells, ids[0], before, transitions)
    }

    #[gpui::test]
    fn a_node_removed_and_added_before_a_frame_keeps_its_handle(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, id, before, _) = remove_and_add_before_a_frame(cx);

        assert_eq!(cells.focus_handle(id), Some(before));
    }

    #[gpui::test]
    fn a_node_removed_and_added_before_a_frame_loses_the_focus(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, id, _, transitions) = remove_and_add_before_a_frame(cx);

        assert!(transitions.is_empty());
        assert!(!handle_focused(cx, &cells, id));
    }

    #[gpui::test]
    fn a_destroyed_node_loses_its_handle_and_takes_no_focus(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(1);
        frame(cx, &cells);
        let parent = body(&cells.document.borrow());
        let mut document = cells.document.borrow_mut();
        document
            .remove_child(&*cells.window.borrow(), parent, ids[0])
            .unwrap();
        let _ = document.destroy_node(&mut *cells.window.borrow_mut(), ids[0]);
        document.request_focus(ids[0], false);
        drop(document);

        let transitions = frame(cx, &cells);

        assert!(cells.focus_handle(ids[0]).is_none());
        assert!(transitions.is_empty());
        assert_eq!(held(cx, &cells), None);
    }

    #[gpui::test]
    fn a_frame_parks_the_window_focus_without_a_transition_or_a_node(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, _) = stops(0);

        for _ in 0..2 {
            assert!(frame(cx, &cells).is_empty());
            assert!(cx.update(|window, cx| window.focused(cx).is_some()));
            assert_eq!(held(cx, &cells), None);
        }
    }

    #[gpui::test]
    fn dropping_the_focus_of_a_node_releases_the_window_silently_at_the_next_frame(
        cx: &mut TestAppContext,
    ) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(2);
        cells.document.borrow_mut().request_focus(ids[0], false);
        frame(cx, &cells);
        observe(cx, &cells);
        cells.document.borrow_mut().drop_focus_in(ids[0]);

        let transitions = frame(cx, &cells);

        assert!(transitions.is_empty());
        assert!(!handle_focused(cx, &cells, ids[0]));
        assert!(cells.focus_handle(ids[1]).is_some());
    }

    #[gpui::test]
    fn a_node_focused_elsewhere_after_a_drop_keeps_its_focus(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(2);
        cells.document.borrow_mut().request_focus(ids[0], false);
        frame(cx, &cells);
        observe(cx, &cells);
        cells.document.borrow_mut().drop_focus_in(ids[0]);
        // Focus moves outside the frame.
        let other = cells.focus_handle(ids[1]).unwrap();
        cx.update(|window, cx| other.focus(window, cx));

        frame(cx, &cells);

        assert!(handle_focused(cx, &cells, ids[1]));
    }

    #[gpui::test]
    fn a_drop_on_an_inactive_window_leaves_nothing_owed_after_the_frame(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(1);
        cells.document.borrow_mut().request_focus(ids[0], false);
        frame(cx, &cells);
        observe(cx, &cells);
        cells.document.borrow_mut().set_window_blurred(true);
        cells.document.borrow_mut().drop_focus_in(ids[0]);

        let first = frame(cx, &cells);
        cells.document.borrow_mut().set_window_blurred(false);
        let handle = cells.focus_handle(ids[0]).unwrap();
        cx.update(|window, cx| handle.focus(window, cx));
        let second = frame(cx, &cells);

        assert!(first.is_empty());
        assert_eq!(events(&second), [(None, Some(ids[0]))]);
        assert!(handle_focused(cx, &cells, ids[0]));
    }

    #[gpui::test]
    fn get_or_create_reuses_the_same_handle_for_one_node(cx: &mut TestAppContext) {
        let mut registry = FocusRegistry::default();
        let cx = cx.add_empty_window();

        let (first, second) = cx.update(|_, cx| {
            let first = get_or_create(&mut registry.handles, 1, cx);
            let second = get_or_create(&mut registry.handles, 1, cx);
            (first, second)
        });

        assert_eq!(first, second);
    }

    #[gpui::test]
    fn forget_lets_a_later_call_mint_a_new_handle(cx: &mut TestAppContext) {
        let mut registry = FocusRegistry::default();
        let cx = cx.add_empty_window();

        let before = cx.update(|_, cx| get_or_create(&mut registry.handles, 1, cx));
        registry.forget(1);
        let after = cx.update(|_, cx| get_or_create(&mut registry.handles, 1, cx));

        assert_ne!(before, after);
        assert!(registry.handle(1).is_some());
    }
}
