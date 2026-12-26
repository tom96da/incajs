// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The focus handle of each node that can take focus, and the focus events of a transition.

use std::cell::Cell;
use std::collections::HashMap;

use gpui::{App, FocusHandle, Window};

use inca_document::{EventPayload, FocusPlan, FocusStep, FocusTransition};
use inca_gpui::EventSink;
use inca_jsfence::ScopedCell;
use inca_node::NodeId;

use crate::view::WindowState;

/// Dispatches `blur`, `focusout`, `focus` and `focusin`, in that order, for whichever of
/// `blurred`/`focused` `transition` carries. Each carries the other node as `relatedTarget`. See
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

/// The `FocusHandle` of each node that can take focus. Only `apply` writes the handles,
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
    /// Applies `plan` to the handles of `cell` and to the focus of `window`: creates the handle of
    /// each gained node that has none, drops the handles of the lost nodes, runs the steps and
    /// parks. `gpui` is called outside the borrows. Returns `plan`.
    pub(crate) fn apply(
        cell: &ScopedCell<WindowState>,
        plan: FocusPlan,
        window: &mut Window,
        cx: &mut App,
    ) -> FocusPlan {
        let missing = cell.with(
            |state, mut gained: Vec<NodeId>| {
                gained.retain(|node| !state.focus.handles.contains_key(node));
                gained
            },
            plan.gained.clone(),
        );
        let created: Vec<_> = missing
            .into_iter()
            .map(|node| (node, cx.focus_handle()))
            .collect();
        let parked = (plan.park && cell.with(|state, ()| state.focus.parked.is_none(), ()))
            .then(|| cx.focus_handle());
        let (plan, targets, parked) = cell.with_mut(
            |state, (plan, created, parked): (FocusPlan, Vec<_>, Option<FocusHandle>)| {
                let registry = &mut state.focus;
                for (node, handle) in created {
                    registry.handles.entry(node).or_insert(handle);
                }
                let targets: Vec<_> = plan
                    .steps
                    .iter()
                    .map(|step| match *step {
                        FocusStep::Focus(node) => registry.handle(node),
                        FocusStep::Blur => None,
                    })
                    .collect();
                for node in &plan.lost {
                    registry.handles.remove(node);
                }
                if let Some(handle) = parked {
                    registry.parked.get_or_insert(handle);
                }
                let parked = registry.parked_handle().filter(|_| plan.park);
                (plan, targets, parked)
            },
            (plan, created, parked),
        );
        for (step, handle) in plan.steps.iter().zip(targets) {
            match *step {
                FocusStep::Focus(node) => {
                    // An earlier plan or the `gained` of this one gave every focused node a handle.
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
        if let Some(parked) = parked
            && window.focused(cx).is_none()
        {
            parked.focus(window, cx);
        }
        plan
    }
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

    /// The node of `handle`, the handle the window focuses. The parked handle maps to none.
    #[must_use]
    pub fn focused_node(&self, handle: &FocusHandle) -> Option<NodeId> {
        if self.parked.as_ref() == Some(handle) {
            return None;
        }
        let node = self
            .last_focused
            .get()
            .filter(|last| self.handles.get(last) == Some(handle))
            .or_else(|| node_for(&self.handles, handle));
        self.last_focused.set(node);
        node
    }

    /// The handle the top element tracks, once a frame `apply` has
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
    use crate::test_support::{append, body_of, remove};
    use crate::tests::*;
    use gpui::TestAppContext;
    use std::rc::Rc;

    #[gpui::test]
    fn a_frame_gives_a_handle_to_the_nodes_with_a_tab_index_only(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(2);
        cells.document.with_mut(
            |document, id| document.remove_attribute(id, "tabindex").unwrap(),
            ids[1],
        );

        frame(cx, &cells);

        assert!(cells.focus_handle(ids[0]).is_some());
        assert!(cells.focus_handle(ids[1]).is_none());
    }

    #[gpui::test]
    fn a_focus_request_for_a_node_without_a_handle_is_ignored(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(1);
        cells.document.with_mut(
            |document, id| document.remove_attribute(id, "tabindex").unwrap(),
            ids[0],
        );
        cells
            .document
            .with_mut(|document, id| document.request_focus(id, true), ids[0]);

        let transitions = frame(cx, &cells);

        assert!(transitions.is_empty());
        assert_eq!(held(cx, &cells), None);
    }

    #[gpui::test]
    fn changing_tabindex_keeps_the_focused_handle(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(1);
        cells
            .document
            .with_mut(|document, id| document.request_focus(id, true), ids[0]);
        frame(cx, &cells);
        let before = cells.focus_handle(ids[0]).unwrap();

        cells.document.with_mut(
            |document, id| document.set_attribute(id, "tabindex", "-1").unwrap(),
            ids[0],
        );
        let transitions = frame(cx, &cells);

        assert_eq!(cells.focus_handle(ids[0]), Some(before));
        assert!(transitions.is_empty());
        assert!(handle_focused(cx, &cells, ids[0]));
    }

    #[gpui::test]
    fn removing_tabindex_drops_the_handle_and_releases_the_window(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(1);
        cells
            .document
            .with_mut(|document, id| document.request_focus(id, true), ids[0]);
        frame(cx, &cells);
        let held_handle = cells.focus_handle(ids[0]).unwrap();

        cells.document.with_mut(
            |document, id| document.remove_attribute(id, "tabindex").unwrap(),
            ids[0],
        );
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
        cells
            .document
            .with_mut(|document, id| document.request_focus(id, false), ids[0]);
        frame(cx, &cells);
        let before = cells.focus_handle(ids[0]).unwrap();

        let parent = body_of(&cells);
        remove(&cells, parent, ids[0]);
        append(&cells, parent, ids[0]);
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
        let parent = body_of(&cells);
        remove(&cells, parent, ids[0]);
        let _ = cells.document.with_mut_both(
            &cells.window,
            |document, window, id| document.destroy_node(window, id),
            ids[0],
        );
        cells
            .document
            .with_mut(|document, id| document.request_focus(id, false), ids[0]);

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
        cells
            .document
            .with_mut(|document, id| document.request_focus(id, false), ids[0]);
        frame(cx, &cells);
        observe(cx, &cells);
        cells
            .document
            .with_mut(inca_document::DocumentState::drop_focus_in, ids[0]);

        let transitions = frame(cx, &cells);

        assert!(transitions.is_empty());
        assert!(!handle_focused(cx, &cells, ids[0]));
        assert!(cells.focus_handle(ids[1]).is_some());
    }

    #[gpui::test]
    fn a_node_focused_elsewhere_after_a_drop_keeps_its_focus(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(2);
        cells
            .document
            .with_mut(|document, id| document.request_focus(id, false), ids[0]);
        frame(cx, &cells);
        observe(cx, &cells);
        cells
            .document
            .with_mut(inca_document::DocumentState::drop_focus_in, ids[0]);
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
        cells
            .document
            .with_mut(|document, id| document.request_focus(id, false), ids[0]);
        frame(cx, &cells);
        observe(cx, &cells);
        cells
            .document
            .with_mut(|document, ()| document.set_window_blurred(true), ());
        cells
            .document
            .with_mut(inca_document::DocumentState::drop_focus_in, ids[0]);

        let first = frame(cx, &cells);
        cells
            .document
            .with_mut(|document, ()| document.set_window_blurred(false), ());
        let handle = cells.focus_handle(ids[0]).unwrap();
        cx.update(|window, cx| handle.focus(window, cx));
        let second = frame(cx, &cells);

        assert!(first.is_empty());
        assert_eq!(events(&second), [(None, Some(ids[0]))]);
        assert!(handle_focused(cx, &cells, ids[0]));
    }

    /// Applies a plan that gains `node` and returns its handle.
    fn gain(cx: &mut gpui::VisualTestContext, cells: &Cells, node: NodeId) -> Option<FocusHandle> {
        cx.update(|window, cx| {
            let mut plan = FocusPlan::default();
            plan.gained = vec![node];
            let _ = FocusRegistry::apply(&cells.window, plan, window, cx);
        });
        cells.focus_handle(node)
    }

    #[gpui::test]
    fn a_node_gained_again_keeps_its_handle(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, _wake) = crate::test_support::cells();

        let first = gain(cx, &cells, 1);
        let second = gain(cx, &cells, 1);

        assert!(first.is_some());
        assert_eq!(first, second);
    }

    #[gpui::test]
    fn forget_lets_a_later_call_mint_a_new_handle(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, _wake) = crate::test_support::cells();

        let before = gain(cx, &cells, 1);
        cells
            .window
            .with_mut(|window, node| window.focus.forget(node), 1);
        let after = gain(cx, &cells, 1);

        assert_ne!(before, after);
        assert!(after.is_some());
    }

    #[gpui::test]
    fn a_tab_onto_a_node_shown_since_the_last_frame_focuses_its_new_handle(
        cx: &mut TestAppContext,
    ) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(1);
        cells.document.with_mut(
            |document, id| document.set_attribute(id, "hidden", "").unwrap(),
            ids[0],
        );
        frame(cx, &cells);
        cells.document.with_mut(
            |document, id| document.remove_attribute(id, "hidden").unwrap(),
            ids[0],
        );

        let target = tab(cx, &cells, false);

        assert_eq!(target, Some(ids[0]));
        assert!(handle_focused(cx, &cells, ids[0]));
    }
}
