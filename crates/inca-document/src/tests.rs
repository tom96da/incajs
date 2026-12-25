// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Test helpers that the tests of several modules share.

#![allow(clippy::unwrap_used)]

use crate::geometry::Align;
use crate::{
    DocumentState, FocusModel, FocusPlan, FocusStep, FocusTransition, InputType, Motion, NodeBox,
    Reveal, RevealQueue, ScrollRange, TextControlState, View, new_document_tree,
};
use inca_node::input_text::LineBreaks;
use inca_node::tree::{AttributeValue, NodeId, VirtualTree};
use inca_style::StyleCache;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// The `html` of a tree `rooted_tree` builds. The document is node 0 and `head` node 2.
pub(crate) const DOCUMENT_ELEMENT: NodeId = 1;

/// The `body` of a tree `rooted_tree` builds, where its nodes go.
pub(crate) const BODY: NodeId = 3;

/// The standard empty document with `count` nodes attached under `body`, each `tabindex="0"`.
pub(crate) fn rooted_tree(count: usize) -> (VirtualTree, Vec<NodeId>) {
    let mut tree = new_document_tree();
    let root = tree.body_element(tree.document().unwrap()).unwrap();
    let ids = (0..count)
        .map(|_| {
            let id = tree.create_node("div").unwrap();
            tree.set_attribute(id, "tabindex", "0").unwrap();
            tree.append_child(root, id).unwrap();
            id
        })
        .collect();
    (tree, ids)
}

/// The nodes of the standard empty document that [`html_document`] builds.
pub(crate) struct HtmlDocument {
    pub(crate) document: NodeId,
    pub(crate) html: NodeId,
    pub(crate) body: NodeId,
}

/// A document over the standard empty document.
pub(crate) fn html_document() -> (DocumentState, HtmlDocument) {
    let tree = new_document_tree();
    let document = tree.document().unwrap();
    let nodes = HtmlDocument {
        document,
        html: tree.document_element_of(document).unwrap(),
        body: tree.body_element(document).unwrap(),
    };
    (DocumentState::from_tree(tree), nodes)
}

pub(crate) fn tree_with(tag: &str, tabindex: Option<AttributeValue>) -> (VirtualTree, NodeId) {
    let mut tree = VirtualTree::new();
    let id = tree.create_node(tag).unwrap();
    if let Some(value) = tabindex {
        tree.set_attribute(id, "tabindex", value).unwrap();
    }
    (tree, id)
}

/// A window that applies focus plans as the real one does, with no platform behind it: a node
/// panics on a focus step that names a node with no handle, and a park only counts.
#[derive(Default)]
pub(crate) struct FakeWindow {
    pub(crate) handles: HashSet<NodeId>,
    pub(crate) focus: Option<NodeId>,
    pub(crate) parks: usize,
    pub(crate) reveals: RevealQueue,
}

impl FakeWindow {
    pub(crate) fn apply(&mut self, plan: &FocusPlan) {
        self.handles.extend(plan.gained.iter().copied());
        for step in &plan.steps {
            match *step {
                FocusStep::Focus(node) => {
                    assert!(
                        self.handles.contains(&node),
                        "the focus plan names {node}, which has no handle"
                    );
                    self.focus = Some(node);
                }
                FocusStep::Blur => self.focus = None,
            }
        }
        for node in &plan.lost {
            self.handles.remove(node);
        }
        if plan.park {
            self.parks += 1;
        }
        self.reveals.follow_plan(plan);
    }

    /// The nodes of the reveals a focus queued: `(retries, fresh)`.
    pub(crate) fn take_reveals(&mut self) -> (Vec<NodeId>, Vec<NodeId>) {
        let reveals = self.reveals.take();
        let nodes = |list: Vec<Reveal>| list.into_iter().map(|reveal| reveal.node).collect();
        (nodes(reveals.retries), nodes(reveals.fresh))
    }
}

/// A document of `markup` under `body`, and the window that shows it.
pub(crate) struct Shown {
    pub(crate) document: DocumentState,
    ids: HashMap<String, NodeId>,
    pub(crate) window: FakeWindow,
}

impl Shown {
    /// The window after its first frame.
    pub(crate) fn new(markup: &str) -> Self {
        let (document, ids) = page(markup);
        let mut shown = Self {
            document,
            ids,
            window: FakeWindow::default(),
        };
        shown.frame();
        shown
    }

    /// The node with the `id` `name`.
    pub(crate) fn id(&self, name: &str) -> NodeId {
        self.ids[name]
    }

