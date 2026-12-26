// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The focus re-check: the nodes whose focusability a change may have altered, and the tab index
//! that decides whether a node can take focus.

use inca_node::form::{is_actually_disabled, radio_key};
use inca_node::{NodeId, VirtualNode, VirtualTree};
use inca_style::{MatchFocus, StyleCache};

use super::FocusModel;
use crate::TabIndex;
use crate::semantics::{hidden_from_rendering, takes_focus_by_default};

impl FocusModel {
    /// Queues the focus re-check the change of the attribute `key` of `node_id` needs. A rule can
    /// select on any attribute, so every write queues the subtree of the parent of `node_id`, or of
    /// `node_id` when it has none. A change of `name`, `type`, `id` or `form` that moves a radio
    /// button, and any write of `name`, also drops it as the one its group remembers as focused
    /// last.
    pub fn mark_attribute_dirty(&mut self, tree: &VirtualTree, node_id: NodeId, key: &str) {
        match key {
            "tabindex" | "href" | "xlink:href" => self.mark_tab_dirty(node_id),
            "type" => {
                self.mark_tab_dirty(node_id);
                if radio_key(tree, node_id).is_none() {
                    self.drop_radio_member(node_id);
                }
            }
            "name" => self.drop_radio_member(node_id),
            "id" | "form" => self.recheck_radio_owners(tree),
            _ => {}
        }
        // The parent, so that a sibling combinator is followed too.
        let parent = tree.get(node_id).and_then(VirtualNode::parent);
        self.subtree_roots.insert(parent.unwrap_or(node_id));
    }

    /// Whether `node_id` can hold focus once this frame's tab check has run.
    /// A node in `tab_dirty` or under a queued root, and every node while the check is stale,
    /// holds it when it has a tab index with `focus`. Any other node holds it when it has a
    /// handle.
    pub(super) fn focusable_after_frame(
        &self,
        tree: &VirtualTree,
        cache: &StyleCache,
        node_id: NodeId,
        focus: MatchFocus,
    ) -> bool {
        if self.tab_dirty.contains(&node_id)
            || self.under_root(tree, node_id)
            || self.check_is_stale(tree, cache)
        {
            Self::tab_index_of(tree, cache, node_id, focus).is_some()
        } else {
            self.tracked.contains(&node_id)
        }
    }

    /// Records that `node_id`'s `tabindex` may have changed. The next
    /// [`Self::plan_frame`] re-reads it.
    pub fn mark_tab_dirty(&mut self, node_id: NodeId) {
        self.tab_dirty.insert(node_id);
    }

    /// Takes the nodes marked by [`Self::mark_tab_dirty`] and its subtree form.
    #[cfg(any(test, feature = "test-support"))]
    pub fn take_tab_dirty(&mut self) -> std::collections::HashSet<NodeId> {
        std::mem::take(&mut self.tab_dirty)
    }

    /// Like [`Self::mark_tab_dirty`] for `node_id` and its descendants that
    /// have, or could take, a handle. A queued root and a stale check end here.
    pub fn mark_subtree_dirty(&mut self, tree: &VirtualTree, node_id: NodeId) {
        let mut stack = vec![node_id];
        while let Some(id) = stack.pop() {
            let Some(node) = tree.get(id) else { continue };
            if self.tracked.contains(&id)
                || takes_focus_by_default(tree, id, node)
                || node.attributes().contains_key("tabindex")
            {
                self.tab_dirty.insert(id);
            }
            stack.extend(node.children());
        }
    }

