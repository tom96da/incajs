// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document on the text states of its text controls.

use inca_node::NodeId;

use crate::{DocumentState, TextControlState};

impl DocumentState {
    /// The text state of the text control `node`, `None` before its first use.
    #[must_use]
    pub fn text_control(&self, node: NodeId) -> Option<&TextControlState> {
        self.text_controls.get(&node)
    }

    /// Sets the typed text of the text control `node` to `value`, creating its text state on first
    /// use.
    pub fn set_text_control_value(&mut self, node: NodeId, value: &str) {
        self.edit_text_control(node, |state| state.set_value(value));
    }

    /// Runs `edit` on the text state of the text control `node`, created on first use, and returns
    /// what `edit` returns.
    pub fn edit_text_control<R>(
        &mut self,
        node: NodeId,
        edit: impl FnOnce(&mut TextControlState) -> R,
    ) -> R {
        edit(self.text_controls.entry(node).or_default())
    }
}
