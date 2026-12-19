// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Tab move.

use gpui::{App, Window};
use inca_node::NodeId;

use crate::Cells;
use crate::focus::FocusRegistry;

impl Cells {
    /// Moves focus one tab stop forward, or `backward`, from the focus the document last observed,
    /// and applies the move to the window's focus. Returns the node that took focus. The next
    /// frame reports the transition. See [`inca_document::FocusModel::plan_tab`].
    pub fn tab_move(&self, backward: bool, window: &mut Window, cx: &mut App) -> Option<NodeId> {
        let (target, plan) = self
            .document
            .with_mut(inca_document::DocumentState::plan_tab, backward);
        let _ = FocusRegistry::apply(&self.window, plan, window, cx);
        target
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn a_tab_move_focuses_the_stop_in_the_window_and_the_next_frame_reports_it(
        cx: &mut TestAppContext,
    ) {
        let cx = cx.add_empty_window();
        let (cells, ids) = stops(2);
        frame(cx, &cells);

        let target = tab(cx, &cells, false);

        assert_eq!(target, Some(ids[0]));
        assert_eq!(held(cx, &cells), Some(ids[0]));
        assert!(handle_focused(cx, &cells, ids[0]));
        assert_eq!(events(&frame(cx, &cells)), [(None, Some(ids[0]))]);
    }
}
