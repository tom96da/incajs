// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The algorithms of the markup setters `innerHTML`, `outerHTML` and `insertAdjacentHTML`, and of
//! the insertion of markup and of copies of a run of nodes. A setter parses the markup in the
//! context of a node, then puts the parsed nodes in place and reports each node that leaves the
//! tree.

use inca_node::{
    AttributeValue, MarkupNamespace, NodeId, ParsedHtml, TreeError, VirtualNode, VirtualTree,
};
use inca_style::set_style_text;

use crate::{DocumentState, View};

/// Where `insertAdjacentHTML` puts the nodes, relative to the node it is called on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    BeforeBegin,
    AfterBegin,
    BeforeEnd,
    AfterEnd,
}

impl Position {
    /// Reads `text` ignoring ASCII case. Any other string gives `None`.
    #[must_use]
    pub fn from_name(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "beforebegin" => Some(Self::BeforeBegin),
            "afterbegin" => Some(Self::AfterBegin),
            "beforeend" => Some(Self::BeforeEnd),
            "afterend" => Some(Self::AfterEnd),
            _ => None,
        }
    }
}

/// The children of `id`, or none when the node is gone.
#[must_use]
pub fn children_of(tree: &VirtualTree, id: NodeId) -> Vec<NodeId> {
    tree.get(id)
        .map_or_else(Vec::new, |node| node.children().to_vec())
}

impl DocumentState {
    /// Parses `markup` for `innerHTML` on `node_id`. Returns the node that takes the children,
    /// which is the content of a template, and the parse result.
    ///
    /// # Errors
    ///
    /// `NodeNotFound` when `node_id` is gone, or the error of the parse.
    pub fn parse_inner(
        &mut self,
        node_id: NodeId,
        markup: &str,
    ) -> Result<(NodeId, ParsedHtml), TreeError> {
        let tree = &mut self.tree;
        tree.get(node_id).ok_or(TreeError::NodeNotFound(node_id))?;
        let container = tree.template_content(node_id).unwrap_or(node_id);
        let parsed = tree.parse_html_with(Some(node_id), markup, &mut set_style_text)?;
        Ok((container, parsed))
    }

    /// Parses `markup` for `outerHTML` on `node_id` in the context of its parent. A node without a
    /// parent gives `None`.
    ///
    /// # Errors
    ///
    /// `NodeNotFound` when `node_id` is gone, `DocumentParent` when its parent is a document, or
    /// the error of the parse.
    pub fn parse_outer(
        &mut self,
        node_id: NodeId,
        markup: &str,
    ) -> Result<Option<ParsedHtml>, TreeError> {
        let tree = &mut self.tree;
        let node = tree.get(node_id).ok_or(TreeError::NodeNotFound(node_id))?;
        let Some(parent) = node.parent() else {
            return Ok(None);
        };
        if tree.get(parent).is_some_and(VirtualNode::is_document) {
            return Err(TreeError::DocumentParent(node_id));
        }
        tree.parse_html_with(Some(parent), markup, &mut set_style_text)
            .map(Some)
    }

    /// Parses `markup` for `insertAdjacentHTML` at `position` of `node_id`. Returns the node that
    /// takes the nodes, the node they go before (the last place without one) and the parse result.
    ///
    /// # Errors
    ///
    /// `NodeNotFound` when `node_id` is gone, `NoParent` or `DocumentParent` for a sibling position
    /// without an element parent, or the error of the parse.
    pub fn parse_adjacent(
        &mut self,
        node_id: NodeId,
        position: Position,
        markup: &str,
    ) -> Result<(NodeId, Option<NodeId>, ParsedHtml), TreeError> {
        let tree = &mut self.tree;
        let node = tree.get(node_id).ok_or(TreeError::NodeNotFound(node_id))?;
        let sibling = matches!(position, Position::BeforeBegin | Position::AfterEnd);
        let container = if sibling {
            node.parent().ok_or(TreeError::NoParent(node_id))?
        } else {
            node_id
        };
        if sibling && tree.get(container).is_some_and(VirtualNode::is_document) {
            return Err(TreeError::DocumentParent(node_id));
        }
        let context = match tree.get(container) {
            Some(node) if node.is_html("html") => None,
            _ => Some(container),
        };
        let parsed = tree.parse_html_with(context, markup, &mut set_style_text)?;
        let reference = match position {
            Position::BeforeBegin => Some(node_id),
            Position::AfterBegin => tree.first_child(node_id),
            Position::BeforeEnd => None,
            Position::AfterEnd => tree.next_sibling(node_id),
        };
        Ok((container, reference, parsed))
    }

