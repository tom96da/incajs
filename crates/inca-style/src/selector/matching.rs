// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Matching one node against a selector, and `closest`. The tests sit in the same file.

use std::fmt;

use inca_node::tree::{NodeId, NodeKind, VirtualNode, VirtualTree};
use selectors::attr::{AttrSelectorOperation, CaseSensitivity, NamespaceConstraint};
use selectors::bloom::BloomFilter;
use selectors::context::{
    MatchingContext, MatchingForInvalidation, MatchingMode, NeedsSelectorFlags, QuirksMode,
    SelectorCaches,
};
use selectors::matching::{ElementSelectorFlags, matches_selector_list};
use selectors::parser::SelectorList;
use selectors::{Element, OpaqueElement};

use super::{Atom, Impl, MatchFocus, PseudoClass, PseudoElement, SelectorError, parse};
use selectors::matching::matches_selector as matches_selector_one;

/// An element of the tree: a node that is neither text content, a comment nor a fragment.
#[derive(Clone, Copy)]
pub(super) struct Node<'t> {
    pub(super) tree: &'t VirtualTree,
    pub(super) node: &'t VirtualNode,
}

impl fmt::Debug for Node<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.node.id())
    }
}

/// Whether the data of `node` is not empty.
fn has_text(node: &VirtualNode) -> bool {
    !node.data().is_empty()
}

impl<'t> Node<'t> {
    pub(super) fn of(tree: &'t VirtualTree, id: NodeId) -> Option<Self> {
        tree.get(id)
            .filter(|node| node.is_element())
            .map(|node| Node { tree, node })
    }

    /// The nearest element above `node`.
    fn nearest_above(tree: &'t VirtualTree, node: &VirtualNode) -> Option<Self> {
        let mut parent = node.parent();
        while let Some(id) = parent {
            if let Some(element) = Node::of(tree, id) {
                return Some(element);
            }
            parent = tree.get(id)?.parent();
        }
        None
    }

    /// The element `step` places from this one among its parent's children, skipping nodes that
    /// are not elements.
    fn sibling(&self, step: isize) -> Option<Self> {
        let siblings = self.tree.get(self.node.parent()?)?.children();
        let at = siblings.iter().position(|&id| id == self.node.id())?;
        let mut index = at.checked_add_signed(step);
        while let Some(&id) = index.and_then(|i| siblings.get(i)) {
            if let Some(found) = Node::of(self.tree, id) {
                return Some(found);
            }
            index = index.and_then(|i| i.checked_add_signed(step));
        }
        None
    }
}

