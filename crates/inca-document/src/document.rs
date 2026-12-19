// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tree a document starts from, and the state that joins it to its style, its listeners and
//! its focus.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use inca_node::{NodeId, VirtualTree};
use inca_style::StyleCache;

use crate::semantics::{Controllers, Labels, Owns};
use crate::text::History;
use crate::text_controls::SelectionEvents;
use crate::warnings::StyleWarnings;
use crate::{
    AccessibilityTree, EventListeners, FocusModel, RevealQueue, Signals, TextControlState,
};

/// The standard empty document: a declared `#document` with one `html` child, which holds `head`
/// and `body` in that order.
///
/// # Panics
///
/// Panics if a new tree has no free node id.
#[must_use]
pub fn new_document_tree() -> VirtualTree {
    let mut tree = VirtualTree::new();
    let [document, html, head, body] = ["#document", "html", "head", "body"]
        .map(|tag| tree.create_node(tag).expect("a new tree has free node ids"));
    tree.append_child(document, html)
        .expect("a new document takes its first element");
    for child in [head, body] {
        tree.append_child(html, child)
            .expect("a new html element takes its children");
    }
    tree.set_document(document);
    tree
}

/// The node that stands in for the focused element of `document`, any document node of `tree`:
/// its body element, else its document element. `None` with neither.
#[must_use]
pub fn focus_fallback(tree: &VirtualTree, document: NodeId) -> Option<NodeId> {
    tree.body_element(document)
        .or_else(|| tree.document_element_of(document))
}

/// The retained tree a document mutates, the cascade over it, the listeners registered on it and
/// the state its focus and text controls keep.
// Caches of plain data, borrowed only inside the document's own reads.
#[allow(clippy::disallowed_types)]
pub struct DocumentState {
    /// Read through [`Self::tree`] and changed only through the operations of the document, each of
    /// which runs the steps that follow its change.
    pub(crate) tree: VirtualTree,
    /// The cascade of the tree, rebuilt when the tree changes. Read through [`Self::style`].
    pub(crate) style: StyleCache,
    /// The sink of the style warnings with the lines each node has printed. Changed only through
    /// the operations of the document.
    pub(crate) warnings: StyleWarnings,
    /// Read through [`Self::listeners`] and changed only through the operations of the document,
    /// which keep the links of the signals in step.
    pub(crate) listeners: EventListeners,
    /// The state of every `AbortSignal`, by id. Read through [`Self::signals`] and changed only
    /// through the operations of the document.
    pub(crate) signals: Signals,
    /// Read through [`Self::focus`] and changed only through the methods of the document. The
    /// tree holds the drawn focus, which [`Self::plan_focus_frame`] and
    /// [`Self::set_window_blurred`] publish. A script query reads [`Self::query_focus`].
    pub(crate) focus: FocusModel,
    /// The reveals that wait for a box: from a focus and from `scrollIntoView`.
    pub(crate) reveals: RevealQueue,
    /// The last number handed out as an `eventId`. Changed only through [`Self::next_event_id`].
    pub(crate) last_event_id: u64,
    /// The node a script asked to capture the mouse pointer. Its `gotpointercapture` fires before
    /// the next pointer event. Changed only through the capture requests of the document.
    pub(crate) capture_request: Option<NodeId>,
    /// The text states of the text controls, created on first use. Read through
    /// [`Self::text_control`] and changed only through the operations of the document.
    pub(crate) text_controls: HashMap<NodeId, TextControlState>,
    /// The undo and redo steps of all the text controls. Changed only through the operations of
    /// the document.
    pub(crate) history: History,
    /// The `select` and `selectionchange` events that wait to be fired. Changed only through the
    /// operations of the document.
    pub(crate) selection_events: SelectionEvents,
    /// Whether the platform keeps a selection with no direction. The steps that no caller drives
    /// (a type change, a change of the children of a `textarea`) read it.
    pub(crate) macos: bool,
    /// The number of changes that a frame reads and the tree does not count: a write of a text
    /// state, a queued focus request or reveal, a new or removed listener and the end of a hold.
    pub(crate) changes: u64,
    /// The accessibility tree last built, with the revision and the interaction generation it was
    /// built at.
    pub(crate) accessibility: std::cell::RefCell<Option<(u64, u64, Rc<AccessibilityTree>)>>,
    /// The tree of the last frame, kept by the same key, on a platform that announces the value of
    /// the node that changed.
    pub(crate) frame_accessibility: std::cell::RefCell<Option<(u64, u64, Rc<AccessibilityTree>)>>,
    /// The ownership of `aria-owns` last resolved, kept by the same key.
    pub(crate) owns: std::cell::RefCell<Option<(u64, u64, Rc<Owns>)>>,
    /// The controllers of an active descendant last looked up, kept by the same key.
    pub(crate) controllers: std::cell::RefCell<Option<(u64, u64, Rc<Controllers>)>>,
    /// The `label` elements of the tree last asked about, with the revision they were read at and
    /// the root of that tree.
    pub(crate) labels: std::cell::RefCell<Option<(u64, NodeId, Rc<Labels>)>>,
}