    /// Moves the nodes of the parse result into `container` before `reference`, or last without
    /// one, then finishes the parse.
    ///
    /// # Errors
    ///
    /// The error of the insertion.
    pub fn insert_parsed(
        &mut self,
        view: &dyn View,
        parsed: &ParsedHtml,
        container: NodeId,
        reference: Option<NodeId>,
    ) -> Result<(), TreeError> {
        self.insert_before(view, container, parsed.fragment, reference)?;
        finish(self, parsed);
        Ok(())
    }

    /// Parses `markup` as content of `namespace` and inserts the nodes into `container` before
    /// `reference`, or last without one. Returns the first and the last node inserted, or `None`
    /// for empty markup.
    ///
    /// # Errors
    ///
    /// `NodeNotFound` when `container` is gone, `LeafParent` when it is a text node or a comment,
    /// `NotAChild` when `reference` is not a child of `container`, or the error of the parse or of
    /// the insertion. The first two checks run before the parse, so they create no node.
    pub fn insert_markup(
        &mut self,
        view: &dyn View,
        container: NodeId,
        reference: Option<NodeId>,
        namespace: MarkupNamespace,
        markup: &str,
    ) -> Result<Option<(NodeId, NodeId)>, TreeError> {
        self.check_insert_target(container, reference)?;
        let parsed = self
            .tree
            .parse_html_in(namespace, markup, &mut set_style_text)?;
        let first = self.tree.first_child(parsed.fragment);
        let last = self.tree.last_child(parsed.fragment);
        self.insert_parsed(view, &parsed, container, reference)?;
        Ok(first.zip(last))
    }

    /// Copies `first` and its next siblings up to `last` deep and inserts the copies into
    /// `container` before `reference`, or last without one. Returns the first and the last node
    /// inserted, or `None` without a change when `first` is gone or `last` is not reached from it.
    ///
    /// # Errors
    ///
    /// The checks of [`insert_markup`](Self::insert_markup) on `container` and `reference`, or the
    /// error of a copy or of an insertion.
    pub fn insert_copies(
        &mut self,
        view: &dyn View,
        container: NodeId,
        reference: Option<NodeId>,
        first: NodeId,
        last: NodeId,
    ) -> Result<Option<(NodeId, NodeId)>, TreeError> {
        self.check_insert_target(container, reference)?;
        let Some(run) = self.run_between(first, last) else {
            return Ok(None);
        };
        let mut inserted = Vec::new();
        for original in run {
            let copy = self.clone_node(original, true)?;
            inserted.extend(self.tree.nodes_to_move(copy));
            self.insert_before(view, container, copy, reference)?;
        }
        Ok(inserted.first().copied().zip(inserted.last().copied()))
    }

    /// `first` and its next siblings up to `last`, or `None` when `first` is gone or `last` is not
    /// among them.
    fn run_between(&self, first: NodeId, last: NodeId) -> Option<Vec<NodeId>> {
        self.tree.get(first)?;
        let mut run = vec![first];
        while run.last() != Some(&last) {
            run.push(self.tree.next_sibling(*run.last()?)?);
        }
        Some(run)
    }

