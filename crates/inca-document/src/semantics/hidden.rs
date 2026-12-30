// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether a node is hidden from accessibility, ARIA's "hidden": excluded from the accessibility
//! tree.

use std::iter::successors;

use crate::DocumentState;
use inca_node::tree::{NodeId, VirtualNode, VirtualTree};
use inca_style::{
    MatchFocus, StyleCache, is_display_none_with, is_drawn_kind, is_invisible, is_invisible_with,
};

/// Why a node is left out of the accessibility tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Exclusion {
    Included,
    /// Only the used `visibility` of the node hides it, so a descendant can be visible.
    Invisible,
    /// The node is left out with its subtree.
    Excluded,
}

impl DocumentState {
    /// Whether `node` is excluded from the accessibility tree. It is when the node or an ancestor
    /// is not drawn, has `display: none` or a hiding `hidden` or is `inert`, when the node or an
    /// accessibility ancestor has `aria-hidden="true"`, or when its used `visibility` is `hidden`
    /// or `collapse`. A visible descendant of an invisible node is not hidden. `aria-hidden` hides
    /// nothing on the `html` and `body` elements and on the focused node itself. A text node takes
    /// the used `visibility` of its parent. `false` for an unknown id.
    #[must_use]
    pub fn is_hidden(&self, node: NodeId) -> bool {
        let focused = self.focus.active_node(&self.tree, &self.style);
        self.hidden_for(node, focused)
    }

    /// [`Self::is_hidden`] with the focused node passed in, so a walk over many nodes reads the
    /// focus once.
    pub(crate) fn hidden_for(&self, node: NodeId, focused: Option<NodeId>) -> bool {
        self.exclusion_for(node, focused) != Exclusion::Included
    }

    /// [`Self::hidden_for`], telling an invisible node from an excluded one.
    pub(crate) fn exclusion_for(&self, node: NodeId, focused: Option<NodeId>) -> Exclusion {
        self.exclusion_along(node, focused, |id| self.accessibility_parent(id))
    }

    /// [`Self::exclusion_for`] with the accessibility parent of a node given by `parent`, along
    /// which `aria-hidden` reaches down.
    pub(super) fn exclusion_along(
        &self,
        node: NodeId,
        focused: Option<NodeId>,
        parent: impl Fn(NodeId) -> Option<NodeId>,
    ) -> Exclusion {
        let tree = &self.tree;
        let document = self.document();
        let exempt = [tree.html_element(document), tree.body_element(document)];
        let test_aria = focused != Some(node);
        if hidden_in_chain(tree, &self.style, node, MatchFocus::Drawn)
            || (test_aria
                && successors(Some(node), |&id| parent(id))
                    .any(|id| tree.get(id).is_some_and(aria_hidden) && !exempt.contains(&Some(id))))
        {
            Exclusion::Excluded
        } else if is_invisible(tree, &self.style, node) {
            Exclusion::Invisible
        } else {
            Exclusion::Included
        }
    }
}

/// Whether `node` or an ancestor is not drawn, is `inert` or has `display: none`, or `node`
/// itself is invisible.
pub(crate) fn hidden_from_rendering(
    tree: &VirtualTree,
    style: &StyleCache,
    node: NodeId,
    focus: MatchFocus,
) -> bool {
    hidden_in_chain(tree, style, node, focus) || is_invisible_with(tree, style, node, focus)
}

/// The part of [`hidden_from_rendering`] that hides a whole subtree.
fn hidden_in_chain(
    tree: &VirtualTree,
    style: &StyleCache,
    node: NodeId,
    focus: MatchFocus,
) -> bool {
    not_laid_out_with(tree, style, node, focus)
        || tree.ancestors(node).any(|id| {
            tree.get(id)
                .is_some_and(|element| element.attributes().contains_key("inert"))
        })
}

/// Whether `node` or an ancestor is not of a drawn kind or has `display: none`, so it has no box.
pub(crate) fn not_laid_out(tree: &VirtualTree, style: &StyleCache, node: NodeId) -> bool {
    not_laid_out_with(tree, style, node, MatchFocus::Drawn)
}

/// [`not_laid_out`] with `focus` for the focus pseudo-classes.
fn not_laid_out_with(
    tree: &VirtualTree,
    style: &StyleCache,
    node: NodeId,
    focus: MatchFocus,
) -> bool {
    tree.ancestors(node).any(|id| {
        tree.get(id).is_some_and(|element| !is_drawn_kind(element))
            || is_display_none_with(tree, style, id, focus)
    })
}

