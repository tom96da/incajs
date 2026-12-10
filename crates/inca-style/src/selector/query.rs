// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Searching the descendants of a node for a selector.

use inca_node::tree::{NodeId, NodeKind, VirtualTree};
use selectors::Element;
use selectors::context::SelectorCaches;
use selectors::matching::matches_selector_list;

use super::matching::{Node, matching_context};
use super::{MatchFocus, SelectorError, parse};

/// The descendants of `start`, an element, a fragment or the document, that match `selector`, in
/// document order. The walk stops at the first match when `first_only` is set.
fn search(
    tree: &VirtualTree,
    start: NodeId,
    selector: &str,
    first_only: bool,
    focus: MatchFocus,
) -> Result<Vec<NodeId>, SelectorError> {
    let (list, _) = parse(selector)?;
    let mut found = Vec::new();
    let Some(start) = tree.get(start).filter(|node| {
        Node::of(tree, node.id()).is_some()
            || matches!(node.kind(), NodeKind::Document | NodeKind::Fragment)
    }) else {
        return Ok(found);
    };
    let scope = Node::of(tree, start.id()).map(|element| element.opaque());
    let mut caches = SelectorCaches::default();
    let mut context = matching_context(&mut caches, scope, focus);
    let mut pending: Vec<NodeId> = start.children().iter().rev().copied().collect();
    while let Some(id) = pending.pop() {
        let Some(element) = Node::of(tree, id) else {
            continue;
        };
        if matches_selector_list(&list, element, &mut context) {
            found.push(id);
            if first_only {
                break;
            }
        }
        pending.extend(element.node.children().iter().rev().copied());
    }
    Ok(found)
}

/// The first descendant of `node` that matches `selector` in document order, with `focus` for
/// `:focus`, `:focus-visible` and `:focus-within`. `:scope` and a top-level `&` are `node` when
/// it is an element. From the document they select its element, and from a fragment they select
/// no element, so a selector that starts with `:scope` finds nothing there. A node that is no
/// element, fragment or document, such as a text leaf or a comment, and an unknown id find
/// nothing.
///
/// # Errors
///
/// Returns a [`SelectorError`] when `selector` is not a valid selector list.
pub fn query_selector(
    tree: &VirtualTree,
    node: NodeId,
    selector: &str,
    focus: MatchFocus,
) -> Result<Option<NodeId>, SelectorError> {
    Ok(search(tree, node, selector, true, focus)?.first().copied())
}

