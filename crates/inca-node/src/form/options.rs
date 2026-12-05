// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The options of a `select` and the ones it has selected.

use crate::tree::{NodeId, VirtualNode, VirtualTree};

/// The options of the `select` `id` in tree order. An option inside a `select`, `hr`, `option`,
/// `datalist` or nested `optgroup` is not one of them.
#[must_use]
pub fn options(tree: &VirtualTree, id: NodeId) -> Vec<NodeId> {
    let mut list = Vec::new();
    collect(tree, id, false, &mut list);
    list
}

fn collect(tree: &VirtualTree, id: NodeId, in_optgroup: bool, list: &mut Vec<NodeId>) {
    for &child in tree.get(id).map_or(&[][..], VirtualNode::children) {
        let Some(node) = tree.get(child) else {
            continue;
        };
        if node.is_html("option") {
            list.push(child);
        }
        let optgroup = node.is_html("optgroup");
        let skipped = ["select", "hr", "option", "datalist"]
            .into_iter()
            .any(|name| node.is_html(name))
            || (optgroup && in_optgroup);
        if !skipped {
            collect(tree, child, in_optgroup || optgroup, list);
        }
    }
}

/// The selected options of the `select` `id`. With `multiple`, every option with `selected`.
/// Otherwise the last option with `selected`, else the first enabled option when
/// `displayed_alone` (a display size of 1), else none.
#[must_use]
pub fn selected_options(tree: &VirtualTree, id: NodeId, displayed_alone: bool) -> Vec<NodeId> {
    let Some(select) = tree.get(id) else {
        return Vec::new();
    };
    let list = options(tree, id);
    let has = |option: NodeId, name| {
        tree.get(option)
            .is_some_and(|node| node.attributes().contains_key(name))
    };
    let disabled = |option: NodeId| {
        has(option, "disabled")
            || tree
                .ancestors(option)
                .skip(1)
                .find_map(|ancestor| {
                    let node = tree.get(ancestor)?;
                    (node.is_html("select") || node.is_html("optgroup"))
                        .then(|| node.is_html("optgroup") && has(ancestor, "disabled"))
                })
                .unwrap_or(false)
    };
    let mut selected = list.iter().filter(|&&option| has(option, "selected"));
    if select.attributes().contains_key("multiple") {
        selected.copied().collect()
    } else {
        selected
            .next_back()
            .or_else(|| {
                list.iter()
                    .find(|&&option| !disabled(option))
                    .filter(|_| displayed_alone)
            })
            .into_iter()
            .copied()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{options, selected_options};
    use crate::tests::{Fixture, children, parsed};
    use rstest::rstest;

    /// The `value` of each id, joined by spaces.
    fn values(
        markup: &str,
        pick: impl Fn(&crate::tree::VirtualTree, crate::tree::NodeId) -> Vec<crate::tree::NodeId>,
    ) -> String {
        let (tree, html) = parsed(Some("div"), markup);
        let select = children(&tree, html.fragment)[0];
        pick(&tree, select)
            .into_iter()
            .map(|id| tree.get(id).unwrap().attributes()["value"].text())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[rstest]
    #[case::in_tree_order("<select><option value=a><option value=b></select>", "a b")]
    #[case::in_an_optgroup(
        "<select><option value=a><optgroup><option value=b></optgroup></select>",
        "a b"
    )]
    #[case::not_in_a_datalist(
        "<select><datalist><option value=a></datalist><option value=b></select>",
        "b"
    )]
    fn the_options_of_a_select_are_listed(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(values(markup, options), want);
    }

    #[rstest]
    #[case::multiple(
        "<select multiple><option value=a selected><option value=b><option value=c selected></select>",
        "a c"
    )]
    #[case::last_selected(
        "<select><option value=a selected><option value=b selected></select>",
        "b"
    )]
    #[case::first_enabled_when_displayed_alone(
        "<select><option value=a disabled><option value=b></select>",
        "b"
    )]
    #[case::first_enabled_outside_a_disabled_optgroup(
        "<select><optgroup disabled><option value=a></optgroup><option value=b></select>",
        "b"
    )]
    #[case::first_enabled_in_a_disabled_select("<select disabled><option value=a></select>", "a")]
    fn the_selected_options_follow_the_selectedness_rules(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(
            values(markup, |tree, id| selected_options(tree, id, true)),
            want
        );
    }

    #[test]
    fn no_option_is_selected_when_not_displayed_alone_and_none_has_selected() {
        let markup = "<select size=4><option value=a></select>";

        assert_eq!(
            values(markup, |tree, id| selected_options(tree, id, false)),
            ""
        );
    }

    #[test]
    fn an_option_in_a_nested_optgroup_is_not_listed() {
        let mut fixture = Fixture::new();
        let select = fixture.add(fixture.root, "select", "s");
        let outer = fixture.add(select, "optgroup", "o");
        let inner = fixture.add(outer, "optgroup", "i");
        fixture.add(inner, "option", "x");
        let kept = fixture.add(outer, "option", "y");

        assert_eq!(options(&fixture.tree, select), [kept]);
    }
}