    /// The `id` that `node` had in the markup.
    pub(crate) fn name(&self, node: Option<NodeId>) -> &str {
        self.ids
            .iter()
            .find(|&(_, &id)| Some(id) == node)
            .map_or("none", |(name, _)| name)
    }

    pub(crate) fn frame(&mut self) {
        self.document.observe_focus(self.window.focus);
        let plan = self.document.plan_focus_frame();
        self.window.apply(&plan);
    }

    /// A `focus()` of `name` and the frame that applies it.
    pub(crate) fn focus(&mut self, name: &str) {
        self.document.request_focus(self.id(name), false);
        self.frame();
    }

    /// A Tab press, forward or `backward`. Returns the `id` of the node it focuses.
    pub(crate) fn tab(&mut self, backward: bool) -> &str {
        self.document.observe_focus(self.window.focus);
        let (target, plan) = self.document.plan_tab(backward);
        self.window.apply(&plan);
        self.name(target)
    }

    /// The Tab press into the group of `markup`: forward from the field `a` before it, or
    /// `backward` from the field `z` after it.
    pub(crate) fn enter(&mut self, backward: bool) -> &str {
        self.focus(if backward { "z" } else { "a" });
        self.tab(backward)
    }
}

/// The radio buttons `r1` to `r3` of the group `g` between the fields `a` and `z`, each with the
/// attributes of its place in `extra`.
pub(crate) fn radios(extra: [&str; 3]) -> String {
    let [r1, r2, r3] = extra;
    format!(
        concat!(
            "<input id=a>",
            "<input type=radio name=g id=r1 {}>",
            "<input type=radio name=g id=r2 {}>",
            "<input type=radio name=g id=r3 {}>",
            "<input id=z>"
        ),
        r1, r2, r3
    )
}

/// An element `tag` with `tabindex="0"` and the `type` `kind` under `body`.
pub(crate) fn focusable(tree: &mut VirtualTree, tag: &str, kind: Option<&str>) -> NodeId {
    let id = tree.create_node(tag).unwrap();
    tree.set_attribute(id, "tabindex", "0").unwrap();
    if let Some(kind) = kind {
        tree.set_attribute(id, "type", kind).unwrap();
    }
    tree.append_child(BODY, id).unwrap();
    id
}

/// A model and a window after the frame that tracks `nodes`.
pub(crate) fn tracked(tree: &VirtualTree, nodes: &[NodeId]) -> (FocusModel, FakeWindow) {
    let mut model = FocusModel::default();
    let mut window = FakeWindow::default();
    for &node in nodes {
        model.mark_tab_dirty(node);
    }
    let _ = apply_frame(&mut model, tree, &mut window);
    (model, window)
}

/// A press that focuses `node`, as the window runs it, and the frame after it.
pub(crate) fn press(
    model: &mut FocusModel,
    tree: &VirtualTree,
    window: &mut FakeWindow,
    node: NodeId,
) {
    model.press_start(node, DOCUMENT_ELEMENT, Some(node));
    model.press_input(tree, node, Some(node));
    window.focus = Some(node);
    let _ = apply_frame(model, tree, window);
}

/// A Tab move, forward or `backward`, planned from the window's focus and applied to the window.
/// Returns the node it focuses.
pub(crate) fn tab(
    model: &mut FocusModel,
    tree: &VirtualTree,
    window: &mut FakeWindow,
    backward: bool,
) -> Option<NodeId> {
    model.observe_node(tree, window.focus);
    let (target, plan) = model.plan_tab(tree, &StyleCache::new(), BODY, backward);
    window.apply(&plan);
    target
}

/// A forward Tab move from no focus, and the frame after it. Returns the node it focuses.
pub(crate) fn tab_first(
    model: &mut FocusModel,
    tree: &VirtualTree,
    window: &mut FakeWindow,
) -> Option<NodeId> {
    let target = tab(model, tree, window, false);
    let _ = apply_frame(model, tree, window);
    target
}

/// The node style rules treat as focused and whether its focus is indicated.
pub(crate) fn drawn(model: &FocusModel, tree: &VirtualTree) -> (Option<NodeId>, bool) {
    model.visual_indication(tree, &StyleCache::new())
}

/// Runs a frame of `model` on `window` as the window does: it observes the window's focus, plans
/// the frame and applies the plan. Returns the transitions.
pub(crate) fn apply_frame(
    model: &mut FocusModel,
    tree: &VirtualTree,
    window: &mut FakeWindow,
) -> Vec<FocusTransition> {
    model.observe_node(tree, window.focus);
    let plan = model.plan_frame(tree, &StyleCache::new());
    window.apply(&plan);
    plan.transitions
}