    /// Checks that `container` can take children and that `reference` is one of them.
    fn check_insert_target(
        &self,
        container: NodeId,
        reference: Option<NodeId>,
    ) -> Result<(), TreeError> {
        let parent = self
            .tree
            .get(container)
            .ok_or(TreeError::NodeNotFound(container))?;
        if parent.is_character_data() {
            return Err(TreeError::LeafParent(container));
        }
        match reference {
            Some(child) if !parent.children().contains(&child) => Err(TreeError::NotAChild {
                parent: container,
                child,
            }),
            _ => Ok(()),
        }
    }

    /// Removes every child of `container` and puts the parse result in. Returns the old children.
    ///
    /// # Errors
    ///
    /// The error of a removal or of the insertion.
    pub fn replace_children(
        &mut self,
        view: &dyn View,
        container: NodeId,
        parsed: &ParsedHtml,
    ) -> Result<Vec<NodeId>, TreeError> {
        let old = children_of(&self.tree, container);
        for &child in &old {
            self.remove_child(view, container, child)?;
        }
        self.insert_parsed(view, parsed, container, None)?;
        Ok(old)
    }

    /// Replaces `node_id` with the parse result and finishes the parse. Returns `false` and changes
    /// nothing when the node has no parent.
    ///
    /// # Errors
    ///
    /// The error of the replacement.
    pub fn replace_with(
        &mut self,
        view: &dyn View,
        node_id: NodeId,
        parsed: &ParsedHtml,
    ) -> Result<bool, TreeError> {
        let Some(parent) = self.tree.get(node_id).and_then(VirtualNode::parent) else {
            return Ok(false);
        };
        self.replace_child(view, parent, parsed.fragment, node_id)?;
        finish(self, parsed);
        Ok(true)
    }
}

