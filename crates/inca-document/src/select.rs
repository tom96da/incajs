// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document on its `select`s and their `option`s. None of them fires or
//! queues an event.

use inca_node::NodeId;

use crate::DocumentState;

impl DocumentState {
    /// Sets the selectedness of the `option` `node` for a script write, and its dirtiness. A
    /// `select` without `multiple` keeps one option selected.
    pub fn set_option_selected(&mut self, node: NodeId, selected: bool) {
        self.tree.set_selectedness(node, selected, true);
    }

    /// Selects the option of `select` at `index` alone, or none without one.
    pub fn set_selected_index(&mut self, select: NodeId, index: Option<usize>) {
        self.tree.set_selected_index(select, index);
    }

    /// Selects the first option of `select` whose value is `value` alone, or none without one.
    pub fn set_select_value(&mut self, select: NodeId, value: &str) {
        self.tree.set_select_value(select, value);
    }
}