/// Every descendant of `node` that matches `selector`, each once, in document order. The other
/// rules are those of [`query_selector`].
///
/// # Errors
///
/// Returns a [`SelectorError`] when `selector` is not a valid selector list.
pub fn query_selector_all(
    tree: &VirtualTree,
    node: NodeId,
    selector: &str,
    focus: MatchFocus,
) -> Result<Vec<NodeId>, SelectorError> {
    search(tree, node, selector, false, focus)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::*;
    use inca_node::tree::FRAGMENT_TAG;
    use rstest::rstest;

    /// `root > (a > (a1, a2), b)`, created in the order a, a1, b, a2, so that the creation order,
    /// the level order and the document order differ.
    fn forest() -> (Fixture, [NodeId; 4]) {
        let mut f = Fixture::new();
        let a = f.add(f.root, "div", "a");
        let a1 = f.add(a, "div", "a1");
        let b = f.add(f.root, "div", "b");
        let a2 = f.add(a, "div", "a2");
        (f, [a, a1, a2, b])
    }

    #[test]
    fn query_selector_all_lists_matches_in_document_order() {
        let (f, [a, a1, a2, b]) = forest();

        assert_eq!(
            query_selector_all(&f.tree, f.root, "*", MatchFocus::Drawn).unwrap(),
            [a, a1, a2, b]
        );
    }

    #[test]
    fn a_selector_list_yields_one_ordered_sequence_without_duplicates() {
        let p = page();

        assert_eq!(
            query_selector_all(&p.f.tree, p.f.root, "span, p, #p1", MatchFocus::Drawn).unwrap(),
            [p.p1, p.p2, p.p3]
        );
    }

    #[test]
    fn query_selector_returns_the_first_match_in_document_order() {
        let p = page();

        assert_eq!(
            query_selector(&p.f.tree, p.f.root, "p", MatchFocus::Drawn).unwrap(),
            Some(p.p1)
        );
    }

    #[test]
    fn query_selector_returns_none_without_a_match() {
        let p = page();

        assert_eq!(
            query_selector(&p.f.tree, p.f.root, "article", MatchFocus::Drawn).unwrap(),
            None
        );
    }

    #[test]
    fn a_matching_start_node_is_not_in_its_own_result() {
        let p = page();

        assert_eq!(
            query_selector_all(&p.f.tree, p.main, "section, p", MatchFocus::Drawn).unwrap(),
            [p.p1, p.p3]
        );
    }

    #[rstest]
    #[case::scope_child(":scope > p", &["p1", "p3"])]
    #[case::ampersand_child("& > p", &["p1", "p3"])]
    #[case::scope_alone(":scope", &[])]
    #[case::ampersand_alone("&", &[])]
    #[case::negated_scope(":not(:scope)", &["p1", "p2", "p3"])]
    fn scope_selects_the_start_node(#[case] selector: &str, #[case] expected: &[&str]) {
        let p = page();

        assert_eq!(
            query_selector_all(&p.f.tree, p.main, selector, MatchFocus::Drawn).unwrap(),
            expected.iter().map(|name| p.node(name)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn ancestors_outside_the_start_node_take_part_in_the_match() {
        let p = page();

        assert_eq!(
            query_selector_all(&p.f.tree, p.main, "div p", MatchFocus::Drawn).unwrap(),
            [p.p1, p.p3]
        );
    }

    #[test]
    fn text_leaves_and_comments_are_not_results() {
        let m = mixed();

        assert_eq!(
            query_selector_all(&m.f.tree, m.parent, "*", MatchFocus::Drawn).unwrap(),
            [m.a, m.b]
        );
    }

    #[rstest]
    #[case::unknown_id(9999)]
    #[case::text_leaf(mixed().text_node)]
    #[case::comment(mixed().comment)]
    fn an_unknown_text_or_comment_start_gives_an_empty_result(#[case] start: NodeId) {
        let m = mixed();

        assert!(
            query_selector_all(&m.f.tree, start, "*", MatchFocus::Drawn)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            query_selector(&m.f.tree, start, "*", MatchFocus::Drawn).unwrap(),
            None
        );
    }

    /// A fragment holding `div#outer > p#inner`.
    fn fragment_with_div() -> (Fixture, NodeId, [NodeId; 2]) {
        let mut f = Fixture::new();
        let fragment = f.tree.create_node(FRAGMENT_TAG).unwrap();
        let outer = f.add(fragment, "div", "outer");
        let inner = f.add(outer, "p", "inner");
        (f, fragment, [outer, inner])
    }

    #[test]
    fn a_fragment_start_finds_its_matching_child() {
        let (f, fragment, [outer, _]) = fragment_with_div();

        assert_eq!(
            query_selector_all(&f.tree, fragment, "div", MatchFocus::Drawn).unwrap(),
            [outer]
        );
    }

    #[test]
    fn a_fragment_start_finds_a_nested_descendant() {
        let (f, fragment, [_, inner]) = fragment_with_div();

        assert_eq!(
            query_selector_all(&f.tree, fragment, "p", MatchFocus::Drawn).unwrap(),
            [inner]
        );
    }

    #[test]
    fn a_fragment_start_stops_at_the_first_match_when_first_only_is_set() {
        let (f, fragment, [outer, _]) = fragment_with_div();

        assert_eq!(
            search(&f.tree, fragment, "div, p", true, MatchFocus::Drawn).unwrap(),
            [outer]
        );
    }

    #[test]
    fn a_parentless_node_searches_its_own_subtree() {
        let mut tree = VirtualTree::new();
        let top = tree.create_node("div").unwrap();
        let child = tree.create_node("p").unwrap();
        tree.append_child(top, child).unwrap();

        assert_eq!(
            query_selector_all(&tree, top, "p", MatchFocus::Drawn).unwrap(),
            [child]
        );
    }

    #[test]
    fn query_selector_all_walks_a_deep_chain_without_overflow() {
        let mut tree = VirtualTree::new();
        let mut top = tree.create_node("div").unwrap();
        for _ in 1..100_000 {
            let parent = tree.create_node("div").unwrap();
            tree.append_child(parent, top).unwrap();
            top = parent;
        }

        assert_eq!(
            query_selector_all(&tree, top, "*", MatchFocus::Drawn)
                .unwrap()
                .len(),
            99_999
        );
    }

    #[rstest]
    #[case::type_selector("div", &["root"])]
    #[case::scope(":scope", &["root"])]
    #[case::scope_children(":scope > *", &["first", "second"])]
    fn a_query_from_the_document_scopes_to_its_element(
        #[case] selector: &str,
        #[case] expected: &[&str],
    ) {
        let (mut f, document) = Fixture::with_document();
        let first = f.add(f.root, "p", "first");
        let second = f.add(f.root, "p", "second");
        let named = [("root", f.root), ("first", first), ("second", second)];

        assert_eq!(
            query_selector_all(&f.tree, document, selector, MatchFocus::Drawn).unwrap(),
            expected
                .iter()
                .map(|name| named.iter().find(|(n, _)| n == name).unwrap().1)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_query_never_finds_a_node_of_a_content() {
        let mut f = Fixture::new();
        let template = f.add(f.root, "template", "template");
        let content = f.tree.template_content(template).unwrap();
        let inner = node(&mut f.tree, "span");
        f.tree.append_child(content, inner).unwrap();

        assert_eq!(
            query_selector(&f.tree, f.root, "span", MatchFocus::Drawn).unwrap(),
            None
        );
        assert_eq!(
            query_selector(&f.tree, template, "span", MatchFocus::Drawn).unwrap(),
            None
        );
    }
}