/// The steps that follow a parse once its nodes are in place: prints the style warnings of the
/// parse, gives an `input` the typed text of its `value` attribute, sanitized by its type, gives a
/// `textarea` the text of its children and frees the result fragment, which is empty.
fn finish(state: &mut DocumentState, parsed: &ParsedHtml) {
    for (node_id, line) in &parsed.warnings {
        state.warn_style(*node_id, line);
    }
    for node in &parsed.nodes {
        let typed = state
            .tree
            .get(node.id)
            .filter(|input| input.is_html("input"))
            .and_then(|input| input.attributes().get("value"))
            .and_then(AttributeValue::as_str)
            .map(str::to_owned);
        if let Some(typed) = typed {
            let typed = state.sanitized_value(node.id, &typed);
            state.seed_text_control_value(node.id, &typed);
        }
    }
    let ids: Vec<NodeId> = parsed.nodes.iter().map(|node| node.id).collect();
    state.sync_text_areas(&ids);
    state.tree.destroy_node(parsed.fragment);
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::tests::{BODY, RecordingView, rooted_tree};

    fn state_of(count: usize) -> (DocumentState, Vec<NodeId>) {
        let (tree, ids) = rooted_tree(count);
        (DocumentState::from_tree(tree), ids)
    }

    #[rstest]
    #[case::lower("beforebegin", Some(Position::BeforeBegin))]
    #[case::mixed("AfterBegin", Some(Position::AfterBegin))]
    #[case::upper("BEFOREEND", Some(Position::BeforeEnd))]
    #[case::after_end("afterend", Some(Position::AfterEnd))]
    #[case::unknown("inside", None)]
    fn a_position_reads_ignoring_case(#[case] text: &str, #[case] expected: Option<Position>) {
        assert_eq!(Position::from_name(text), expected);
    }

    #[rstest]
    #[case::number(r#"<input id="t" type="number" value="x">"#, "")]
    #[case::email(r#"<input id="t" type="email" value=" a@b ">"#, "a@b")]
    #[case::text(r#"<input id="t" value="ab">"#, "ab")]
    fn a_parsed_input_sanitizes_its_value_attribute_by_its_type(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        let (document, ids) = crate::tests::page(markup);

        assert_eq!(document.tree().control_value(ids["t"]), want);
    }

    #[test]
    fn replace_children_settles_each_old_child_before_the_new_nodes() {
        let (mut state, ids) = state_of(2);
        let view = RecordingView::default();
        let (container, parsed) = state.parse_inner(BODY, "<i></i>").unwrap();

        let old = state.replace_children(&view, container, &parsed).unwrap();

        let resets = view.resets.borrow();
        assert_eq!(old, ids);
        assert!(resets.len() > 2);
        assert_eq!(resets[..2], ids);
    }

    #[test]
    fn replace_with_settles_the_node_and_the_moved_nodes() {
        let (mut state, ids) = state_of(1);
        let view = RecordingView::default();
        let parsed = state.parse_outer(ids[0], "<i></i>").unwrap().unwrap();

        assert!(state.replace_with(&view, ids[0], &parsed).unwrap());

        let resets = view.resets.borrow();
        assert_eq!(resets[0], ids[0]);
        assert!(resets.len() > 1);
    }

    #[test]
    fn replace_with_a_parentless_node_changes_nothing() {
        let (mut state, _ids) = state_of(1);
        let view = RecordingView::default();
        let loose = state.create_node("p").unwrap();
        let (_, parsed) = state.parse_inner(loose, "<i></i>").unwrap();

        assert!(!state.replace_with(&view, loose, &parsed).unwrap());

        assert!(view.resets.borrow().is_empty());
    }

    #[test]
    fn parse_outer_on_a_parentless_node_gives_none() {
        let (mut state, _ids) = state_of(0);
        let loose = state.create_node("p").unwrap();

        assert_eq!(state.parse_outer(loose, "x").unwrap(), None);
    }

    #[test]
    fn parse_outer_under_a_document_is_refused() {
        let (mut state, _ids) = state_of(0);

        assert_eq!(state.parse_outer(1, "x"), Err(TreeError::DocumentParent(1)));
    }

    /// `container` and `reference` index `[body, first, second]`, the nodes of `rooted_tree(2)`.
    #[rstest]
    #[case::before_begin(Position::BeforeBegin, 0, Some(1))]
    #[case::after_begin(Position::AfterBegin, 1, None)]
    #[case::before_end(Position::BeforeEnd, 1, None)]
    #[case::after_end(Position::AfterEnd, 0, Some(2))]
    fn parse_adjacent_gives_the_insertion_point_of_each_position(
        #[case] position: Position,
        #[case] container: usize,
        #[case] reference: Option<usize>,
    ) {
        let (mut state, ids) = state_of(2);
        let nodes = [BODY, ids[0], ids[1]];

        let (got_container, got_reference, _parsed) =
            state.parse_adjacent(ids[0], position, "x").unwrap();

        assert_eq!(
            (got_container, got_reference),
            (nodes[container], reference.map(|i| nodes[i]))
        );
    }

    #[rstest]
    #[case::before_begin(Position::BeforeBegin)]
    #[case::after_end(Position::AfterEnd)]
    fn a_sibling_position_without_a_parent_is_refused(#[case] position: Position) {
        let (mut state, _ids) = state_of(0);
        let loose = state.create_node("p").unwrap();

        assert_eq!(
            state.parse_adjacent(loose, position, "x").map(|_| ()),
            Err(TreeError::NoParent(loose))
        );
    }

    #[test]
    fn a_parsed_input_publishes_the_text_of_its_value_attribute_as_no_user_edit() {
        let (document, ids) = crate::tests::page(r#"<input id="t" value="ab" required>"#);

        let control = document.tree().control_state(ids["t"]).unwrap();

        assert_eq!(control.value(), "ab");
        assert!(!control.is_user_edit() && !control.has_user_validity());
    }

    #[test]
    fn a_parsed_textarea_takes_its_child_text_with_a_clean_flag() {
        let (document, ids) = crate::tests::page(r#"<textarea id="t">a&#13;b</textarea>"#);

        let state = document.text_control(ids["t"]).unwrap();

        assert_eq!((state.value(), state.dirty()), ("a\nb", false));
    }

    #[test]
    fn a_parsed_style_attribute_applies_and_warns_once() {
        let (mut state, _ids) = state_of(0);
        let view = RecordingView::default();
        let lines = state.record_warnings();
        let (container, parsed) = state
            .parse_inner(BODY, r#"<p style="bogus:1;width:2px"></p>"#)
            .unwrap();

        state.replace_children(&view, container, &parsed).unwrap();

        let id = state.tree().get(container).unwrap().children()[0];
        assert_eq!(
            state.tree().get(id).unwrap().style_props().get("width"),
            Some(&"2px".into())
        );
        assert_eq!(lines.borrow().len(), 1, "{:?}", lines.borrow());
    }

    #[test]
    fn a_parsed_element_has_its_style_props_before_it_is_inserted() {
        let (mut state, _ids) = state_of(0);
        let (_, parsed) = state
            .parse_inner(BODY, r#"<p style="width:2px"></p>"#)
            .unwrap();

        let props = state.tree().get(parsed.nodes[0].id).unwrap().style_props();

        assert_eq!(props.get("width"), Some(&"2px".into()));
    }

    #[test]
    fn a_dropped_element_warns_once_and_in_parse_order() {
        let (mut state, _ids) = state_of(0);
        let view = RecordingView::default();
        let lines = state.record_warnings();
        let html = state.create_element_ns(None, None, "html").unwrap();
        // The frameset replaces the body, so the parser drops the paragraph before the result.
        let (container, parsed) = state
            .parse_inner(html, r#"<p style="bogus:1"></p><frameset style="bogus:2">"#)
            .unwrap();

        state.replace_children(&view, container, &parsed).unwrap();

        let lines = lines.borrow();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].contains("(p)"), "{lines:?}");
        assert!(lines[1].contains("(frameset)"), "{lines:?}");
    }

    #[test]
    fn a_parsed_input_takes_the_value_attribute_as_typed_text() {
        let (mut state, _ids) = state_of(0);
        let view = RecordingView::default();
        let (container, parsed) = state.parse_inner(BODY, "<input value=a>").unwrap();

        state.replace_children(&view, container, &parsed).unwrap();

        let id = state.tree().get(container).unwrap().children()[0];
        assert!(state.text_control(id).is_some());
    }

    /// The tag of each child of `parent`.
    fn tags_under(state: &DocumentState, parent: NodeId) -> Vec<String> {
        let tree = state.tree();
        children_of(tree, parent)
            .into_iter()
            .map(|id| tree.get(id).unwrap().local_name().to_owned())
            .collect()
    }

    /// The id the next created node gets, which a failed call leaves unchanged.
    fn next_id(state: &mut DocumentState) -> NodeId {
        state.create_node("b").unwrap()
    }

    #[rstest]
    #[case::before_a_reference(Some(0), &["i", "u", "div", "div"])]
    #[case::last_without_one(None, &["div", "div", "i", "u"])]
    fn insert_markup_returns_the_first_and_last_node_inserted(
        #[case] reference: Option<usize>,
        #[case] tags: &[&str],
    ) {
        let (mut state, ids) = state_of(2);
        let view = RecordingView::default();
        let reference = reference.map(|i| ids[i]);

        let (first, last) = state
            .insert_markup(
                &view,
                BODY,
                reference,
                MarkupNamespace::Html,
                "<i></i><u></u>",
            )
            .unwrap()
            .unwrap();

        let range = [first, last].map(|id| state.tree().get(id).unwrap().local_name().to_owned());
        assert_eq!(range, ["i", "u"]);
        assert_eq!(tags_under(&state, BODY), tags);
    }

    #[test]
    fn insert_markup_of_empty_markup_returns_none_and_leaves_no_node() {
        let (mut state, ids) = state_of(1);
        let view = RecordingView::default();

        let range = state
            .insert_markup(&view, BODY, None, MarkupNamespace::Html, "")
            .unwrap();

        assert_eq!(range, None);
        assert_eq!(children_of(state.tree(), BODY), ids);
    }

    #[test]
    fn insert_markup_before_a_reference_of_another_parent_creates_no_node() {
        let (mut state, ids) = state_of(1);
        let view = RecordingView::default();
        let other = state.create_node("div").unwrap();
        let before = next_id(&mut state);

        let result = state.insert_markup(&view, other, Some(ids[0]), MarkupNamespace::Html, "<i>");

        assert_eq!(
            result,
            Err(TreeError::NotAChild {
                parent: other,
                child: ids[0]
            })
        );
        assert_eq!(next_id(&mut state), before + 1);
    }

    #[test]
    fn insert_markup_into_a_gone_container_gives_node_not_found() {
        let (mut state, _ids) = state_of(0);
        let view = RecordingView::default();

        let result = state.insert_markup(&view, 999, None, MarkupNamespace::Html, "<i>");

        assert_eq!(result, Err(TreeError::NodeNotFound(999)));
    }

    #[test]
    fn insert_markup_into_a_text_node_gives_leaf_parent() {
        let (mut state, _ids) = state_of(0);
        let view = RecordingView::default();
        let text = state.create_node("#text").unwrap();

        let result = state.insert_markup(&view, text, None, MarkupNamespace::Html, "<i>");

        assert_eq!(result, Err(TreeError::LeafParent(text)));
    }

    #[test]
    fn insert_markup_warns_once_of_a_bad_style() {
        let (mut state, _ids) = state_of(0);
        let view = RecordingView::default();
        let lines = state.record_warnings();

        state
            .insert_markup(
                &view,
                BODY,
                None,
                MarkupNamespace::Html,
                r#"<p style="bogus:1"></p>"#,
            )
            .unwrap();

        assert_eq!(lines.borrow().len(), 1, "{:?}", lines.borrow());
    }

    #[test]
    fn insert_markup_sets_the_typed_text_of_an_input() {
        let (mut state, _ids) = state_of(0);
        let view = RecordingView::default();

        let (first, _) = state
            .insert_markup(&view, BODY, None, MarkupNamespace::Html, "<input value=a>")
            .unwrap()
            .unwrap();

        assert_eq!(state.text_control(first).unwrap().value(), "a");
    }

    /// A document whose `body` holds three nodes.
    fn trio() -> (DocumentState, [NodeId; 3]) {
        let (state, ids) = state_of(3);
        (state, [ids[0], ids[1], ids[2]])
    }

    #[test]
    fn insert_copies_of_a_run_inserts_deep_copies_in_order() {
        let (mut state, ids) = trio();
        let view = RecordingView::default();
        let child = state.create_node("i").unwrap();
        state.append_child(&view, ids[1], child).unwrap();

        let (first, last) = state
            .insert_copies(&view, BODY, Some(ids[0]), ids[1], ids[2])
            .unwrap()
            .unwrap();

        let children = children_of(state.tree(), BODY);
        assert_eq!(children[0], first);
        assert_eq!(children[1], last);
        assert_eq!(children[2..], ids);
        let copied = children_of(state.tree(), first);
        assert_eq!(copied.len(), 1);
        assert_ne!(copied[0], child);
    }

    #[test]
    fn insert_copies_of_a_run_keeps_the_originals() {
        let (mut state, ids) = trio();
        let view = RecordingView::default();
        let child = state.create_node("i").unwrap();
        state.append_child(&view, ids[1], child).unwrap();

        state
            .insert_copies(&view, BODY, Some(ids[0]), ids[1], ids[2])
            .unwrap();

        assert_eq!(children_of(state.tree(), ids[1]), [child]);
    }

    #[test]
    fn insert_copies_with_first_as_last_copies_a_node_without_a_parent() {
        let (mut state, _ids) = state_of(0);
        let view = RecordingView::default();
        let loose = state.create_node("p").unwrap();

        let (first, last) = state
            .insert_copies(&view, BODY, None, loose, loose)
            .unwrap()
            .unwrap();

        assert_eq!(first, last);
        assert_ne!(first, loose);
        assert_eq!(children_of(state.tree(), BODY), [first]);
    }

    #[test]
    fn insert_copies_without_a_next_sibling_returns_none_and_creates_no_node() {
        let (mut state, _ids) = state_of(0);
        let view = RecordingView::default();
        let loose = state.create_node("p").unwrap();
        let other = state.create_node("p").unwrap();
        let before = next_id(&mut state);

        let result = state.insert_copies(&view, BODY, None, loose, other);

        assert_eq!(result, Ok(None));
        assert_eq!(next_id(&mut state), before + 1);
    }

    #[test]
    fn insert_copies_of_a_gone_first_returns_none() {
        let (mut state, _ids) = state_of(0);
        let view = RecordingView::default();

        let result = state.insert_copies(&view, BODY, None, 999, 999);

        assert_eq!(result, Ok(None));
    }

    #[test]
    fn insert_copies_of_a_run_that_does_not_reach_last_changes_nothing() {
        let (mut state, ids) = trio();
        let view = RecordingView::default();
        let elsewhere = state.create_node("p").unwrap();
        let before = next_id(&mut state);

        let result = state.insert_copies(&view, BODY, None, ids[1], elsewhere);

        assert_eq!(result, Ok(None));
        assert_eq!(children_of(state.tree(), BODY).len(), 3);
        assert_eq!(next_id(&mut state), before + 1);
    }

    #[test]
    fn insert_copies_of_a_fragment_returns_the_nodes_it_inserted() {
        let (mut state, _ids) = state_of(0);
        let view = RecordingView::default();
        let fragment = state.create_node(inca_node::tree::FRAGMENT_TAG).unwrap();
        let (i, u) = (
            state.create_node("i").unwrap(),
            state.create_node("u").unwrap(),
        );
        state.append_child(&view, fragment, i).unwrap();
        state.append_child(&view, fragment, u).unwrap();

        let (first, last) = state
            .insert_copies(&view, BODY, None, fragment, fragment)
            .unwrap()
            .unwrap();

        assert_eq!(children_of(state.tree(), BODY), [first, last]);
    }

    #[test]
    fn insert_copies_copies_the_typed_text_of_an_input() {
        let (mut state, _ids) = state_of(0);
        let view = RecordingView::default();
        let (original, _) = state
            .insert_markup(&view, BODY, None, MarkupNamespace::Html, "<input value=a>")
            .unwrap()
            .unwrap();
        state.set_text_control_value(original, "typed", false);

        let (copy, _) = state
            .insert_copies(&view, BODY, None, original, original)
            .unwrap()
            .unwrap();

        assert_eq!(state.text_control(copy).unwrap().value(), "typed");
    }

    #[test]
    fn insert_copies_before_a_reference_of_another_parent_creates_no_node() {
        let (mut state, ids) = state_of(1);
        let view = RecordingView::default();
        let other = state.create_node("div").unwrap();
        let before = next_id(&mut state);

        let result = state.insert_copies(&view, other, Some(ids[0]), ids[0], ids[0]);

        assert_eq!(
            result,
            Err(TreeError::NotAChild {
                parent: other,
                child: ids[0]
            })
        );
        assert_eq!(next_id(&mut state), before + 1);
    }

    #[test]
    fn insert_copies_into_a_text_node_gives_leaf_parent() {
        let (mut state, ids) = state_of(1);
        let view = RecordingView::default();
        let text = state.create_node("#text").unwrap();
        let before = next_id(&mut state);

        let result = state.insert_copies(&view, text, None, ids[0], ids[0]);

        assert_eq!(result, Err(TreeError::LeafParent(text)));
        assert_eq!(next_id(&mut state), before + 1);
    }
}