    /// The `tabindex` of `node_id`. A node not connected to the tree's document, a text node, a
    /// node that has an ancestor (or itself) that is not drawn or has `display: none`, `inert` or
    /// a hiding `hidden`, an invisible node, and an actually disabled element have none. A node of
    /// a kind that takes focus by default whose `tabindex` is missing or unparsable has 0. The
    /// rules match the focus pseudo-classes against `focus`.
    pub(super) fn tab_index_of(
        tree: &VirtualTree,
        cache: &StyleCache,
        node_id: NodeId,
        focus: MatchFocus,
    ) -> Option<i32> {
        let node = tree.get(node_id)?;
        if !tree.is_connected(node_id)
            || !node.is_element()
            || hidden_from_rendering(tree, cache, node_id, focus)
            || is_actually_disabled(tree, node_id)
        {
            return None;
        }
        let by_default = takes_focus_by_default(tree, node_id, node);
        tree.explicit_tab_index(node_id).or(by_default.then_some(0))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::{BODY, rooted_tree, tree_with};
    use inca_node::AttributeValue;
    use inca_style::{remove_style, set_style};
    use rstest::rstest;
    use std::collections::HashSet;

    #[test]
    fn a_tab_dirty_node_is_focusable_only_with_a_tab_index() {
        let (mut tree, focusable) = tree_with("div", Some(AttributeValue::from("0")));
        let plain = tree.create_node("div").unwrap();
        let mut registry = FocusModel::default();
        registry.mark_tab_dirty(focusable);
        registry.mark_tab_dirty(plain);
        registry.request_focus(plain, true);
        assert_eq!(registry.active_node(&tree, &StyleCache::new()), None);
        registry.request_focus(focusable, true);
        assert_eq!(
            registry.active_node(&tree, &StyleCache::new()),
            Some(focusable)
        );
    }

    #[test]
    fn a_tab_dirty_node_that_loses_its_tab_index_drops_out_of_active() {
        let (mut tree, id) = tree_with("div", Some(AttributeValue::from("0")));
        let mut registry = FocusModel::default();
        registry.mark_tab_dirty(id);
        registry.observed = Some(id);
        assert_eq!(registry.active_node(&tree, &StyleCache::new()), Some(id));
        tree.remove_attribute(id, "tabindex").unwrap();
        assert_eq!(registry.active_node(&tree, &StyleCache::new()), None);
    }

    #[rstest::rstest]
    #[case::tabindex("tabindex", true)]
    #[case::disabled("disabled", false)]
    #[case::href("href", true)]
    #[case::xlink_href("xlink:href", true)]
    #[case::type_("type", true)]
    #[case::hidden("hidden", false)]
    #[case::inert("inert", false)]
    #[case::style("style", false)]
    #[case::class("class", false)]
    #[case::other("label", false)]
    fn an_attribute_change_queues_a_recheck_of_the_subtree(
        #[case] key: &str,
        #[case] node_queued: bool,
    ) {
        let (mut tree, id) = tree_with("div", None);
        let child = tree.create_node("button").unwrap();
        tree.append_child(id, child).unwrap();
        let mut registry = FocusModel::default();

        registry.mark_attribute_dirty(&tree, id, key);
        registry.expand_roots(&tree);

        let queued = registry.take_tab_dirty();
        assert_eq!(queued.contains(&id), node_queued);
        assert!(queued.contains(&child));
    }

    #[rstest::rstest]
    #[case::class("class")]
    #[case::id("id")]
    #[case::type_("type")]
    #[case::name("name")]
    #[case::tabindex("tabindex")]
    fn an_attribute_change_queues_a_recheck_of_a_sibling(#[case] key: &str) {
        let (mut tree, parent) = tree_with("div", None);
        let written = tree.create_node("div").unwrap();
        let sibling = tree.create_node("button").unwrap();
        tree.append_child(parent, written).unwrap();
        tree.append_child(parent, sibling).unwrap();
        let mut registry = FocusModel::default();

        registry.mark_attribute_dirty(&tree, written, key);
        registry.expand_roots(&tree);

        assert!(registry.take_tab_dirty().contains(&sibling));
    }

    #[test]
    fn a_write_with_no_focusable_node_around_it_queues_no_node() {
        let (mut tree, parent) = tree_with("div", None);
        let written = tree.create_node("div").unwrap();
        tree.append_child(parent, written).unwrap();
        let mut registry = FocusModel::default();

        registry.mark_attribute_dirty(&tree, written, "class");
        registry.expand_roots(&tree);

        assert!(registry.take_tab_dirty().is_empty());
    }

    /// A rooted tree with one `button`, disabled when `disabled`.
    fn rooted_button(disabled: bool) -> (VirtualTree, NodeId) {
        let (mut tree, _) = rooted_tree(0);
        let id = tree.create_node("button").unwrap();
        tree.append_child(BODY, id).unwrap();
        if disabled {
            tree.set_attribute(id, "disabled", true).unwrap();
        }
        (tree, id)
    }

    #[test]
    fn a_button_under_a_template_has_no_tab_index() {
        let (mut tree, button) = rooted_button(false);
        let template = tree.create_node("template").unwrap();
        tree.append_child(BODY, template).unwrap();
        tree.append_child(template, button).unwrap();

        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), button, MatchFocus::Drawn),
            None
        );
    }

    #[test]
    fn a_button_under_a_style_element_has_no_tab_index() {
        let (mut tree, button) = rooted_button(false);
        let style = tree.create_node("style").unwrap();
        tree.append_child(BODY, style).unwrap();
        tree.append_child(style, button).unwrap();

        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), button, MatchFocus::Drawn),
            None
        );
    }

    /// A rooted tree with a `head` under `body` and a `tag` node in it, inside a `div` when
    /// `wrapped`, with `tabindex` when given.
    fn node_in_head(tag: &str, wrapped: bool, tabindex: Option<&str>) -> (VirtualTree, NodeId) {
        let (mut tree, _) = rooted_tree(0);
        let head = tree.create_node("head").unwrap();
        tree.append_child(BODY, head).unwrap();
        let mut parent = head;
        if wrapped {
            parent = tree.create_node("div").unwrap();
            tree.append_child(head, parent).unwrap();
        }
        let id = tree.create_node(tag).unwrap();
        tree.append_child(parent, id).unwrap();
        if let Some(value) = tabindex {
            tree.set_attribute(id, "tabindex", value).unwrap();
        }
        (tree, id)
    }

    #[rstest]
    #[case::button("button", false, None)]
    #[case::tabindex_div_in_a_div("div", true, Some("0"))]
    fn a_node_in_head_has_no_tab_index(
        #[case] tag: &str,
        #[case] wrapped: bool,
        #[case] tabindex: Option<&str>,
    ) {
        let (tree, id) = node_in_head(tag, wrapped, tabindex);
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            None
        );
    }

    #[test]
    fn a_focus_request_on_a_button_in_head_leaves_the_focus_where_it_was() {
        let (mut tree, button) = node_in_head("button", false, None);
        let other = tree.create_node("div").unwrap();
        tree.append_child(BODY, other).unwrap();
        tree.set_attribute(other, "tabindex", "0").unwrap();
        let mut registry = FocusModel::default();
        registry.mark_tab_dirty(other);
        registry.mark_tab_dirty(button);
        registry.observed = Some(other);

        registry.request_focus(button, true);

        assert_eq!(registry.active_node(&tree, &StyleCache::new()), Some(other));
    }

    #[test]
    fn a_text_node_and_a_display_none_node_have_no_tab_index() {
        let (tree, id) = tree_with("#text", Some(AttributeValue::from("0")));
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            None
        );
        let (mut tree, id) = tree_with("div", Some(AttributeValue::from("0")));
        set_style(&mut tree, id, "display", "none").unwrap();
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            None
        );
        set_style(&mut tree, id, "display", "flex").unwrap();
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            Some(0)
        );
    }

    #[test]
    fn a_comment_with_a_tabindex_has_no_tab_index() {
        let (tree, id) = tree_with("#comment", Some(AttributeValue::from("0")));
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            None
        );
    }

    #[test]
    fn a_display_none_in_capitals_leaves_no_tab_index() {
        let (mut tree, id) = tree_with("div", Some(AttributeValue::from("0")));
        set_style(&mut tree, id, "display", "NONE").unwrap();
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            None
        );
    }

    #[rstest]
    #[case::display("display")]
    #[case::hidden("hidden")]
    #[case::inert("inert")]
    fn a_node_under_display_none_hidden_or_inert_has_no_tab_index(#[case] hide: &str) {
        let mut mismatches = Vec::new();
        let (mut tree, child) = tree_with("div", Some(AttributeValue::from("0")));
        let parent = tree.create_node("div").unwrap();
        tree.append_child(parent, child).unwrap();
        for (target, name) in [(child, "self"), (parent, "ancestor")] {
            if hide == "display" {
                set_style(&mut tree, target, "display", "none").unwrap();
            } else {
                tree.set_attribute(target, hide, true).unwrap();
            }
            if FocusModel::tab_index_of(&tree, &StyleCache::new(), child, MatchFocus::Drawn)
                .is_some()
            {
                mismatches.push(format!("{hide} on {name} keeps the tab index"));
            }
            if hide == "display" {
                remove_style(&mut tree, target, "display").unwrap();
            } else {
                tree.remove_attribute(target, hide).unwrap();
            }
            if FocusModel::tab_index_of(&tree, &StyleCache::new(), child, MatchFocus::Drawn)
                != Some(0)
            {
                mismatches.push(format!("removing {hide} on {name} loses the tab index"));
            }
        }
        assert!(mismatches.is_empty(), "{mismatches:#?}");
    }

    /// A `<style>` element under `body` with a rule that hides `.h`.
    fn hide_class_h(tree: &mut VirtualTree) {
        let style = tree.create_node("style").unwrap();
        tree.append_child(BODY, style).unwrap();
        let css = tree.create_node("#text").unwrap();
        tree.set_data(css, ".h { display: none }").unwrap();
        tree.append_child(style, css).unwrap();
    }

    #[test]
    fn a_node_under_a_rule_display_none_has_no_tab_index() {
        let (mut tree, _) = rooted_tree(0);
        hide_class_h(&mut tree);
        let parent = tree.create_node("div").unwrap();
        tree.append_child(BODY, parent).unwrap();
        tree.set_attribute(parent, "class", "h").unwrap();
        let child = tree.create_node("div").unwrap();
        tree.append_child(parent, child).unwrap();
        tree.set_attribute(child, "tabindex", "0").unwrap();

        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), child, MatchFocus::Drawn),
            None
        );
    }

    #[test]
    fn a_node_with_a_rule_display_none_has_no_tab_index() {
        let (mut tree, _) = rooted_tree(0);
        hide_class_h(&mut tree);
        let node = tree.create_node("div").unwrap();
        tree.append_child(BODY, node).unwrap();
        tree.set_attribute(node, "class", "h").unwrap();
        tree.set_attribute(node, "tabindex", "0").unwrap();

        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), node, MatchFocus::Drawn),
            None
        );
    }

    #[test]
    fn hidden_with_an_own_display_or_until_found_keeps_the_tab_index() {
        let (mut tree, id) = tree_with("div", Some(AttributeValue::from("0")));
        tree.set_attribute(id, "hidden", "").unwrap();
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            None
        );
        set_style(&mut tree, id, "display", "flex").unwrap();
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            Some(0)
        );
        remove_style(&mut tree, id, "display").unwrap();
        tree.set_attribute(id, "hidden", "until-found").unwrap();
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            Some(0)
        );
    }

    #[rstest]
    #[case::own("button", None, "hidden", None)]
    #[case::own_tabindex_div("div", None, "hidden", None)]
    #[case::visible_below_invisible("button", Some("hidden"), "visible", Some(0))]
    fn an_invisible_node_has_no_tab_index(
        #[case] tag: &str,
        #[case] above: Option<&str>,
        #[case] own: &str,
        #[case] want: Option<i32>,
    ) {
        let (mut tree, _) = rooted_tree(0);
        let node = tree.create_node(tag).unwrap();
        tree.append_child(BODY, node).unwrap();
        tree.set_attribute(node, "tabindex", "0").unwrap();
        if let Some(value) = above {
            set_style(&mut tree, BODY, "visibility", value).unwrap();
        }
        set_style(&mut tree, node, "visibility", own).unwrap();

        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), node, MatchFocus::Drawn),
            want
        );
    }

    const SVG: &str = "http://www.w3.org/2000/svg";

    #[rstest]
    #[case::button("button")]
    #[case::input("input")]
    fn an_svg_control_has_no_default_tab_index(#[case] tag: &str) {
        let (mut tree, _) = rooted_tree(0);
        let id = tree.create_element_ns(Some(SVG), None, tag).unwrap();
        tree.append_child(BODY, id).unwrap();
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            None,
            "{tag}"
        );
    }

    #[test]
    fn an_svg_template_ancestor_leaves_the_tab_index_of_its_subtree() {
        let (mut tree, button) = rooted_button(false);
        let template = tree.create_element_ns(Some(SVG), None, "template").unwrap();
        tree.append_child(BODY, template).unwrap();
        tree.append_child(template, button).unwrap();
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), button, MatchFocus::Drawn),
            Some(0)
        );
    }

    #[rstest]
    #[case::absent(None, Some(0))]
    #[case::positive(Some(AttributeValue::from("3")), Some(3))]
    #[case::negative(Some(AttributeValue::from("-1")), Some(-1))]
    #[case::not_a_number(Some(AttributeValue::from("abc")), Some(0))]
    #[case::boolean(Some(AttributeValue::Bool(true)), Some(0))]
    fn a_button_has_tab_index_0_unless_told_otherwise(
        #[case] value: Option<AttributeValue>,
        #[case] want: Option<i32>,
    ) {
        let (tree, id) = tree_with("button", value.clone());
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            want,
            "{value:?}"
        );
    }

    #[rstest]
    #[case::text(None, Some(0))]
    #[case::hidden(Some("hidden"), None)]
    fn an_input_without_a_tabindex_has_tab_index_0_unless_hidden(
        #[case] kind: Option<&str>,
        #[case] want: Option<i32>,
    ) {
        let (mut tree, id) = tree_with("input", None);
        if let Some(kind) = kind {
            tree.set_attribute(id, "type", kind).unwrap();
        }
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            want
        );
    }

    #[test]
    fn a_control_in_a_disabled_fieldset_has_no_tab_index() {
        let (mut tree, _) = rooted_tree(0);
        let fieldset = tree.create_node("fieldset").unwrap();
        let button = tree.create_node("button").unwrap();
        tree.append_child(BODY, fieldset).unwrap();
        tree.append_child(fieldset, button).unwrap();
        tree.set_attribute(fieldset, "disabled", true).unwrap();
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), button, MatchFocus::Drawn),
            None
        );
    }

    fn option_in_select(tree: &mut VirtualTree) -> (NodeId, NodeId) {
        let outer = tree.create_node("select").unwrap();
        let inner = tree.create_node("option").unwrap();
        tree.append_child(BODY, outer).unwrap();
        tree.append_child(outer, inner).unwrap();
        tree.set_attribute(inner, "tabindex", "0").unwrap();
        (outer, inner)
    }

    #[test]
    fn an_option_of_a_disabled_select_has_no_tab_index() {
        let (mut tree, _) = rooted_tree(0);
        let (outer, inner) = option_in_select(&mut tree);
        tree.set_attribute(outer, "disabled", true).unwrap();

        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), inner, MatchFocus::Drawn),
            None
        );
    }

    #[test]
    fn an_option_of_an_enabled_select_keeps_its_tab_index() {
        let (mut tree, _) = rooted_tree(0);
        let (_, inner) = option_in_select(&mut tree);

        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), inner, MatchFocus::Drawn),
            Some(0)
        );
    }

    #[rstest]
    #[case::button("button", None)]
    #[case::input("input", None)]
    #[case::select("select", None)]
    #[case::fieldset("fieldset", None)]
    #[case::div("div", Some(2))]
    fn a_disabled_attribute_drops_the_tab_index_of_a_form_element_only(
        #[case] tag: &str,
        #[case] want: Option<i32>,
    ) {
        let (mut tree, id) = tree_with(tag, Some(AttributeValue::from("2")));
        tree.set_attribute(id, "disabled", true).unwrap();
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            want,
            "{tag}"
        );
        tree.remove_attribute(id, "disabled").unwrap();
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), id, MatchFocus::Drawn),
            Some(2),
            "{tag}"
        );
    }

    #[test]
    fn tab_index_of_reads_the_default_focusability_of_the_kind() {
        let (mut tree, _) = rooted_tree(0);
        let with_href = tree.create_node("a").unwrap();
        let without = tree.create_node("a").unwrap();
        tree.append_child(BODY, with_href).unwrap();
        tree.append_child(BODY, without).unwrap();
        tree.set_attribute(with_href, "href", "u").unwrap();
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), with_href, MatchFocus::Drawn),
            Some(0)
        );
        assert_eq!(
            FocusModel::tab_index_of(&tree, &StyleCache::new(), without, MatchFocus::Drawn),
            None
        );
    }

    #[test]
    fn mark_subtree_dirty_queues_nodes_that_can_hold_focus() {
        let (mut tree, focusable) = tree_with("div", Some(AttributeValue::from("0")));
        let parent = tree.create_node("div").unwrap();
        let plain = tree.create_node("div").unwrap();
        let button = tree.create_node("button").unwrap();
        let input = tree.create_node("input").unwrap();
        let held = tree.create_node("div").unwrap();
        for child in [focusable, plain, button, input, held] {
            tree.append_child(parent, child).unwrap();
        }
        let mut registry = FocusModel::default();
        registry.tracked.insert(held);
        registry.mark_subtree_dirty(&tree, parent);
        assert_eq!(
            registry.tab_dirty,
            HashSet::from([focusable, button, input, held])
        );
    }
}
