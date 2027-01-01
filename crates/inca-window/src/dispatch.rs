// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Turns the native input of a window into events and runs the listeners registered for them
//! through a [`Script`].
//!
//! An event only enters the script when it reaches a listener: a capture listener on its path, or
//! a bubble listener on the nodes the event bubbles to.
//! An event that entered the script, a turn that ran a due timer and a frame that ran a frame
//! callback each drain the job queue. A turn that changed what a frame reads requests a redraw.
//! Rendering runs no script of its own.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Instant;

use gpui::{App, Window};
use inca_gpui::Reveal;
use inca_jsfence::ScopedCell;
use inca_node::NodeId;

use crate::script::Script;
use crate::view::Cells;

/// Everything needed to dispatch a native event to a script: the script to call, and the cells
/// of the document and the window the dispatch reads and writes.
#[derive(Clone)]
pub struct EventDispatcher {
    pub(crate) script: Rc<dyn Script>,
    pub cells: Rc<Cells>,
    pub(crate) state: Rc<State>,
}

/// The mutable state every clone of an [`EventDispatcher`] shares.
#[derive(Default)]
pub(crate) struct State {
    /// Whether the `pointerdown` of the press now held was canceled. It suppresses `mousedown`,
    /// `mousemove` and `mouseup` until the `pointerup`.
    pub(crate) pointerdown_canceled: Cell<bool>,
    /// The container whose scrollbar thumb is being dragged. While it is set, the pointer moves
    /// and the hover state stay where they were.
    pub(crate) bar_drag: Cell<Option<NodeId>>,
    /// The target of the last `pointerdown`, which the `contextmenu` of that press goes to.
    pub(crate) press_target: Cell<Option<NodeId>>,
    /// The target and button of the release that ended a capture, until its clicks and boundary
    /// events fire.
    pub(crate) captured_release: Cell<Option<(NodeId, u8)>>,
    // Position of the previous raw pointer move, shared by every window using
    // this dispatcher. `None` before the first move and after a window exit.
    pub(crate) last_position: Cell<Option<(f32, f32)>>,
    // Delta of the raw pointer move being dispatched now, shared by every
    // node and event name that move produces.
    pub(crate) current_movement: Cell<Option<(f32, f32)>>,
    /// The window's modifier keys as of the last change. `None` until
    /// [`EventDispatcher::sync_modifiers`] first reads them.
    pub(crate) held_modifiers: Cell<Option<gpui::Modifiers>>,
    /// The containers `gpui` reports as hovered.
    pub(crate) hovered: ScopedCell<BTreeSet<NodeId>>,
    /// The deepest hovered container the hover events last reported and its
    /// ancestors, nearest first.
    pub(crate) hover_prev: ScopedCell<Vec<NodeId>>,
    /// Whether a hover report is waiting for the end of the update.
    pub(crate) hover_scheduled: Cell<bool>,
    /// Whether the update being handled already reported its deepest
    /// container.
    pub(crate) hover_settled: Cell<bool>,
    /// The deepest node of the hover path, which may be a range `input`.
    pub(crate) hovered_deepest: Cell<Option<NodeId>>,
    /// The deepest node of the pressed path, which may be a range `input`.
    pub(crate) pressed_deepest: Cell<Option<NodeId>>,
    /// The Space press waiting for its release: the window and the focused
    /// node that Space clicks. An Enter click, a Space key down, a Space key up
    /// or the node losing focus ends it.
    pub(crate) space_down: Cell<Option<(gpui::WindowId, NodeId)>>,
    /// The node that Space clicks under a held mouse press: the window and the
    /// node. A Space key up clicks it. A click, the mouse release or the node
    /// losing focus ends it, and the next mouse press replaces it.
    pub(crate) mouse_held: Cell<Option<(gpui::WindowId, NodeId)>>,
    /// The text control a held left press selects in, until its release.
    pub(crate) input_drag: Cell<Option<NodeId>>,
    /// The range `input` a held left press drags, until its release.
    pub(crate) range_drag: Cell<Option<NodeId>>,
    /// The value the dragged range held before the press, or at the last `change` of a blur during
    /// the drag. The release fires `change` for a value that differs from it.
    pub(crate) range_pressed: ScopedCell<Option<String>>,
    /// The text control the next frame scrolls to its caret, and how.
    pub(crate) caret_reveal: Cell<Option<(NodeId, Reveal)>>,
    /// The text control, the caret its last vertical move left and the x that move aimed for.
    pub(crate) vertical_goal: Cell<Option<(NodeId, usize, f32)>>,
    /// The task that sleeps until the next timer is due, or `None` before
    /// [`EventDispatcher::start_timers`] and after [`EventDispatcher::stop_timers`].
    pub(crate) timer_pump: ScopedCell<Option<gpui::Task<()>>>,
    /// Whether the window holds a next-frame callback that runs the frame callbacks.
    pub(crate) frame_requested: Cell<bool>,
    /// Whether a task that fires the selection events is waiting to run.
    pub(crate) selection_scheduled: Cell<bool>,
    /// Whether the hover of the page is still held after a popup, until the next frames report it.
    pub(crate) hover_held: Cell<bool>,
    /// The buttons whose release completes no click, as a `buttons` bitmask: those whose press
    /// closed a popup and reached no node, and those held when another button chose an option.
    pub(crate) swallowed_buttons: Cell<u8>,
    /// The buttons pressed over a popup and not yet released, as a `buttons` bitmask.
    pub(crate) popup_buttons: Cell<u8>,
    /// Whether the release being handled ends such a press, so it completes no click.
    pub(crate) release_swallowed: Cell<bool>,
    /// The rows the popup of a `select` shows, which `PageUp` and `PageDown` step by.
    pub(crate) popup_rows: Cell<usize>,
    /// The key that closed a popup, until its `keyup`, and whether a repeat of it reached a node.
    pub(crate) popup_closing_key: ScopedCell<Option<(String, bool)>>,
    /// The `select` that the search text of type-ahead was typed at, the text, and when its last
    /// character was typed.
    pub(crate) type_ahead: ScopedCell<Option<(NodeId, String, Instant)>>,
}