impl Element for Node<'_> {
    type Impl = Impl;

    fn opaque(&self) -> OpaqueElement {
        OpaqueElement::new(self.node)
    }

    fn parent_element(&self) -> Option<Self> {
        Node::nearest_above(self.tree, self.node)
    }

    fn parent_node_is_shadow_root(&self) -> bool {
        false
    }

    fn containing_shadow_host(&self) -> Option<Self> {
        None
    }

    fn is_pseudo_element(&self) -> bool {
        false
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        self.sibling(-1)
    }

    fn next_sibling_element(&self) -> Option<Self> {
        self.sibling(1)
    }

    fn first_element_child(&self) -> Option<Self> {
        self.node
            .children()
            .iter()
            .find_map(|&id| Node::of(self.tree, id))
    }

    fn is_html_element_in_html_document(&self) -> bool {
        true
    }

    fn has_local_name(&self, name: &Atom) -> bool {
        self.has_name(&name.0)
    }

    fn has_namespace(&self, _namespace: &Atom) -> bool {
        true
    }

    fn is_same_type(&self, other: &Self) -> bool {
        self.is_same_type_as(other)
    }

    fn attr_matches(
        &self,
        _namespace: &NamespaceConstraint<&Atom>,
        local_name: &Atom,
        operation: &AttrSelectorOperation<&Atom>,
    ) -> bool {
        self.attribute(&local_name.0)
            .is_some_and(|value| operation.eval_str(&value))
    }

    fn match_non_ts_pseudo_class(
        &self,
        class: &PseudoClass,
        context: &mut MatchingContext<Impl>,
    ) -> bool {
        match class {
            PseudoClass::Never(_) => false,
            PseudoClass::Defined | PseudoClass::DirLtr => true,
            PseudoClass::Hover
            | PseudoClass::Active
            | PseudoClass::Focus
            | PseudoClass::FocusVisible
            | PseudoClass::FocusWithin => self.is_in_interaction_state(class, context.extra_data),
            PseudoClass::Disabled
            | PseudoClass::Enabled
            | PseudoClass::ReadWrite
            | PseudoClass::ReadOnly
            | PseudoClass::Checked
            | PseudoClass::Indeterminate
            | PseudoClass::Default
            | PseudoClass::Required
            | PseudoClass::Optional
            | PseudoClass::PlaceholderShown
            | PseudoClass::Valid
            | PseudoClass::Invalid
            | PseudoClass::UserValid
            | PseudoClass::UserInvalid
            | PseudoClass::InRange
            | PseudoClass::OutOfRange
            | PseudoClass::Open => self.is_in_state(class),
        }
    }

    fn match_pseudo_element(
        &self,
        _pseudo: &PseudoElement,
        _context: &mut MatchingContext<Impl>,
    ) -> bool {
        false
    }

    fn apply_selector_flags(&self, _flags: ElementSelectorFlags) {}

    fn is_link(&self) -> bool {
        false
    }

    fn is_html_slot_element(&self) -> bool {
        false
    }

    fn has_id(&self, id: &Atom, case_sensitivity: CaseSensitivity) -> bool {
        self.attribute("id")
            .is_some_and(|value| case_sensitivity.eq(value.as_bytes(), id.0.as_bytes()))
    }

    fn has_class(&self, name: &Atom, case_sensitivity: CaseSensitivity) -> bool {
        let classes = self.node.classes();
        match case_sensitivity {
            CaseSensitivity::CaseSensitive => classes.contains(name.0.as_str()),
            CaseSensitivity::AsciiCaseInsensitive => classes
                .iter()
                .any(|class| case_sensitivity.eq(class.as_bytes(), name.0.as_bytes())),
        }
    }

    fn has_custom_state(&self, _name: &Atom) -> bool {
        false
    }

    fn imported_part(&self, _name: &Atom) -> Option<Atom> {
        None
    }

    fn is_part(&self, _name: &Atom) -> bool {
        false
    }

    fn is_empty(&self) -> bool {
        !self.node.children().iter().any(|&id| {
            self.tree.get(id).is_some_and(|child| {
                if child.is_element() {
                    true
                } else {
                    child.kind() == NodeKind::Text && has_text(child)
                }
            })
        })
    }

    fn is_root(&self) -> bool {
        let under_document = self
            .node
            .parent()
            .and_then(|parent| self.tree.get(parent))
            .is_some_and(VirtualNode::is_document);
        if under_document {
            return true;
        }
        self.tree.document().is_none() && self.node.parent().is_none()
    }

    fn add_element_unique_hashes(&self, _filter: &mut BloomFilter) -> bool {
        false
    }
}

pub(super) fn matching_context(
    caches: &mut SelectorCaches,
    scope: Option<OpaqueElement>,
    focus: MatchFocus,
) -> MatchingContext<'_, Impl> {
    let mut context = MatchingContext::new(
        MatchingMode::Normal,
        None,
        caches,
        QuirksMode::NoQuirks,
        NeedsSelectorFlags::No,
        MatchingForInvalidation::No,
    );
    context.scope_element = scope;
    context.extra_data = focus;
    context
}

pub(super) fn matches_with(
    list: &SelectorList<Impl>,
    element: Node<'_>,
    scope: OpaqueElement,
    focus: MatchFocus,
) -> bool {
    let mut caches = SelectorCaches::default();
    matches_selector_list(
        list,
        element,
        &mut matching_context(&mut caches, Some(scope), focus),
    )
}

pub(super) fn specificity_of_match(
    list: &SelectorList<Impl>,
    tree: &VirtualTree,
    id: NodeId,
    focus: MatchFocus,
) -> Option<u32> {
    let element = Node::of(tree, id)?;
    let mut caches = SelectorCaches::default();
    let mut context = matching_context(&mut caches, Some(element.opaque()), focus);
    list.slice()
        .iter()
        .filter(|selector| matches_selector_one(selector, 0, None, element, &mut context))
        .map(selectors::parser::Selector::specificity)
        .max()
}

/// Whether the element `node` matches `selector`, with `focus` for `:focus`, `:focus-visible` and
/// `:focus-within`.
/// A node that is not an element, such as a text leaf or a comment, and an unknown id match
/// nothing.
///
/// # Errors
///
/// Returns a [`SelectorError`] when `selector` is not a valid selector list.
pub fn matches_selector(
    tree: &VirtualTree,
    node: NodeId,
    selector: &str,
    focus: MatchFocus,
) -> Result<bool, SelectorError> {
    let (list, _) = parse(selector)?;
    Ok(Node::of(tree, node).is_some_and(|element| {
        let scope = element.opaque();
        matches_with(&list, element, scope, focus)
    }))
}

