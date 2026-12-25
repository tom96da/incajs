// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::HashSet;
use std::rc::Rc;

use inca_document::geometry::Align;
use inca_document::{DocumentState, View};
use inca_jsenv::{EngineError, Frames, Timers};
use inca_jsfence::ScopedCell;
use inca_node::{NodeId, TreeError};
use rquickjs::{Ctx, Result as JsResult, Value};

use super::convert::throw_tree_error;

/// A JS value that a native object holds and the collector of the engine traces.
// A `ScopedCell` scope takes no value with a JS lifetime.
#[allow(clippy::disallowed_types)]
pub(crate) type JsSlot<'js> = std::cell::RefCell<Option<Value<'js>>>;

/// The JS values that a native object holds and the collector of the engine traces.
// A `ScopedCell` scope takes no value with a JS lifetime.
#[allow(clippy::disallowed_types)]
pub(crate) type JsList<'js> = std::cell::RefCell<Vec<Value<'js>>>;

/// The document and window cells the bindings share with the dispatch of a window, and the JS cell
/// of the bindings. A cell is borrowed only inside a scope, which no JS handle can enter.
pub struct Host {
    /// The tree, its cascade, the listeners, the signals and the focus.
    pub document: Rc<ScopedCell<DocumentState>>,
    /// What the window drew and holds, as the document reads it: boxes, scroll offsets and held
    /// buttons.
    pub window: Rc<ScopedCell<dyn View>>,
    /// What belongs to the JS side: failures, timers, frame callbacks and running clicks.
    pub js: ScopedCell<JsState>,
}

/// The JS cell of a [`Host`].
pub struct JsState {
    /// Errors listeners threw, in order; the dispatcher reports them once the engine is idle.
    pub(crate) failures: Vec<EngineError>,
    /// The nodes whose `click()` is running.
    pub(crate) clicking: HashSet<NodeId>,
    /// The `label` elements whose click is being forwarded to their control.
    pub(crate) activating_labels: HashSet<NodeId>,
    /// How many `invalid` events are firing inside one another.
    pub(crate) invalid_depth: u32,
    /// The timers the script started. Plain data: ids, due times and periods.
    pub timers: Rc<Timers>,
    /// The callbacks of `requestAnimationFrame` that wait for a frame.
    pub frames: Rc<Frames>,
}

impl JsState {
    /// The JS cell over `timers` and `frames`, with no failure and no running click.
    #[must_use]
    pub fn new(timers: Rc<Timers>, frames: Rc<Frames>) -> Self {
        Self {
            failures: Vec::new(),
            clicking: HashSet::new(),
            activating_labels: HashSet::new(),
            invalid_depth: 0,
            timers,
            frames,
        }
    }
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host")
            .field("document", &self.document)
            .finish_non_exhaustive()
    }
}

impl Host {
    /// A host over the `document` and `window` cells, with the JS cell `js`.
    #[must_use]
    pub fn new(
        document: Rc<ScopedCell<DocumentState>>,
        window: Rc<ScopedCell<dyn View>>,
        js: JsState,
    ) -> Self {
        Self {
            document,
            window,
            js: ScopedCell::new(js),
        }
    }