impl EventDispatcher {
    /// A dispatcher that runs listeners through `script` and works on `cells`.
    #[must_use]
    pub fn new(script: Rc<dyn Script>, cells: Rc<Cells>) -> Self {
        Self {
            script,
            cells,
            state: Rc::default(),
        }
    }

    /// Whether the containers report the pointer: a listener is registered, a node can take
    /// focus or a style rule names `:hover` or `:active`. The render path asks once per frame.
    #[must_use]
    pub fn tracks_pointer(&self) -> bool {
        let cells = &self.cells;
        cells
            .document
            .with(|document, ()| !document.listeners().is_empty(), ())
            || cells
                .window
                .with(|window, ()| window.focus.has_handles(), ())
            || cells.document.with(
                |document, ()| document.style().uses_pointer_state(document.tree()),
                (),
            )
    }

    /// Takes the window's current modifier keys as the baseline for the next
    /// change. With `force` unset, an existing baseline stays.
    pub fn sync_modifiers(&self, window: &Window, force: bool) {
        if force || self.state.held_modifiers.get().is_none() {
            self.state.held_modifiers.set(Some(window.modifiers()));
        }
    }

    /// Reports script errors, in the order they happened.
    pub fn report_pending(&self) {
        self.script.report_pending();
    }

    /// Runs `turn`, a turn of the JS side, after recording the node the window focuses, so the
    /// turn starts from the focus the window applied itself. Every turn the window starts runs
    /// through it: an event, the due timers, the frame callbacks, the released-node hook and the
    /// job queue. It ends by requesting a redraw when the turn changed what a frame reads (the
    /// document or a scroll offset), and by scheduling the selection events the turn queued.
    pub fn turn<R>(
        &self,
        window: &mut Window,
        cx: &mut App,
        turn: impl FnOnce(&mut Window, &mut App) -> R,
    ) -> R {
        self.cells.observe_focus(window, cx);
        let drawn = self.cells.revision();
        let result = turn(window, cx);
        if self.cells.revision() != drawn {
            window.refresh();
        }
        self.schedule_selection_events(window, cx);
        result
    }

