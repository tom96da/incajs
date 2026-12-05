// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The interaction-state pseudo-classes: `:hover` and `:active` read the state the tree keeps,
//! and `:focus`, `:focus-visible` and `:focus-within` read the focus a match names. The tests of
//! these sit in the same file.

use inca_node::tree::NodeId;

use super::{Node, PseudoClass};

/// The focus that `:focus`, `:focus-visible` and `:focus-within` match against.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MatchFocus {
    /// The focus the tree holds, which the drawn frame shows.
    #[default]
    Drawn,
    /// The given focused node, or no node, and whether its focus is indicated.
    Given(Option<NodeId>, bool),
}

impl Node<'_> {
    /// Whether the element is in the interaction state `class`, with `focus` for `:focus`,
    /// `:focus-visible` and `:focus-within`. Any other pseudo-class is false.
    pub(super) fn is_in_interaction_state(&self, class: &PseudoClass, focus: MatchFocus) -> bool {
        let id = self.node.id();
        let tree = self.tree;
        match (class, focus) {
            (PseudoClass::Hover, _) => tree.is_hovered(id),
            (PseudoClass::Active, _) => tree.is_active(id),
            (PseudoClass::Focus, MatchFocus::Drawn) => tree.is_focused(id),
            (PseudoClass::FocusWithin, MatchFocus::Drawn) => tree.is_focus_within(id),
            (PseudoClass::FocusVisible, MatchFocus::Drawn) => tree.is_focus_indicated(id),
            (PseudoClass::Focus, MatchFocus::Given(node, _)) => {
                node == Some(id) && tree.is_connected(id)
            }
            (PseudoClass::FocusVisible, MatchFocus::Given(node, indicated)) => {
                indicated && node == Some(id) && tree.is_connected(id)
            }
            (PseudoClass::FocusWithin, MatchFocus::Given(node, _)) => node.is_some_and(|focus| {
                tree.is_connected(focus) && tree.ancestors(focus).any(|a| a == id)
            }),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use inca_node::tree::{AttributeValue, NodeId};
    use rstest::rstest;

    use super::MatchFocus;
    use crate::matches_selector;
    use crate::tests::{Fixture, text};

    /// `root > (card > input, other)`.
    struct Scene {
        f: Fixture,
        card: NodeId,
        input: NodeId,
        other: NodeId,
    }

    fn scene() -> Scene {
        let mut f = Fixture::new();
        let card = f.add(f.root, "div", "card");
        f.attr(card, "class", "card");
        let input = f.add(card, "input", "input");
        let other = f.add(f.root, "div", "other");
        Scene {
            f,
            card,
            input,
            other,
        }
    }

    /// Puts the input and its ancestors on the path of `class` (`:hover` or `:active`).
    fn put_on_path(s: &mut Scene, class: &str) {
        let path: Vec<_> = s.f.tree.ancestors(s.input).collect();
        match class {
            ":hover" => s.f.tree.set_hover_path(&path),
            _ => s.f.tree.set_active_path(&path),
        };
    }

    fn width(f: &Fixture, node: NodeId) -> Option<AttributeValue> {
        f.cache.computed_style(&f.tree, node).get("width").cloned()
    }

    #[test]
    fn focus_matches_the_focused_node() {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));

        assert!(s.f.matches(s.input, ":focus"));
    }

    #[test]
    fn focus_does_not_match_the_ancestor_of_the_focused_node() {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));

        assert!(!s.f.matches(s.card, ":focus"));
    }

    #[rstest]
    #[case::the_node(|s: &Scene| s.input, true)]
    #[case::its_parent(|s: &Scene| s.card, true)]
    #[case::the_root(|s: &Scene| s.f.root, true)]
    #[case::a_sibling_branch(|s: &Scene| s.other, false)]
    fn focus_within_matches_the_focused_node_and_its_ancestors(
        #[case] node: fn(&Scene) -> NodeId,
        #[case] expected: bool,
    ) {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));

        assert_eq!(s.f.matches(node(&s), ":focus-within"), expected);
    }

    #[rstest]
    #[case::indicated_node(|s: &Scene| s.input, true, true)]
    #[case::unindicated_node(|s: &Scene| s.input, false, false)]
    #[case::ancestor_of_the_indicated_node(|s: &Scene| s.card, true, false)]
    fn focus_visible_matches_only_the_focused_node_whose_focus_is_indicated(
        #[case] node: fn(&Scene) -> NodeId,
        #[case] indicated: bool,
        #[case] expected: bool,
    ) {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));
        s.f.tree.set_focus_indicated(indicated);

        assert_eq!(s.f.matches(node(&s), ":focus-visible"), expected);
    }

    #[test]
    fn a_detached_indicated_node_matches_focus_visible_again_once_attached() {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));
        s.f.tree.set_focus_indicated(true);
        s.f.tree.remove_child(s.f.root, s.card).unwrap();
        let detached = s.f.matches(s.input, ":focus-visible");
        s.f.tree.insert_before(s.f.root, s.card, None).unwrap();

        assert!(!detached);
        assert!(s.f.matches(s.input, ":focus-visible"));
    }

    #[rstest]
    #[case::focus_on_the_node(|s: &Scene| s.input, ":focus")]
    #[case::focus_within_on_the_node(|s: &Scene| s.input, ":focus-within")]
    #[case::focus_within_on_the_ancestor(|s: &Scene| s.card, ":focus-within")]
    fn a_focused_node_that_is_detached_stops_matching(
        #[case] node: fn(&Scene) -> NodeId,
        #[case] selector: &str,
    ) {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));
        s.f.tree.remove_child(s.f.root, s.card).unwrap();

        assert!(!s.f.matches(node(&s), selector));
    }

    #[rstest]
    #[case::the_same_parent(|s: &Scene| s.card)]
    #[case::another_parent(|s: &Scene| s.other)]
    fn a_detached_focused_node_matches_again_once_attached(#[case] parent: fn(&Scene) -> NodeId) {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));
        s.f.tree.remove_child(s.card, s.input).unwrap();
        let detached = s.f.matches(s.input, ":focus");
        s.f.tree.insert_before(parent(&s), s.input, None).unwrap();

        assert!(!detached);
        assert!(s.f.matches(s.input, ":focus"));
    }

    #[test]
    fn a_focused_node_moved_by_append_child_keeps_matching() {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));
        s.f.tree.append_child(s.other, s.input).unwrap();

        assert!(s.f.matches(s.input, ":focus"));
        assert!(s.f.matches(s.other, ":focus-within"));
    }

    #[test]
    fn a_rule_reads_the_focus_within_of_an_ancestor_live() {
        let mut s = scene();
        s.f.sheet(".card:focus-within .title { width: 5px }");
        let title = s.f.add(s.card, "span", "title");
        s.f.attr(title, "class", "title");
        let before = width(&s.f, title);
        s.f.tree.set_focus(Some(s.input));
        let during = width(&s.f, title);
        s.f.tree.set_focus(None);

        assert_eq!(before, None);
        assert_eq!(during, Some(text("5px")));
        assert_eq!(width(&s.f, title), None);
    }

    #[test]
    fn a_focus_rule_applies_only_while_the_node_is_focused() {
        let mut s = scene();
        s.f.sheet("input:focus { width: 1px }");
        let before = width(&s.f, s.input);
        s.f.tree.set_focus(Some(s.input));
        let during = width(&s.f, s.input);
        s.f.tree.set_focus(None);

        assert_eq!(before, None);
        assert_eq!(during, Some(text("1px")));
        assert_eq!(width(&s.f, s.input), None);
    }

    /// Whether `node` matches `selector` with `focus` given for the match, unindicated.
    fn matches_given(s: &Scene, node: NodeId, selector: &str, focus: Option<NodeId>) -> bool {
        matches_selector(&s.f.tree, node, selector, MatchFocus::Given(focus, false)).unwrap()
    }

    #[rstest]
    #[case::focus_on_the_given_node(|s: &Scene| s.input, ":focus", true)]
    #[case::focus_on_the_drawn_node(|s: &Scene| s.other, ":focus", false)]
    #[case::focus_within_on_an_ancestor_of_the_given_node(|s: &Scene| s.card, ":focus-within", true)]
    #[case::focus_within_on_the_drawn_node(|s: &Scene| s.other, ":focus-within", false)]
    #[case::a_compound_that_climbs_to_the_ancestor(
        |s: &Scene| s.input,
        ".card:focus-within > input:focus",
        true
    )]
    fn a_given_focus_matches_in_place_of_the_drawn_one(
        #[case] node: fn(&Scene) -> NodeId,
        #[case] selector: &str,
        #[case] expected: bool,
    ) {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.other));

        assert_eq!(
            matches_given(&s, node(&s), selector, Some(s.input)),
            expected
        );
    }

    #[rstest]
    #[case::indicated(true, true)]
    #[case::unindicated(false, false)]
    fn a_given_focus_matches_focus_visible_only_when_it_is_indicated(
        #[case] indicated: bool,
        #[case] expected: bool,
    ) {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.other));
        let given = MatchFocus::Given(Some(s.input), indicated);

        assert_eq!(
            matches_selector(&s.f.tree, s.input, ":focus-visible", given).unwrap(),
            expected
        );
        assert!(!matches_selector(&s.f.tree, s.other, ":focus-visible", given).unwrap());
    }

    #[test]
    fn a_given_absent_focus_matches_no_node_the_tree_holds_as_focused() {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));

        assert!(!matches_given(&s, s.input, ":focus", None));
        assert!(!matches_given(&s, s.card, ":focus-within", None));
    }

    #[rstest]
    #[case::focus_on_the_node(|s: &Scene| s.input, ":focus")]
    #[case::focus_within_on_the_ancestor(|s: &Scene| s.card, ":focus-within")]
    fn a_given_focus_that_is_detached_matches_nothing(
        #[case] node: fn(&Scene) -> NodeId,
        #[case] selector: &str,
    ) {
        let mut s = scene();
        s.f.tree.remove_child(s.f.root, s.card).unwrap();

        assert!(!matches_given(&s, node(&s), selector, Some(s.input)));
    }

    #[rstest]
    #[case::hover(":hover")]
    #[case::active(":active")]
    fn a_pointer_state_matches_the_node_and_its_ancestors(#[case] class: &str) {
        let mut s = scene();
        put_on_path(&mut s, class);

        assert!(s.f.matches(s.input, class));
        assert!(s.f.matches(s.card, class));
        assert!(s.f.matches(s.f.root, class));
    }

    #[rstest]
    #[case::hover(":hover")]
    #[case::active(":active")]
    fn a_pointer_state_does_not_match_a_sibling_branch(#[case] class: &str) {
        let mut s = scene();
        put_on_path(&mut s, class);

        assert!(!s.f.matches(s.other, class));
    }

    #[rstest]
    #[case::hover_set_active_read(":hover", ":active")]
    #[case::active_set_hover_read(":active", ":hover")]
    fn a_pointer_state_does_not_answer_for_the_other_one(#[case] set: &str, #[case] read: &str) {
        let mut s = scene();
        put_on_path(&mut s, set);

        assert!(!s.f.matches(s.input, read));
    }

    #[test]
    fn a_negated_hover_matches_an_unhovered_node() {
        let s = scene();

        assert!(s.f.matches(s.input, ":not(:hover)"));
    }

    #[test]
    fn a_negated_hover_does_not_match_a_hovered_node() {
        let mut s = scene();
        put_on_path(&mut s, ":hover");

        assert!(!s.f.matches(s.input, ":not(:hover)"));
    }

    #[test]
    fn a_hover_name_is_read_case_insensitively() {
        let mut s = scene();
        put_on_path(&mut s, ":hover");

        assert!(s.f.matches(s.input, ":HOVER"));
    }

    #[rstest]
    #[case::hover(":hover")]
    #[case::active(":active")]
    fn a_detached_pointer_node_stops_matching_while_its_ancestors_keep_matching(
        #[case] class: &str,
    ) {
        let mut s = scene();
        put_on_path(&mut s, class);
        s.f.tree.remove_child(s.card, s.input).unwrap();

        assert!(!s.f.matches(s.input, class));
        assert!(s.f.matches(s.card, class));
    }

    #[rstest]
    #[case::hover(":hover")]
    #[case::active(":active")]
    fn a_detached_pointer_node_matches_again_once_attached(#[case] class: &str) {
        let mut s = scene();
        put_on_path(&mut s, class);
        s.f.tree.remove_child(s.card, s.input).unwrap();
        let detached = s.f.matches(s.input, class);
        s.f.tree.insert_before(s.card, s.input, None).unwrap();

        assert!(!detached);
        assert!(s.f.matches(s.input, class));
    }

    #[test]
    fn a_hover_rule_applies_only_while_the_node_is_hovered() {
        let mut s = scene();
        s.f.sheet("input:hover { width: 1px }");
        let before = width(&s.f, s.input);
        put_on_path(&mut s, ":hover");
        let during = width(&s.f, s.input);
        s.f.tree.set_hover_path(&[]);

        assert_eq!(before, None);
        assert_eq!(during, Some(text("1px")));
        assert_eq!(width(&s.f, s.input), None);
    }
}