/// A text state holding `value` with `selection` selected. The caret sits at the start of the
/// selection when `reversed`, else at its end.
pub(crate) fn at(value: &str, selection: Range<usize>, reversed: bool) -> TextControlState {
    if reversed {
        TextControlState::with_text(value, selection.end, selection.start, &[])
    } else {
        TextControlState::with_text(value, selection.start, selection.end, &[])
    }
}

/// A text state with a caret at `caret` in `value`.
pub(crate) fn caret_at(value: &str, caret: usize) -> TextControlState {
    at(value, caret..caret, false)
}

/// A text state whose caret an `End` put at the end of a soft row, drawn at the end of that row.
pub(crate) fn upstream_caret() -> TextControlState {
    let mut state = caret_at("aaaa bbbb cccc", 1);
    state.motion(
        Motion::RowEnd {
            at: 10,
            upstream: true,
        },
        false,
    );
    state
}

/// A text state of a multi-line control holding `value` with `selection` selected, the caret at its
/// end.
pub(crate) fn lines_at(value: &str, selection: Range<usize>) -> TextControlState {
    let mut state = TextControlState::new(LineBreaks::Keep);
    state.set_value(value);
    state.select(selection.start, selection.end);
    state
}

/// A document with an `input` for each id from `NODE_IN_TREE` to 8.
pub(crate) fn inputs_document() -> DocumentState {
    let mut tree = new_document_tree();
    while tree.create_node("input").unwrap() < 8 {}
    DocumentState::from_tree(tree)
}

/// A document whose text control `node` holds `value` with `anchor` to `focus` selected.
pub(crate) fn text_document(
    node: NodeId,
    value: &str,
    anchor: usize,
    focus: usize,
) -> DocumentState {
    let mut document = inputs_document();
    document.seed_text_control_value(node, value);
    document.edit_text_control(node, |state| state.select(anchor, focus));
    document
}

/// Types `text` into the text control `node` as one user edit at its selection.
pub(crate) fn type_into(document: &mut DocumentState, node: NodeId, text: &str) {
    let edit = document
        .text_control(node)
        .unwrap()
        .insert(text, InputType::InsertText)
        .unwrap();
    document.apply_text_control_edit(node, &edit, None);
}

/// Undoes the next step of the history. Returns the node it changed.
pub(crate) fn undo(document: &mut DocumentState) -> Option<NodeId> {
    let (node, id, edit) = document.undo_edit()?;
    document.apply_text_control_edit(node, &edit, Some(id))?;
    Some(node)
}

/// Redoes the next step of the history. Returns the node it changed.
pub(crate) fn redo(document: &mut DocumentState) -> Option<NodeId> {
    let (node, id, edit) = document.redo_edit()?;
    document.apply_text_control_edit(node, &edit, Some(id))?;
    Some(node)
}

/// A `View` that draws nothing, holds the buttons `held`, and records the nodes whose scroll reset
/// and the nodes it forgot.
// State of one test.
#[allow(clippy::disallowed_types)]
#[derive(Default)]
pub(crate) struct RecordingView {
    pub(crate) held: u8,
    pub(crate) resets: std::cell::RefCell<Vec<NodeId>>,
    pub(crate) forgotten: Vec<NodeId>,
}

impl View for RecordingView {
    fn node_box(&self, _id: NodeId) -> Option<NodeBox> {
        None
    }

    fn scroll_range(&self, _id: NodeId) -> ScrollRange {
        ScrollRange {
            offset: (0.0, 0.0),
            max: (0.0, 0.0),
        }
    }

    fn scroll_to(&self, _: &VirtualTree, _: NodeId, _: Option<f64>, _: Option<f64>) {}

    fn reveal(&self, _: &VirtualTree, _: &StyleCache, _: NodeId, _: Align, _: Align) -> bool {
        false
    }

    fn held_buttons(&self) -> u8 {
        self.held
    }

    fn reset_scroll(&self, _: &VirtualTree, id: NodeId) {
        self.resets.borrow_mut().push(id);
    }

    fn forget(&mut self, ids: &[NodeId]) {
        self.forgotten.extend_from_slice(ids);
    }
}

/// A document with one node under its `body`, and a view holding the left button.
pub(crate) fn mounted() -> (DocumentState, RecordingView, NodeId) {
    let view = RecordingView {
        held: 1,
        ..RecordingView::default()
    };
    let mut document = DocumentState::default();
    let node = document.create_node("div").unwrap();
    document.append_child(&view, BODY, node).unwrap();
    (document, view, node)
}

