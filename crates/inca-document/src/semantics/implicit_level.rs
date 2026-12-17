// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The levels that the structure of the accessibility tree gives, for the entries already built.

use std::collections::HashMap;

use inca_node::tree::NodeId;

use super::accessibility_tree::{AccessibleNode, Content, ElementData};
use super::roles::Role;

type Nodes = HashMap<NodeId, AccessibleNode>;

/// The level of a new member under `parent` whose role is `role` and whose attributes or tag give
/// `own`. `nodes` holds every member before it in tree order.
pub(super) fn implicit_level(
    nodes: &Nodes,
    parent: Option<NodeId>,
    role: Option<Role>,
    own: Option<u32>,
) -> Option<u32> {
    match role {
        Some(Role::Treeitem) => own.or_else(|| {
            // A generic wrapper is not the accessibility parent of the item.
            let parent_of =
                |from| chain(nodes, from).find(|&id| role_of(nodes, id) != Some(Role::Generic));
            let group = parent_of(parent).filter(|&id| role_of(nodes, id) == Some(Role::Group));
            // The treeitem that holds the group comes before one inside an earlier sibling of it.
            let found = group.and_then(|group| {
                parent_of(nodes.get(&group)?.parent)
                    .filter(|&id| role_of(nodes, id) == Some(Role::Treeitem))
                    .or_else(|| previous_treeitem(nodes, group))
            });
            Some(
                found
                    .and_then(|id| level_of(nodes, id))
                    .map_or(1, |n| n + 1),
            )
        }),
        Some(Role::Comment) => own.or_else(|| {
            let outer = chain(nodes, parent).find(|&id| role_of(nodes, id) == Some(Role::Comment));
            Some(
                outer
                    .and_then(|id| level_of(nodes, id))
                    .map_or(1, |n| n + 1),
            )
        }),
        // A row outside a `treegrid` exposes no level.
        Some(Role::Row) => own
            .filter(|_| chain(nodes, parent).any(|id| role_of(nodes, id) == Some(Role::Treegrid))),
        _ => own,
    }
}

/// `from` and its ancestors in the tree.
fn chain(nodes: &Nodes, from: Option<NodeId>) -> impl Iterator<Item = NodeId> {
    std::iter::successors(from, |id| nodes.get(id)?.parent)
}

fn element(nodes: &Nodes, id: NodeId) -> Option<&ElementData> {
    match &nodes.get(&id)?.content {
        Content::Element(element) => Some(element),
        Content::Text(_) => None,
    }
}

fn role_of(nodes: &Nodes, id: NodeId) -> Option<Role> {
    element(nodes, id)?.role
}

fn level_of(nodes: &Nodes, id: NodeId) -> Option<u32> {
    element(nodes, id)?.properties.level
}