/// The nearest element at or above `node` that matches `selector`, with `focus` for `:focus`,
/// `:focus-visible` and `:focus-within`. A `#text` node starts at its nearest element ancestor,
/// and a comment and an unknown id find nothing.
///
/// # Errors
///
/// Returns a [`SelectorError`] when `selector` is not a valid selector list.
pub fn closest_selector(
    tree: &VirtualTree,
    node: NodeId,
    selector: &str,
    focus: MatchFocus,
) -> Result<Option<NodeId>, SelectorError> {
    let (list, _) = parse(selector)?;
    let Some(start) = tree.get(node) else {
        return Ok(None);
    };
    if start.kind() == NodeKind::Comment {
        return Ok(None);
    }
    let scope = OpaqueElement::new(start);
    let mut current = Node::of(tree, node).or_else(|| Node::nearest_above(tree, start));
    while let Some(element) = current {
        if matches_with(&list, element, scope, focus) {
            return Ok(Some(element.node.id()));
        }
        current = element.parent_element();
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::set_style_text;
    use crate::tests::*;
    use inca_node::tree::{AttributeValue, FRAGMENT_TAG};
    use rstest::rstest;

    #[rstest]
    #[case::type_selector("p1", "p", true)]
    #[case::type_selector_miss("p1", "span", false)]
    #[case::id("main", "#main", true)]
    #[case::id_miss("main", "#p1", false)]
    #[case::class("main", ".card", true)]
    #[case::class_miss("main", ".other", false)]
    #[case::attribute_equals("main", "[data-k=\"ab-cd ef\"]", true)]
    #[case::attribute_miss("main", "[data-k$=ab]", false)]
    #[case::child("p1", "section > p", true)]
    #[case::child_miss("p1", "div > p", false)]
    #[case::adjacent("p2", "p + span", true)]
    #[case::adjacent_miss("p1", "span + p", false)]
    fn a_selector_form_matches_by_its_grammar(
        #[case] target: &str,
        #[case] selector: &str,
        #[case] expected: bool,
    ) {
        let p = page();

        assert_eq!(p.f.matches(p.node(target), selector), expected);
    }

    #[test]
    fn closest_returns_the_node_itself_when_it_matches() {
        let p = page();

        assert_eq!(p.f.closest(p.p1, "p"), Some(p.p1));
    }

    #[test]
    fn closest_returns_the_nearest_of_two_matching_ancestors() {
        let mut f = Fixture::new();
        let outer = f.add(f.root, "div", "outer");
        let inner = f.add(outer, "div", "inner");
        let leaf = f.add(inner, "p", "leaf");

        assert_eq!(f.closest(leaf, "div"), Some(inner));
    }

    #[test]
    fn closest_returns_none_without_a_match() {
        let p = page();

        assert_eq!(p.f.closest(p.p1, ".missing"), None);
    }

    #[rstest]
    #[case::second_class(".b", true)]
    #[case::both_classes(".a.b", true)]
    #[case::substring(".ab", false)]
    fn a_class_selector_reads_the_class_list(#[case] selector: &str, #[case] expected: bool) {
        let mut p = page();
        p.f.attr(p.p1, "class", "a b");

        assert_eq!(p.f.matches(p.p1, selector), expected);
    }

    #[test]
    fn a_type_name_ignores_case() {
        let p = page();

        assert!(p.f.matches(p.f.root, "DIV"));
    }

    #[test]
    fn an_attribute_name_ignores_case() {
        let p = page();

        assert!(p.f.matches(p.main, "[DATA-K]"));
    }

    #[test]
    fn an_attribute_value_keeps_its_case() {
        let p = page();

        assert!(!p.f.matches(p.main, "[data-k=\"AB-CD EF\"]"));
    }

    #[test]
    fn the_type_attribute_value_ignores_case() {
        let mut p = page();
        p.f.attr(p.p1, "type", "Text");

        assert!(p.f.matches(p.p1, "[type=text]"));
    }

    #[test]
    fn an_ampersand_matches_the_called_node() {
        let p = page();

        assert!(p.f.matches(p.p1, "&"));
    }

    #[rstest]
    #[case::first_of_its_type("p1", "p:first-of-type", true)]
    #[case::first_of_another_type("p2", "span:first-of-type", true)]
    #[case::second_of_its_type("p3", "p:first-of-type", false)]
    #[case::last_of_its_type("p3", "p:last-of-type", true)]
    fn of_type_pseudo_classes_compare_the_tag(
        #[case] target: &str,
        #[case] selector: &str,
        #[case] expected: bool,
    ) {
        let p = page();

        assert_eq!(p.f.matches(p.node(target), selector), expected);
    }

    #[rstest]
    #[case::first_child(":first-child", true, false)]
    #[case::nth_child(":nth-child(2)", false, true)]
    #[case::last_child(":last-child", false, true)]
    fn position_classes_skip_a_comment_and_a_text_node(
        #[case] selector: &str,
        #[case] a_matches: bool,
        #[case] b_matches: bool,
    ) {
        let m = mixed();

        assert_eq!(m.f.matches(m.a, selector), a_matches);
        assert_eq!(m.f.matches(m.b, selector), b_matches);
    }

    #[test]
    fn an_adjacent_combinator_skips_the_non_elements() {
        let m = mixed();

        assert!(m.f.matches(m.b, "span + span"));
    }

    #[test]
    fn empty_counts_a_non_empty_text_leaf() {
        let mut f = Fixture::new();
        let holder = f.add(f.root, "div", "holder");
        let leaf = f.add(holder, "#text", "l");
        f.tree.set_data(leaf, "x").unwrap();

        assert!(!f.matches(holder, ":empty"));
    }

    #[test]
    fn empty_ignores_a_comment() {
        let mut f = Fixture::new();
        let holder = f.add(f.root, "div", "holder");
        f.add(holder, "#comment", "c");

        assert!(f.matches(holder, ":empty"));
    }

    #[test]
    fn empty_is_false_for_an_element_child() {
        let p = page();

        assert!(!p.f.matches(p.main, ":empty"));
    }

    #[test]
    fn empty_is_true_for_a_childless_element() {
        let p = page();

        assert!(p.f.matches(p.p1, ":empty"));
    }

    #[test]
    fn root_falls_back_to_the_parentless_node_without_a_document() {
        let mut tree = VirtualTree::new();
        let top = tree.create_node("div").unwrap();
        let child = tree.create_node("p").unwrap();
        tree.append_child(top, child).unwrap();

        assert!(matches_selector(&tree, top, ":root", MatchFocus::Drawn).unwrap());
        assert!(!matches_selector(&tree, child, ":root", MatchFocus::Drawn).unwrap());
    }

    #[test]
    fn empty_ignores_a_text_leaf_with_empty_data() {
        let mut f = Fixture::new();
        let holder = f.add(f.root, "div", "holder");
        let leaf = f.add(holder, "#text", "l");
        f.tree.set_data(leaf, "").unwrap();

        assert!(f.matches(holder, ":empty"));
    }

    #[rstest]
    #[case::the_root("root", true)]
    #[case::a_child("p1", false)]
    fn root_matches_the_tree_root_only(#[case] node: &str, #[case] expected: bool) {
        let p = page();

        assert_eq!(p.f.matches(p.node(node), ":root"), expected);
    }

    #[test]
    fn scope_matches_the_called_node() {
        let p = page();

        assert!(p.f.matches(p.p1, ":scope"));
    }

    #[rstest]
    #[case::the_called_node("span:scope", Some("p2"))]
    #[case::an_ancestor("section:scope", None)]
    fn closest_keeps_the_scope_across_the_ancestors(
        #[case] selector: &str,
        #[case] expected: Option<&str>,
    ) {
        let p = page();

        assert_eq!(
            p.f.closest(p.p2, selector),
            expected.map(|name| p.node(name))
        );
    }

    #[test]
    fn a_comment_matches_nothing() {
        let m = mixed();

        assert!(!m.f.matches(m.comment, "*"));
    }

    #[test]
    fn a_comment_finds_no_closest() {
        let m = mixed();

        assert_eq!(m.f.closest(m.comment, "*"), None);
    }

    #[rstest]
    #[case::number("n", AttributeValue::Number(3.0), "[n=\"3\"]", true)]
    #[case::boolean_true("b", AttributeValue::Bool(true), "[b=\"true\"]", true)]
    #[case::boolean_false("b", AttributeValue::Bool(false), "[b=\"false\"]", true)]
    fn an_attribute_compares_its_printed_text(
        #[case] key: &str,
        #[case] value: AttributeValue,
        #[case] selector: &str,
        #[case] expected: bool,
    ) {
        let mut p = page();
        p.f.attr(p.p1, key, value);

        assert_eq!(p.f.matches(p.p1, selector), expected);
    }

    #[rstest]
    #[case::presence("[style]")]
    #[case::substring("[style*=width]")]
    #[case::derived_text("[style=\"width: 1px;\"]")]
    fn the_style_attribute_matches_as_derived_text(#[case] selector: &str) {
        let mut p = page();
        set_style_text(&mut p.f.tree, p.p1, "WIDTH:1px").unwrap();

        assert!(p.f.matches(p.p1, selector));
    }

    /// `parent > [a, comment, b]` with a `c` under `b`.
    fn has_fixture() -> (Fixture, NodeId, NodeId) {
        let mut f = Fixture::new();
        let parent = f.add(f.root, "div", "parent");
        let a = f.add(parent, "span", "a");
        f.add(parent, "#comment", "comment");
        let b = f.add(parent, "b", "b");
        f.add(b, "c", "c");
        (f, parent, a)
    }

    #[rstest]
    #[case::child(":has(> span)", true)]
    #[case::descendant(":has(b c)", true)]
    #[case::deep(":has(c)", true)]
    fn has_looks_through_relative_selectors_below(#[case] selector: &str, #[case] expected: bool) {
        let (f, parent, _) = has_fixture();

        assert_eq!(f.matches(parent, selector), expected);
    }

    #[rstest]
    #[case::adjacent(":has(+ b)")]
    #[case::general_sibling(":has(~ b)")]
    fn has_looks_past_a_comment_to_the_next_siblings(#[case] selector: &str) {
        let (f, _, a) = has_fixture();

        assert!(f.matches(a, selector));
    }

    #[test]
    fn a_text_node_is_no_subject_of_a_selector() {
        let m = mixed();

        assert!(!m.f.matches(m.text_node, "*"));
    }

    #[test]
    fn a_text_node_is_no_child_for_has() {
        let m = mixed();

        assert!(!m.f.matches(m.parent, "div:has(> :not(span))"));
    }

    #[test]
    fn closest_from_a_text_node_starts_at_its_nearest_element_ancestor() {
        let m = mixed();

        assert_eq!(m.f.closest(m.text_node, "div"), Some(m.parent));
        assert_eq!(m.f.closest(m.text_node, ":not(div)"), None);
    }

    #[test]
    fn closest_from_a_child_in_a_fragment_finds_no_fragment() {
        let mut f = crate::tests::Fixture::new();
        let fragment = f.tree.create_node(FRAGMENT_TAG).unwrap();
        f.attr(fragment, "id", "box");
        let inside = f.tree.create_node("span").unwrap();
        f.tree.append_child(fragment, inside).unwrap();

        assert_eq!(f.closest(inside, "#box"), None);
    }

    #[test]
    fn an_unknown_node_matches_nothing() {
        let p = page();

        assert!(!matches_selector(&p.f.tree, 9999, "*", MatchFocus::Drawn).unwrap());
        assert_eq!(
            closest_selector(&p.f.tree, 9999, "*", MatchFocus::Drawn).unwrap(),
            None
        );
    }

    #[test]
    fn root_is_the_element_child_of_the_document() {
        let (mut f, _) = Fixture::with_document();
        let child = f.add(f.root, "div", "child");

        assert!(f.matches(f.root, ":root"));
        assert!(!f.matches(child, ":root"));
    }

    #[test]
    fn root_is_the_element_child_of_a_copied_document() {
        let (mut f, document) = Fixture::with_document();
        let child = f.add(f.root, "div", "child");
        let copies = f.tree.clone_subtree(document, true).unwrap();
        let (copied_root, copied_child) = (copies[1].1, copies[2].1);

        assert!(f.matches(copied_root, ":root"));
        assert!(!f.matches(copied_child, ":root"));
        assert!(!f.matches(child, ":root"));
    }

    #[test]
    fn root_follows_the_replaced_document_element() {
        let (mut f, document) = Fixture::with_document();
        let div = f.tree.create_node("div").unwrap();
        f.tree.replace_child(document, div, f.root).unwrap();

        assert!(f.matches(div, ":root"));
        assert!(!f.matches(f.root, ":root"));
    }

    #[test]
    fn the_universal_selector_never_matches_the_document() {
        let (f, document) = Fixture::with_document();

        assert!(!f.matches(document, "*"));
    }
}
