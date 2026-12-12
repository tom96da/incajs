// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Cells with focusable nodes and the frame and Tab functions of a window, for the tests of the
//! focus the window applies.

#![allow(clippy::unwrap_used)]

use std::rc::Rc;

use gpui::VisualTestContext;
use inca_document::FocusTransition;
use inca_node::NodeId;

use crate::Cells;
use crate::test_support::{body, cells};

/// Cells over a default document with `count` nodes under `body`, each `tabindex="0"`.
pub(crate) fn stops(count: usize) -> (Rc<Cells>, Vec<NodeId>) {
    let (cells, _) = cells();
    let ids = (0..count)
        .map(|_| {
            let mut document = cells.document.borrow_mut();
            let id = document.create_node("div").unwrap();
            document.set_attribute(id, "tabindex", "0").unwrap();
            let parent = body(&document);
            document
                .append_child(&*cells.window.borrow(), parent, id)
                .unwrap();
            id
        })
        .collect();
    (cells, ids)
}

/// Runs a frame of `cells` in the window and returns its transitions.
pub(crate) fn frame(cx: &mut VisualTestContext, cells: &Cells) -> Vec<FocusTransition> {
    cx.update(|window, cx| cells.apply_focus(window, cx))
}

/// Runs a Tab press of `cells` in the window and returns the node that took focus.
pub(crate) fn tab(cx: &mut VisualTestContext, cells: &Cells, backward: bool) -> Option<NodeId> {
    cx.update(|window, cx| cells.tab_move(backward, window, cx))
}

/// The node the window holds focus on.
pub(crate) fn held(cx: &mut VisualTestContext, cells: &Cells) -> Option<NodeId> {
    cx.update(|window, cx| cells.focused_node(window, cx))
}

/// Records the node the window focuses before the input event reaches the document.
pub(crate) fn observe(cx: &mut VisualTestContext, cells: &Cells) {
    cx.update(|window, cx| cells.observe_focus(window, cx));
}

/// Whether the window focuses the handle of `node`.
pub(crate) fn handle_focused(cx: &mut VisualTestContext, cells: &Cells, node: NodeId) -> bool {
    let handle = cells.focus_handle(node).unwrap();
    cx.update(|window, _| handle.is_focused(window))
}

/// The `(blurred, focused)` pair of each transition.
pub(crate) fn events(transitions: &[FocusTransition]) -> Vec<(Option<NodeId>, Option<NodeId>)> {
    transitions
        .iter()
        .map(|t| (t.blurred(), t.focused()))
        .collect()
}
