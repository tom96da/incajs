// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document that move or set the selection of a text control.

use std::ops::Range;

use inca_node::NodeId;

use crate::{DocumentState, Motion, TextControlState};

/// Where a change of a text control comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    /// An edit of the typed text.
    Edit,
    /// A write of the value by a script.
    Write,
    /// A key, a platform select request or the focus of a Tab.
    User,
    /// A press or a move of the mouse that drags a selection.
    Drag,
}

impl DocumentState {
    /// Runs `f` on the text state of the text control `node`, created on first use, for a change
    /// that comes from `source`, and returns what `f` returns. A change that is no edit and
    /// leaves another selection closes the open step of the history.
    pub(super) fn changed<R>(
        &mut self,
        node: NodeId,
        source: Source,
        macos: bool,
        f: impl FnOnce(&mut TextControlState) -> R,
    ) -> R {
        let snapshot = |document: &Self| {
            document
                .text_controls
                .get(&node)
                .map(|state| (state.selection(), state.direction(macos)))
        };
        let before = snapshot(self);
        let result = f(self.text_controls.entry(node).or_default());
        if source != Source::Edit && snapshot(self) != before {
            self.history.close();
        }
        result
    }

    /// Moves the caret of the text control `node` by `motion`, and the selection end with it
    /// while `extend` holds. `macos` makes Shift+Home and Shift+End keep the far end.
    pub fn move_text_control_caret(
        &mut self,
        node: NodeId,
        motion: Motion,
        extend: bool,
        macos: bool,
    ) {
        self.changed(node, Source::User, macos, |state| {
            state.motion(motion, extend, macos);
        });
    }

    /// Selects the bytes from `range.start` to `range.end` of the text control `node`. The caret
    /// sits at the end of the range, so a range that ends before it starts selects backward.
    pub fn select_text_control_bytes(&mut self, node: NodeId, range: Range<usize>, macos: bool) {
        self.changed(node, Source::User, macos, |state| {
            state.select(range.start, range.end);
        });
    }

    /// Selects the whole text of the text control `node`.
    pub fn select_all_text_control(&mut self, node: NodeId, macos: bool) {
        self.changed(node, Source::User, macos, TextControlState::select_all);
    }

    /// Puts the caret of the text control `node` at the byte `offset` for a press or a move of
    /// the mouse, and keeps the anchor while `extend` holds.
    pub fn place_text_control_caret(
        &mut self,
        node: NodeId,
        offset: usize,
        extend: bool,
        macos: bool,
    ) {
        self.changed(node, Source::Drag, macos, |state| {
            state.place(offset, extend);
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::{text_document, type_into, undo};

    const NODE: NodeId = 7;

    #[test]
    fn edits_do_not_close_the_open_step() {
        let mut document = text_document(NODE, "", 0, 0);
        type_into(&mut document, NODE, "a");
        type_into(&mut document, NODE, "b");

        undo(&mut document);

        assert_eq!(document.text_control(NODE).unwrap().value(), "");
    }

    #[test]
    fn a_user_selection_to_the_same_selection_keeps_the_open_step() {
        let mut document = text_document(NODE, "", 0, 0);
        type_into(&mut document, NODE, "a");
        document.select_text_control_bytes(NODE, 1..1, false);
        type_into(&mut document, NODE, "b");

        undo(&mut document);

        assert_eq!(document.text_control(NODE).unwrap().value(), "");
    }

    #[test]
    fn a_user_selection_change_closes_the_open_step() {
        let mut document = text_document(NODE, "", 0, 0);
        type_into(&mut document, NODE, "a");
        document.select_text_control_bytes(NODE, 0..0, false);
        document.select_text_control_bytes(NODE, 1..1, false);
        type_into(&mut document, NODE, "b");

        undo(&mut document);

        assert_eq!(document.text_control(NODE).unwrap().value(), "a");
    }
}