/// A document whose `body` holds the parse of `markup`, with each element that has an `id`, by
/// that id.
pub(crate) fn page(markup: &str) -> (DocumentState, HashMap<String, NodeId>) {
    let mut document = DocumentState::default();
    let (container, parsed) = document.parse_inner(BODY, markup).unwrap();
    document
        .replace_children(&RecordingView::default(), container, &parsed)
        .unwrap();
    let tree = document.tree();
    let ids = tree
        .subtree_with_content(BODY)
        .into_iter()
        .filter_map(|id| Some((tree.get(id)?.attributes().get("id")?.text(), id)))
        .collect();
    (document, ids)
}

/// The computed role of the element `t` of `markup`, parsed by `page`.
pub(crate) fn role_of(markup: &str) -> Option<&'static str> {
    let (document, ids) = page(markup);
    document.role(ids["t"]).map(crate::Role::as_str)
}

/// The accessible name of the element `t` of `markup`, parsed by `page`.
pub(crate) fn name_of(markup: &str) -> String {
    let (document, ids) = page(markup);
    document.accessible_name(ids["t"])
}

/// Step builders and checks that the tests of the undo history share.
pub(crate) mod history {
    use crate::text::{Effect, History};
    use crate::{Direction, Edit, InputType};
    use inca_node::tree::NodeId;
    use std::ops::Range;

    pub(crate) const A: NodeId = 1;
    pub(crate) const B: NodeId = 2;

    pub(crate) fn edit(input_type: InputType, range: Range<usize>, text: &str) -> Edit {
        let caret = range.start + text.len();
        Edit {
            input_type,
            range,
            text: text.to_owned(),
            selection: caret..caret,
            composition: None,
            data: Some(text.to_owned()),
            before_input_type: input_type,
        }
    }

    /// Records `text` typed at `at`.
    pub(crate) fn typed(history: &mut History, node: NodeId, at: usize, text: &str) {
        let edit = edit(InputType::InsertText, at..at, text);
        history.record(node, &edit, "", at..at, Direction::None);
    }

    /// Asserts that `edit` changes no text and leaves `selection`.
    pub(crate) fn assert_changes_nothing(edit: &Edit, selection: Range<usize>) {
        let caret = selection.start;
        assert_eq!((&edit.range, edit.text.as_str()), (&(caret..caret), ""));
        assert_eq!(edit.selection, selection);
    }

    /// How many steps undo goes through.
    pub(crate) fn depth(history: &History) -> usize {
        let mut history = history.clone();
        let mut count = 0;
        while let Some((_, id, _)) = history.undo_edit("", 0..0) {
            history.took_undo(id);
            count += 1;
        }
        count
    }

    pub(crate) fn took_undo(history: &mut History) -> (Direction, Effect) {
        let (_, id, _) = history.undo_edit("", 0..0).unwrap();
        history.took_undo(id).unwrap()
    }
}

/// A document with an `input` node `NODE_IN_TREE` that holds `text`.
pub(crate) fn input_document(text: &str) -> DocumentState {
    let mut tree = new_document_tree();
    let id = tree.create_node("input").unwrap();
    assert_eq!(id, NODE_IN_TREE);
    let mut document = DocumentState::from_tree(tree);
    document.seed_text_control_value(id, text);
    document
}

/// The id the first created node of a standard document gets.
pub(crate) const NODE_IN_TREE: NodeId = 4;

/// A document with a `textarea` `NODE_IN_TREE` that has no text state yet.
pub(crate) fn stateless_textarea_document() -> DocumentState {
    let mut document = DocumentState::default();
    assert_eq!(document.create_node("textarea").unwrap(), NODE_IN_TREE);
    assert!(document.text_control(NODE_IN_TREE).is_none());
    document
}

/// A document with a `textarea` `NODE_IN_TREE` with no children, and the text state it gets.
pub(crate) fn textarea_document() -> DocumentState {
    let mut tree = new_document_tree();
    let id = tree.create_node("textarea").unwrap();
    assert_eq!(id, NODE_IN_TREE);
    DocumentState::from_tree(tree)
}

/// Appends a new text node holding `data` to `parent` of `document`. Returns the text node.
pub(crate) fn append_text(document: &mut DocumentState, parent: NodeId, data: &str) -> NodeId {
    let text = document.create_node(inca_node::tree::TEXT_TAG).unwrap();
    document.set_data(text, data).unwrap();
    document
        .append_child(&RecordingView::default(), parent, text)
        .unwrap();
    text
}