    /// A host over a new document, a window that draws nothing and timers that read `clock`.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn with_clock(clock: inca_jsenv::Clock) -> Self {
        let view = Rc::new(ScopedCell::new(crate::test_support::TestView::default()));
        Self::over_window(clock, view)
    }

    /// [`Host::with_clock`] with the [`TestView`](crate::test_support::TestView) that stands in
    /// for its window.
    #[cfg(test)]
    pub(crate) fn with_test_view(
        clock: inca_jsenv::Clock,
    ) -> (Self, Rc<ScopedCell<crate::test_support::TestView>>) {
        let view = Rc::new(ScopedCell::new(crate::test_support::TestView::default()));
        (
            Self::over_window(clock, Rc::clone(&view) as Rc<ScopedCell<dyn View>>),
            view,
        )
    }

    #[cfg(any(test, feature = "test-support"))]
    fn over_window(clock: inca_jsenv::Clock, window: Rc<ScopedCell<dyn View>>) -> Self {
        let send: Rc<dyn Fn()> = Rc::new(|| {});
        let timers = Timers::new(clock, Rc::clone(&send));
        let frames = Frames::new(send);
        Self::new(
            Rc::new(ScopedCell::default()),
            window,
            JsState::new(timers, frames),
        )
    }

    /// The timers the script started.
    pub(crate) fn timers(&self) -> Rc<Timers> {
        self.js.with(|js, ()| Rc::clone(&js.timers), ())
    }

    /// The frame callbacks that wait for a frame.
    pub(crate) fn frames(&self) -> Rc<Frames> {
        self.js.with(|js, ()| Rc::clone(&js.frames), ())
    }

    /// Files an error for the dispatcher to report.
    pub(crate) fn file_failure(&self, failure: EngineError) {
        self.js
            .with_mut(|js, failure| js.failures.push(failure), failure);
    }

    /// Frees every orphan of the tree with its subtree and drops their
    /// per-node state. Returns the freed nodes with what their listeners
    /// leave to the JS side, or `None` when nothing was freed.
    #[cfg(test)]
    pub(crate) fn sweep_orphans(&self) -> Option<inca_document::Released> {
        self.document
            .with_mut_both(&self.window, |document, view, ()| document.sweep(view), ())
    }

    /// Whether the node `id` exists.
    pub(crate) fn exists(&self, id: NodeId) -> bool {
        self.document
            .with(|document, id| document.tree().get(id).is_some(), id)
    }

    /// Throws a `TypeError` when the node `id` does not exist.
    pub(crate) fn require_node(&self, ctx: &Ctx<'_>, id: NodeId) -> JsResult<()> {
        if self.exists(id) {
            Ok(())
        } else {
            Err(throw_tree_error(ctx, TreeError::NodeNotFound(id)))
        }
    }

    /// Whether the node `id` is in the document.
    pub(crate) fn is_connected(&self, id: NodeId) -> bool {
        self.document
            .with(|document, id| document.tree().is_connected(id), id)
    }

    /// Scrolls every scroll container above `node` so the node shows. Returns
    /// false when the last frame recorded no box for the node.
    pub(crate) fn reveal(&self, node: NodeId, block: Align, inline: Align) -> bool {
        self.window.with_viewing(
            &self.document,
            |view, document, (node, block, inline)| {
                view.reveal(document.tree(), document.style(), node, block, inline)
            },
            (node, block, inline),
        )
    }
}

#[cfg(test)]
impl Host {
    /// A new element `tag` with no parent.
    pub(crate) fn create(&self, tag: &'static str) -> NodeId {
        #[allow(clippy::unwrap_used)]
        self.document
            .with_mut(|document, tag| document.create_node(tag).unwrap(), tag)
    }

    /// The id of the document node.
    pub(crate) fn document_node(&self) -> NodeId {
        self.document.with(|document, ()| document.document(), ())
    }

    /// The callback ids of `(target, event)` in registration order.
    pub(crate) fn callback_ids(
        &self,
        target: inca_document::EventTargetId,
        event: &'static str,
    ) -> Vec<u32> {
        self.document.with(
            |document, (target, event)| {
                crate::test_support::callback_ids(document.listeners(), target, event)
            },
            (target, event),
        )
    }

    /// Whether no listener is registered.
    pub(crate) fn has_no_listeners(&self) -> bool {
        self.document
            .with(|document, ()| document.listeners().is_empty(), ())
    }

    /// The number of links between listeners and signals.
    pub(crate) fn link_count(&self) -> usize {
        self.document
            .with(|document, ()| document.listeners().links().len(), ())
    }

    /// Takes the nodes that wait for a focus re-check.
    pub(crate) fn take_tab_dirty(&self) -> HashSet<NodeId> {
        self.document
            .with_mut(|document, ()| document.take_tab_dirty(), ())
    }

    /// Whether a focus or blur request waits.
    pub(crate) fn has_queued_focus_work(&self) -> bool {
        self.document
            .with(|document, ()| document.focus().has_queued_work(), ())
    }

    /// Appends `child` to `parent`.
    pub(crate) fn append(&self, parent: NodeId, child: NodeId) {
        #[allow(clippy::unwrap_used)]
        self.document.with_mut_viewing(
            &self.window,
            |document, view, (parent, child)| {
                document.append_child(view, parent, child).unwrap();
            },
            (parent, child),
        );
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Default for Host {
    fn default() -> Self {
        Self::with_clock(inca_jsenv::system_clock())
    }
}