impl Default for DocumentState {
    fn default() -> Self {
        Self::from_tree(new_document_tree())
    }
}

impl DocumentState {
    /// A document over `tree`, with no listener, signal, focus or reveal yet, and the text state of
    /// each `textarea` that `tree` holds. A `textarea` with text queues a `selectionchange` event,
    /// in tree order for the attached ones and then in creation order for the detached ones. `tree`
    /// declares its document, as [`new_document_tree`] builds it. The hover path, the pressed path
    /// and the drawn focus that `tree` holds are taken as they are.
    // Caches of plain data, borrowed only inside the document's own reads.
    #[allow(clippy::disallowed_types)]
    #[must_use]
    pub fn from_tree(tree: VirtualTree) -> Self {
        let mut ids = tree
            .document()
            .map_or_default(|document| tree.subtree_with_content(document));
        let attached: HashSet<NodeId> = ids.iter().copied().collect();
        let mut detached: Vec<NodeId> = tree
            .node_ids()
            .filter(|id| !attached.contains(id))
            .collect();
        detached.sort_unstable();
        ids.extend(detached);
        let mut state = Self {
            tree,
            style: StyleCache::new(),
            warnings: StyleWarnings::default(),
            listeners: EventListeners::default(),
            signals: Signals::default(),
            focus: FocusModel::default(),
            reveals: RevealQueue::default(),
            last_event_id: 0,
            capture_request: None,
            text_controls: HashMap::new(),
            history: History::default(),
            selection_events: SelectionEvents::default(),
            macos: cfg!(target_os = "macos"),
            changes: 0,
            accessibility: std::cell::RefCell::default(),
            frame_accessibility: std::cell::RefCell::default(),
            owns: std::cell::RefCell::default(),
            controllers: std::cell::RefCell::default(),
            labels: std::cell::RefCell::default(),
        };
        state.sync_text_areas(&ids);
        state
    }

    /// Sets the platform rule that the steps no caller drives read, so a test runs either one.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_macos(&mut self, macos: bool) {
        self.macos = macos;
    }

    /// The tree, for reads.
    #[must_use]
    pub fn tree(&self) -> &VirtualTree {
        &self.tree
    }

    /// The cascade of the tree, for reads.
    #[must_use]
    pub fn style(&self) -> &StyleCache {
        &self.style
    }

    /// A number that grows with every change a frame reads: a change of the tree, a write of a
    /// text state, a queued focus request or reveal, a new or removed listener and the end of a
    /// hold.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.tree.generation() + self.changes
    }
}

impl std::fmt::Debug for DocumentState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DocumentState")
            .field("tree", &self.tree)
            .field("listeners", &self.listeners)
            .field("focus", &self.focus)
            .finish_non_exhaustive()
    }
}

impl DocumentState {
    /// The document node of the tree.
    ///
    /// # Panics
    ///
    /// Panics if the tree has no document. [`DocumentState::default`] always declares one.
    #[must_use]
    pub fn document(&self) -> NodeId {
        self.tree
            .document()
            .expect("the document declares a document node")
    }