    /// Runs the queued jobs and [`Self::report_pending`] in a [`Self::turn`], then requests a
    /// redraw.
    pub fn drain_jobs_and_refresh(&self, window: &mut Window, cx: &mut App) {
        self.turn(window, cx, |_, _| self.drain_observed());
        window.refresh();
    }

    /// Runs the queued jobs, then [`Self::report_pending`]. Code that only schedules work hasn't
    /// mutated the tree once the scheduling call returns, so the queue runs before the turn ends.
    pub(crate) fn drain_observed(&self) {
        self.script.drain_jobs();
        self.report_pending();
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::tests::fake_focus_scene;
    use gpui::{AppContext as _, TestAppContext};
    use inca_document::View as _;
    use inca_document::geometry::Align;

    /// Whether a frame was drawn after `run`, which gets the dispatcher, the cells and a node. A
    /// frame is seen by the `focus` event it fires for a request that was queued before `run`.
    fn frame_after(
        cx: &mut TestAppContext,
        run: impl FnOnce(&EventDispatcher, &Cells, NodeId, &mut Window, &mut App),
    ) -> bool {
        let (dispatcher, cells, fake, window, node) = fake_focus_scene(cx);
        cells
            .document
            .with_mut(|document, node| document.request_focus(node, false), node);
        cx.update_window(window.into(), |_, window, cx| {
            run(&dispatcher, &cells, node, window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        fake.take().iter().any(|walked| walked.name == "focus")
    }

    /// Whether a frame was drawn after a turn that ran `change`.
    fn frame_after_a_turn(cx: &mut TestAppContext, change: fn(&Cells, NodeId)) -> bool {
        frame_after(cx, |dispatcher, cells, node, window, cx| {
            dispatcher.turn(window, cx, |_, _| change(cells, node));
        })
    }

    #[gpui::test]
    fn a_turn_that_changed_the_tree_requests_a_redraw(cx: &mut TestAppContext) {
        assert!(frame_after_a_turn(cx, |cells, node| {
            cells.document.with_mut(
                |document, node| document.set_attribute(node, "class", "c").unwrap(),
                node,
            );
        }));
    }

    #[gpui::test]
    fn a_turn_that_changed_the_document_outside_the_tree_requests_a_redraw(
        cx: &mut TestAppContext,
    ) {
        assert!(frame_after_a_turn(cx, |cells, node| {
            cells.document.with_mut(
                |document, node| document.queue_reveal(node, Align::Nearest, Align::Nearest),
                node,
            );
        }));
    }

    #[gpui::test]
    fn a_turn_that_wrote_a_scroll_offset_requests_a_redraw(cx: &mut TestAppContext) {
        assert!(frame_after_a_turn(cx, |cells, node| {
            cells.window.with_mut_viewing(
                &cells.document,
                |window, document, node| window.scroll_to(document.tree(), node, Some(1.0), None),
                node,
            );
        }));
    }

    #[gpui::test]
    fn a_turn_that_changed_nothing_requests_no_redraw(cx: &mut TestAppContext) {
        assert!(!frame_after_a_turn(cx, |_, _| {}));
    }

    #[gpui::test]
    fn drain_jobs_and_refresh_requests_a_redraw_without_a_change(cx: &mut TestAppContext) {
        assert!(frame_after(cx, |dispatcher, _, _, window, cx| {
            dispatcher.drain_jobs_and_refresh(window, cx);
        }));
    }
}