/// Whether `element` has `aria-hidden` whose value, without its leading and trailing ASCII
/// whitespace, is `true` ASCII case-insensitively.
fn aria_hidden(element: &VirtualNode) -> bool {
    element
        .attributes()
        .get("aria-hidden")
        .is_some_and(|value| value.text().trim_ascii().eq_ignore_ascii_case("true"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{Exclusion, not_laid_out};
    use crate::tests::{BODY, DOCUMENT_ELEMENT, page};
    use inca_node::tree::NodeId;
    use rstest::rstest;

    #[rstest]
    #[case::inline(r#"<div id="t" style="display: none">x</div>"#)]
    #[case::sheet(r#"<style>.h { display: none }</style><div id="t" class="h">x</div>"#)]
    fn an_element_with_display_none_and_its_text_are_hidden(#[case] markup: &str) {
        let (document, ids) = page(markup);
        let text = document.tree().first_child(ids["t"]).unwrap();

        assert!(document.is_hidden(ids["t"]));
        assert!(document.is_hidden(text));
    }

    #[rstest]
    #[case::hidden(r#"<div id="t" hidden></div>"#, true)]
    #[case::hidden_with_display(r#"<div id="t" hidden style="display: flex"></div>"#, false)]
    #[case::until_found(r#"<div id="t" hidden="until-found"></div>"#, false)]
    fn the_hidden_attribute_hides_unless_display_is_set_or_until_found(
        #[case] markup: &str,
        #[case] hidden: bool,
    ) {
        let (document, ids) = page(markup);

        assert_eq!(document.is_hidden(ids["t"]), hidden);
    }

    #[rstest]
    #[case::display_none(r#"<div id="t" style="display: none"></div>"#, true)]
    #[case::display_none_above(r#"<div style="display: none"><p id="t"></p></div>"#, true)]
    #[case::under_a_kind_not_drawn(r#"<style id="t"></style>"#, true)]
    #[case::inert_above(r#"<div inert><p id="t"></p></div>"#, false)]
    #[case::invisible(r#"<div id="t" style="visibility: hidden"></div>"#, false)]
    fn an_element_without_a_box_is_not_laid_out(#[case] markup: &str, #[case] want: bool) {
        let (document, ids) = page(markup);

        assert_eq!(
            not_laid_out(document.tree(), document.style(), ids["t"]),
            want
        );
        assert!(document.is_hidden(ids["t"]));
    }

    #[test]
    fn an_element_under_an_inert_ancestor_is_hidden() {
        let (document, ids) = page(r#"<div inert><span id="t"></span></div>"#);

        assert!(document.is_hidden(ids["t"]));
    }

    #[test]
    fn aria_hidden_false_below_a_true_does_not_unhide_it() {
        let (document, ids) =
            page(r#"<div aria-hidden="true"><span id="undo" aria-hidden="false"></span></div>"#);

        assert!(document.is_hidden(ids["undo"]));
    }

    #[rstest]
    #[case::upper_case("TRUE")]
    #[case::leading_space(" true")]
    #[case::trailing_space("true ")]
    fn aria_hidden_true_is_read_ascii_case_insensitively_and_trimmed(#[case] value: &str) {
        let (document, ids) = page(&format!(r#"<div id="t" aria-hidden="{value}"></div>"#));

        assert!(document.is_hidden(ids["t"]));
    }

    #[test]
    fn the_focused_node_under_aria_hidden_is_not_hidden() {
        let (mut document, ids) =
            page(r#"<div aria-hidden="true"><button id="t">x</button></div>"#);
        document.request_focus(ids["t"], false);

        assert!(!document.is_hidden(ids["t"]));
    }

    #[rstest]
    #[case::child("child")]
    #[case::sibling("sibling")]
    fn the_focused_exception_covers_the_focused_node_alone(#[case] node: &str) {
        let (mut document, ids) = page(concat!(
            r#"<div aria-hidden="true"><button id="t"><span id="child"></span></button>"#,
            r#"<button id="sibling"></button></div>"#,
        ));
        document.request_focus(ids["t"], false);

        assert!(document.is_hidden(ids[node]));
    }

    #[rstest]
    #[case::html(DOCUMENT_ELEMENT)]
    #[case::body(BODY)]
    fn aria_hidden_on_html_and_body_hides_nothing(#[case] exempt: NodeId) {
        let (mut document, ids) = page(r#"<div id="t"></div>"#);
        document
            .set_attribute(exempt, "aria-hidden", "true")
            .unwrap();

        assert!(!document.is_hidden(exempt));
        assert!(!document.is_hidden(ids["t"]));
    }

    #[rstest]
    #[case::style(r#"<style id="t"></style>"#)]
    #[case::template(r#"<template id="t"></template>"#)]
    fn an_element_that_is_not_drawn_is_hidden(#[case] markup: &str) {
        let (document, ids) = page(markup);

        assert!(document.is_hidden(ids["t"]));
    }

    #[test]
    fn head_is_hidden() {
        let (document, _) = page("");
        let head = document.tree().head_element(document.document()).unwrap();

        assert!(document.is_hidden(head));
    }

    #[rstest]
    #[case::invisible_element("a", true)]
    #[case::visible_descendant("b", false)]
    fn an_invisible_node_and_its_text_are_hidden(#[case] node: &str, #[case] hidden: bool) {
        let (document, ids) = page(concat!(
            r#"<div id="a" style="visibility: hidden">x"#,
            r#"<div id="b" style="visibility: visible">y</div></div>"#,
        ));
        let text = document.tree().first_child(ids[node]).unwrap();

        assert_eq!(document.is_hidden(ids[node]), hidden);
        assert_eq!(document.is_hidden(text), hidden);
    }

    #[rstest]
    #[case::own_visibility(
        r#"<div id="t" style="visibility: hidden"></div>"#,
        Exclusion::Invisible
    )]
    #[case::inert_and_invisible(
        r#"<div id="t" inert style="visibility: hidden"></div>"#,
        Exclusion::Excluded
    )]
    #[case::display_none_above(
        r#"<div style="display: none"><div id="t" style="visibility: visible"></div></div>"#,
        Exclusion::Excluded
    )]
    #[case::inert_above(
        r#"<div inert><div id="t" style="visibility: visible"></div></div>"#,
        Exclusion::Excluded
    )]
    #[case::aria_hidden_above(
        r#"<div aria-hidden="true"><div id="t" style="visibility: visible"></div></div>"#,
        Exclusion::Excluded
    )]
    fn only_a_node_that_visibility_alone_hides_is_invisible(
        #[case] markup: &str,
        #[case] want: Exclusion,
    ) {
        let (document, ids) = page(markup);

        assert_eq!(document.exclusion_for(ids["t"], None), want);
    }

    #[test]
    fn an_unknown_id_is_not_hidden() {
        let (document, _) = page("");

        assert!(!document.is_hidden(9999));
    }
}