    /// The node events fall back to: the document element, else the document.
    #[must_use]
    pub fn top(&self) -> NodeId {
        self.tree
            .document_element()
            .unwrap_or_else(|| self.document())
    }

    /// The target of a key event while no node holds focus: the body element, else the document
    /// element (UI Events). `None` dispatches no key event.
    #[must_use]
    pub fn key_target_fallback(&self) -> Option<NodeId> {
        focus_fallback(&self.tree, self.document())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::EventTargetId;
    use crate::geometry::Align;
    use crate::tests::{RecordingView, html_document};

    /// The local names of the children of `id`.
    fn child_tags(tree: &VirtualTree, id: NodeId) -> Vec<String> {
        tree.get(id)
            .unwrap()
            .children()
            .iter()
            .map(|&child| tree.get(child).unwrap().local_name().to_owned())
            .collect()
    }

    #[test]
    fn from_tree_gives_each_textarea_of_the_tree_the_text_of_its_children() {
        let mut tree = new_document_tree();
        let area = tree.create_node("textarea").unwrap();
        let text = tree.create_node(inca_node::tree::TEXT_TAG).unwrap();
        tree.set_data(text, "5\r\n6").unwrap();
        tree.append_child(area, text).unwrap();

        let document = DocumentState::from_tree(tree);

        assert_eq!(document.text_control_value(area), "5\n6");
    }

    #[test]
    fn from_tree_queues_the_selectionchange_events_in_tree_order_then_creation_order() {
        let mut tree = new_document_tree();
        let text_area = |tree: &mut VirtualTree| {
            let area = tree.create_node("textarea").unwrap();
            let text = tree.create_node(inca_node::tree::TEXT_TAG).unwrap();
            tree.set_data(text, "x").unwrap();
            tree.append_child(area, text).unwrap();
            area
        };
        let detached = text_area(&mut tree);
        let first_created = text_area(&mut tree);
        let second_created = text_area(&mut tree);
        let body = tree
            .get(tree.document_element().unwrap())
            .unwrap()
            .children()[1];
        tree.append_child(body, second_created).unwrap();
        tree.append_child(body, first_created).unwrap();

        let mut document = DocumentState::from_tree(tree);

        assert_eq!(
            document.take_selection_events(),
            [second_created, first_created, detached].map(|id| (id, "selectionchange"))
        );
    }

    #[test]
    fn a_new_document_tree_is_the_standard_empty_document() {
        let tree = new_document_tree();
        let document = tree.document().unwrap();
        let html = tree.html_element(document).unwrap();
        let [head, body] = [0, 1].map(|at| tree.get(html).unwrap().children()[at]);

        assert_eq!(child_tags(&tree, document), ["html"]);
        assert_eq!(child_tags(&tree, html), ["head", "body"]);
        for id in [html, head, body] {
            assert!(tree.get(id).unwrap().attributes().is_empty());
        }
        assert_eq!(child_tags(&tree, head), Vec::<String>::new());
        assert_eq!(child_tags(&tree, body), Vec::<String>::new());
    }

    /// How the document of a [`focus_fallback`] case looks.
    #[derive(Clone, Copy)]
    enum Shape {
        Body,
        Frameset,
        NoBody,
        DivElement,
        Empty,
    }

    /// A declared document of `shape`, and the node [`focus_fallback`] gives for it.
    fn shaped(shape: Shape) -> (VirtualTree, NodeId, Option<NodeId>) {
        let mut tree = VirtualTree::new();
        let document = tree.create_node("#document").unwrap();
        tree.set_document(document);
        let top = match shape {
            Shape::Empty => return (tree, document, None),
            Shape::DivElement => "div",
            _ => "html",
        };
        let top = tree.create_node(top).unwrap();
        tree.append_child(document, top).unwrap();
        let head = tree.create_node("head").unwrap();
        tree.append_child(top, head).unwrap();
        let expected = match shape {
            Shape::Body | Shape::Frameset => {
                let tag = if matches!(shape, Shape::Body) {
                    "body"
                } else {
                    "frameset"
                };
                let body = tree.create_node(tag).unwrap();
                tree.append_child(top, body).unwrap();
                body
            }
            _ => top,
        };
        (tree, document, Some(expected))
    }

    #[rstest]
    #[case::body(Shape::Body)]
    #[case::frameset(Shape::Frameset)]
    #[case::html_without_body(Shape::NoBody)]
    #[case::a_div_document_element(Shape::DivElement)]
    #[case::no_document_element(Shape::Empty)]
    fn focus_fallback_gives_the_body_else_the_document_element(#[case] shape: Shape) {
        let (tree, document, expected) = shaped(shape);

        assert_eq!(focus_fallback(&tree, document), expected);
    }

    #[test]
    fn focus_fallback_reads_the_body_of_a_copied_document() {
        let (mut tree, document, _) = shaped(Shape::Body);
        let made = tree.clone_subtree(document, true).unwrap();
        let (copy, copied_body) = (made[0].1, made[3].1);

        assert_eq!(focus_fallback(&tree, copy), Some(copied_body));
    }

    #[test]
    fn the_key_target_fallback_is_the_body_then_html_then_none() {
        let view = RecordingView::default();
        let (mut state, nodes) = html_document();
        let body = state.key_target_fallback();
        state.remove_child(&view, nodes.html, nodes.body).unwrap();
        let html = state.key_target_fallback();
        state
            .remove_child(&view, nodes.document, nodes.html)
            .unwrap();

        assert_eq!((body, html), (Some(nodes.body), Some(nodes.html)));
        assert_eq!(state.key_target_fallback(), None);
    }

    #[rstest]
    #[case::a_tree_change(|d: &mut DocumentState, node| d.set_data(node, "x").unwrap())]
    #[case::a_text_state_write(
        |d: &mut DocumentState, node| d.select_all_text_control(node, false)
    )]
    #[case::a_focus_request(|d: &mut DocumentState, node| d.request_focus(node, false))]
    #[case::a_focus_request_with_the_visible_option(
        |d: &mut DocumentState, node| d.request_focus_visible(node, false, true)
    )]
    #[case::a_blur_request(|d: &mut DocumentState, node| d.request_blur(node))]
    #[case::a_queued_reveal(
        |d: &mut DocumentState, node| d.queue_reveal(node, Align::Nearest, Align::Nearest)
    )]
    #[case::a_new_listener(|d: &mut DocumentState, node| {
        d.add_plain_listener(EventTargetId::Node(node), "click", 1);
    })]
    #[case::the_end_of_a_hold(|d: &mut DocumentState, node| d.release(node))]
    fn the_revision_grows_with_a_change_that_a_frame_reads(
        #[case] change: fn(&mut DocumentState, NodeId),
    ) {
        let mut document = DocumentState::default();
        let node = document.create_node("#text").unwrap();
        let before = document.revision();

        change(&mut document, node);

        assert!(document.revision() > before);
    }

    #[rstest]
    #[case::remove_listener(|d: &mut DocumentState, node, _| {
        d.remove_listener(EventTargetId::Node(node), "click", 1);
    })]
    #[case::remove_abort_registrations(|d: &mut DocumentState, _, signal| {
        let _ = d.remove_abort_registrations(signal);
    })]
    #[case::release_signal(|d: &mut DocumentState, _, signal| {
        let _ = d.release_signal(signal);
    })]
    fn the_revision_grows_when_a_listener_goes(
        #[case] remove: fn(&mut DocumentState, NodeId, u32),
    ) {
        let mut document = DocumentState::default();
        let node = document.create_node("#text").unwrap();
        let signal = document.create_signal().unwrap();
        let listened = EventTargetId::Node(node);
        document.add_listener(listened, "click".to_owned(), false, None, Some(signal), 1);
        document.add_plain_listener(EventTargetId::Signal(signal), "abort", 2);
        let before = document.revision();

        remove(&mut document, node, signal);

        assert!(document.revision() > before);
    }

    #[test]
    fn the_revision_stays_when_a_signal_without_listeners_goes() {
        let mut document = DocumentState::default();
        let signal = document.create_signal().unwrap();
        let before = document.revision();

        let _ = document.release_signal(signal);

        assert_eq!(document.revision(), before);
    }
}
