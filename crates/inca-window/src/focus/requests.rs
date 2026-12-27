// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The frame that applies the queued focus and blur requests.

use gpui::{App, Window};
use inca_document::FocusTransition;

use crate::Cells;
use crate::focus::FocusRegistry;

impl Cells {
    /// Applies the queued focus requests of the document as a frame does: records the node the
    /// window focuses, plans the frame and applies the plan to the handles and the window's focus.
    /// Returns each transition the plan reports. Call it once per frame, before the element tree
    /// that needs the resulting `track_focus` wiring is built, and when the window loses its
    /// activation.
    ///
    /// The transitions are returned and not dispatched here, so the caller fires them after the
    /// borrows of the cells end. An [`inca_gpui::EventSink`] that re-borrows a cell while firing
    /// would otherwise panic with "already mutably borrowed".
    pub fn apply_focus(&self, window: &mut Window, cx: &mut App) -> Vec<FocusTransition> {
        self.observe_focus(window, cx);
        let plan = self
            .document
            .with_mut(|document, ()| document.plan_focus_frame(), ());
        FocusRegistry::apply(&self.window, plan, window, cx).transitions
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::test_support::{body_of, remove};
    use crate::tests::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn a_queued_focus_moves_the_window_focus_and_returns_its_transition(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(2);
        frame(cx, &cells);
        cells
            .document
            .with_mut(|document, id| document.request_focus(id, false), ids[1]);

        let transitions = frame(cx, &cells);

        assert_eq!(events(&transitions), [(None, Some(ids[1]))]);
        assert_eq!(held(cx, &cells), Some(ids[1]));
        assert!(handle_focused(cx, &cells, ids[1]));
    }

    #[gpui::test]
    fn a_queued_blur_releases_the_window_focus_and_returns_its_transition(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(1);
        cells
            .document
            .with_mut(|document, id| document.request_focus(id, false), ids[0]);
        frame(cx, &cells);
        cells
            .document
            .with_mut(inca_document::DocumentState::request_blur, ids[0]);

        let transitions = frame(cx, &cells);

        assert_eq!(events(&transitions), [(Some(ids[0]), None)]);
        assert_eq!(held(cx, &cells), None);
        assert!(!handle_focused(cx, &cells, ids[0]));
    }

    #[gpui::test]
    fn a_frame_returns_the_focus_the_window_took_ahead_of_the_blur_it_owes(
        cx: &mut TestAppContext,
    ) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(1);
        frame(cx, &cells);
        let handle = cells.focus_handle(ids[0]).unwrap();
        // Focus moves outside the frame.
        cx.update(|window, cx| handle.focus(window, cx));
        cells.document.with_mut(
            |document, id| document.remove_attribute(id, "tabindex").unwrap(),
            ids[0],
        );

        let transitions = frame(cx, &cells);

        assert_eq!(
            events(&transitions),
            [(None, Some(ids[0])), (Some(ids[0]), None)]
        );
        assert_eq!(held(cx, &cells), None);
    }

    #[gpui::test]
    fn a_disconnected_focused_node_loses_the_window_focus_without_a_transition(
        cx: &mut TestAppContext,
    ) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(1);
        cells
            .document
            .with_mut(|document, id| document.request_focus(id, false), ids[0]);
        frame(cx, &cells);
        let held_handle = cells.focus_handle(ids[0]).unwrap();
        let parent = body_of(&cells);
        remove(&cells, parent, ids[0]);

        let transitions = frame(cx, &cells);

        assert!(transitions.is_empty());
        assert!(cells.focus_handle(ids[0]).is_none());
        assert!(!cx.update(|window, _| held_handle.is_focused(window)));
        assert_eq!(held(cx, &cells), None);
    }
}