/// The first `treeitem` found walking backwards in tree order from `from`, not past the nearest
/// `tree` above it.
fn previous_treeitem(nodes: &Nodes, from: NodeId) -> Option<NodeId> {
    let is_item = |id| role_of(nodes, id) == Some(Role::Treeitem);
    let mut current = from;
    while let Some(parent) = nodes.get(&current)?.parent {
        let siblings = &nodes.get(&parent)?.children;
        let earlier = siblings.iter().take_while(|&&id| id != current);
        // Popping a stack filled in tree order visits each subtree last descendant first. A node
        // stays under its children, so it comes after them.
        let mut stack: Vec<(NodeId, bool)> = earlier.map(|&id| (id, false)).collect();
        while let Some((id, expanded)) = stack.pop() {
            if expanded {
                if is_item(id) {
                    return Some(id);
                }
                continue;
            }
            stack.push((id, true));
            stack.extend(nodes.get(&id)?.children.iter().map(|&child| (child, false)));
        }
        if is_item(parent) {
            return Some(parent);
        }
        if role_of(nodes, parent) == Some(Role::Tree) {
            break;
        }
        current = parent;
    }
    None
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::super::accessibility_tree::Content;
    use crate::tests::page;
    use rstest::rstest;

    /// The level in the tree of the element `t` of `markup`.
    fn level(markup: &str) -> Option<u32> {
        let (document, ids) = page(markup);
        let tree = document.accessibility_tree();
        match &tree.node(ids["t"]).unwrap().content {
            Content::Element(element) => element.properties.level,
            Content::Text(_) => None,
        }
    }

    #[rstest]
    #[case::heading_tag_wins(r#"<h2 id="t" aria-level="5">h</h2>"#, Some(2))]
    #[case::heading_with_an_invalid_level(
        r#"<div id="t" role="heading" aria-level="0"></div>"#,
        None
    )]
    #[case::unsupported_role(r#"<div id="t" aria-level="3"></div>"#, None)]
    #[case::explicit_treeitem(
        r#"<div role="tree"><div id="t" role="treeitem" aria-level="3"></div></div>"#,
        Some(3)
    )]
    #[case::treeitem_with_zero(
        r#"<div role="tree"><div id="t" role="treeitem" aria-level="0"></div></div>"#,
        Some(1)
    )]
    #[case::treeitem_with_a_word(
        r#"<div role="tree"><div id="t" role="treeitem" aria-level="x"></div></div>"#,
        Some(1)
    )]
    #[case::treeitem_in_a_tree(
        r#"<div role="tree"><div id="t" role="treeitem"></div></div>"#,
        Some(1)
    )]
    #[case::group_inside_a_treeitem(
        r#"<div role="tree"><div role="treeitem"><div role="group">
            <div id="t" role="treeitem"></div></div></div></div>"#,
        Some(2)
    )]
    #[case::two_groups_deep(
        r#"<div role="tree"><div role="treeitem"><div role="group"><div role="treeitem">
            <div role="group"><div id="t" role="treeitem"></div></div></div></div></div></div>"#,
        Some(3)
    )]
    #[case::group_after_a_treeitem(
        r#"<div role="tree"><div role="treeitem"></div>
            <div role="group"><div id="t" role="treeitem"></div></div></div>"#,
        Some(2)
    )]
    #[case::wrapper_inside_the_group(
        r#"<div role="tree"><div role="treeitem"><div role="group"><div>
            <div id="t" role="treeitem"></div></div></div></div></div>"#,
        Some(2)
    )]
    #[case::wrapper_inside_a_group_after_a_treeitem(
        r#"<div role="tree"><div role="treeitem"></div>
            <div role="group"><div><div id="t" role="treeitem"></div></div></div></div>"#,
        Some(2)
    )]
    #[case::second_group_of_a_treeitem(
        r#"<div role="tree"><div role="treeitem"><div role="group"><div role="treeitem"></div></div>
            <div role="group"><div id="t" role="treeitem"></div></div></div></div>"#,
        Some(2)
    )]
    #[case::after_an_explicit_level(
        r#"<div role="tree"><div role="treeitem" aria-level="4"><div role="group">
            <div id="t" role="treeitem"></div></div></div></div>"#,
        Some(5)
    )]
    #[case::after_the_last_item_inside_a_sibling(
        r#"<div role="tree"><div><div role="treeitem"></div>
            <div role="treeitem" aria-level="3"></div></div>
            <div role="group"><div id="t" role="treeitem"></div></div></div>"#,
        Some(4)
    )]
    #[case::none_before_it_inside_the_tree(
        r#"<div role="treeitem"></div><div role="tree"><div role="group">
            <div id="t" role="treeitem"></div></div></div>"#,
        Some(1)
    )]
    #[case::comment(r#"<div id="t" role="comment"></div>"#, Some(1))]
    #[case::reply(
        r#"<div role="comment"><div id="t" role="comment"></div></div>"#,
        Some(2)
    )]
    #[case::explicit_comment(r#"<div id="t" role="comment" aria-level="5"></div>"#, Some(5))]
    #[case::reply_to_an_explicit_comment(
        r#"<div role="comment" aria-level="5"><div id="t" role="comment"></div></div>"#,
        Some(6)
    )]
    #[case::row_in_a_treegrid(
        r#"<div role="treegrid"><div id="t" role="row" aria-level="2"></div></div>"#,
        Some(2)
    )]
    #[case::row_in_a_grid(
        r#"<div role="grid"><div id="t" role="row" aria-level="2"></div></div>"#,
        None
    )]
    #[case::row_in_a_table(r#"<table><tr id="t" aria-level="2"><td></td></tr></table>"#, None)]
    #[case::row_without_a_level(
        r#"<div role="treegrid"><div id="t" role="row"></div></div>"#,
        None
    )]
    fn a_level_is_explicit_or_comes_from_the_tree(#[case] markup: &str, #[case] want: Option<u32>) {
        assert_eq!(level(markup), want);
    }
}
