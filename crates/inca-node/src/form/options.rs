// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The options of a `select` and the ones it has selected.

use std::collections::HashSet;
use std::rc::Rc;

use super::kind::input_kind;
use crate::tree::{NodeId, VirtualNode, VirtualTree, parse_wide_integer};

/// The options of the `select` `id` in tree order. An option inside a `select`, `hr`, `option`,
/// `datalist` or nested `optgroup` is not one of them.
#[must_use]
pub fn options(tree: &VirtualTree, id: NodeId) -> Vec<NodeId> {
    let mut list = Vec::new();
    collect(tree, id, false, &mut list);
    list
}

/// Whether an option below `node` is not an option of the `select` above it: `node` is a
/// `select`, `hr`, `option` or `datalist`.
fn hides_options(node: &VirtualNode) -> bool {
    ["select", "hr", "option", "datalist"]
        .into_iter()
        .any(|name| node.is_html(name))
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
        let skipped = hides_options(node) || (optgroup && in_optgroup);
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

/// The display size of a `select`: its `size` parsed as a non-negative integer, else 4 with
/// `multiple` and 1 without.
#[must_use]
pub fn display_size(select: &VirtualNode) -> i64 {
    select
        .attributes()
        .get("size")
        .and_then(|size| parse_wide_integer(&size.text()))
        .filter(|&size| size >= 0)
        .unwrap_or(if select.attributes().contains_key("multiple") {
            4
        } else {
            1
        })
}

/// Whether `select` shows one option: it has no `multiple` and its display size is 1.
pub(super) fn displayed_alone(select: &VirtualNode) -> bool {
    !select.attributes().contains_key("multiple") && display_size(select) == 1
}

/// Whether the `option` `id` is selected. Inside a `select` that is its selectedness by the
/// rules of [`selected_options`], else the presence of `selected`.
#[must_use]
pub fn is_selected(tree: &VirtualTree, id: NodeId) -> bool {
    let has_selected = || {
        tree.get(id).is_some_and(|node| {
            node.is_html("option") && node.attributes().contains_key("selected")
        })
    };
    owning_select(tree, id).map_or_else(has_selected, |select| {
        selected_set(tree, select).contains(&id)
    })
}

/// The `select` whose options include the `option` `id`: the nearest `select` above it, when no
/// `hr`, `option`, `datalist` or second `optgroup` lies between them.
fn owning_select(tree: &VirtualTree, id: NodeId) -> Option<NodeId> {
    if !tree.get(id).is_some_and(|node| node.is_html("option")) {
        return None;
    }
    let mut in_optgroup = false;
    for ancestor in tree.ancestors(id).skip(1) {
        let node = tree.get(ancestor)?;
        if node.is_html("select") {
            return Some(ancestor);
        }
        if hides_options(node)
            || (node.is_html("optgroup") && std::mem::replace(&mut in_optgroup, true))
        {
            return None;
        }
    }
    None
}

/// The selected options of the `select` `id`, shared by its options until the tree changes.
fn selected_set(tree: &VirtualTree, id: NodeId) -> Rc<HashSet<NodeId>> {
    {
        let mut memo = tree.validity.borrow_mut();
        memo.sync(tree.generation());
        if let Some(set) = memo.selected.get(&id) {
            return Rc::clone(set);
        }
    }
    let alone = tree.get(id).is_some_and(displayed_alone);
    let set: Rc<HashSet<NodeId>> = Rc::new(selected_options(tree, id, alone).into_iter().collect());
    tree.validity
        .borrow_mut()
        .selected
        .insert(id, Rc::clone(&set));
    set
}

/// Whether `id` is checked: an `input` in the Checkbox or Radio state with `checked`, or a selected
/// `option`.
#[must_use]
pub fn is_checked(tree: &VirtualTree, id: NodeId) -> bool {
    let Some(node) = tree.get(id) else {
        return false;
    };
    if node.is_html("option") {
        return is_selected(tree, id);
    }
    node.is_html("input")
        && input_kind(node).checkedness_applies()
        && node.attributes().contains_key("checked")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{display_size, is_checked, is_selected, options, selected_options};
    use crate::tests::{Fixture, children, page, parsed};
    use rstest::rstest;

    #[rstest]
    #[case::default("<select></select>", 1)]
    #[case::size("<select size=3></select>", 3)]
    #[case::size_zero("<select size=0></select>", 0)]
    #[case::invalid_size("<select size=x></select>", 1)]
    #[case::multiple("<select multiple></select>", 4)]
    #[case::multiple_with_an_invalid_size("<select multiple size=x></select>", 4)]
    #[case::multiple_with_a_size("<select multiple size=1></select>", 1)]
    fn the_display_size_of_a_select_is_its_size_else_its_default(
        #[case] markup: &str,
        #[case] want: i64,
    ) {
        let (tree, html) = parsed(Some("div"), markup);
        let select = children(&tree, html.fragment)[0];

        assert_eq!(display_size(tree.get(select).unwrap()), want);
    }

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

    /// Whether the element with `id="x"` of `markup` is checked.
    fn checked(markup: &str) -> bool {
        let page = page(markup);

        is_checked(&page.tree, page.id("x"))
    }

    #[rstest]
    #[case::checkbox("<input id=x type=checkbox checked>", true)]
    #[case::radio("<input id=x type=radio checked>", true)]
    #[case::type_in_any_case("<input id=x type=CheckBox checked>", true)]
    #[case::unchecked_checkbox("<input id=x type=checkbox>", false)]
    #[case::text_input("<input id=x checked>", false)]
    #[case::selected_option_outside_a_select("<option id=x selected>", true)]
    #[case::option_without_selected_outside_a_select("<option id=x>", false)]
    #[case::selected_option("<select><option><option id=x selected></select>", true)]
    #[case::option_overridden_by_a_later_selected(
        "<select><option id=x selected><option selected></select>",
        false
    )]
    #[case::first_option_of_a_select_displayed_alone(
        "<select><option id=x><option></select>",
        true
    )]
    #[case::disabled_first_option_is_skipped(
        "<select><option id=x disabled><option></select>",
        false
    )]
    #[case::first_option_of_a_select_with_a_size("<select size=2><option id=x></select>", false)]
    #[case::first_option_of_a_multiple_select("<select multiple><option id=x></select>", false)]
    #[case::selected_option_of_a_multiple_select(
        "<select multiple><option id=x selected></select>",
        true
    )]
    fn is_checked_follows_checkedness_and_selectedness(#[case] markup: &str, #[case] want: bool) {
        assert_eq!(checked(markup), want);
    }

    #[test]
    fn a_node_that_is_no_option_is_not_selected() {
        let (tree, html) = parsed(Some("div"), "<span selected>");

        assert!(!is_selected(&tree, children(&tree, html.fragment)[0]));
    }

    /// The memo is the only trace of the shared read, so the test counts it.
    #[test]
    fn the_options_of_a_select_read_one_selection() {
        let list = "<option>".repeat(50);
        let (tree, html) = parsed(Some("div"), &format!("<select multiple>{list}</select>"));
        let select = children(&tree, html.fragment)[0];

        for option in options(&tree, select) {
            assert!(!is_selected(&tree, option));
        }

        assert_eq!(tree.validity.borrow().selected.len(), 1);
    }

    #[test]
    fn a_selection_written_after_a_read_is_seen() {
        let (mut tree, html) = parsed(Some("div"), "<select multiple><option><option></select>");
        let select = children(&tree, html.fragment)[0];
        let [first, second] = options(&tree, select)[..] else {
            panic!("two options");
        };
        assert!(!is_selected(&tree, first));

        tree.set_attribute(second, "selected", "").unwrap();

        assert_eq!(
            (is_selected(&tree, first), is_selected(&tree, second)),
            (false, true)
        );
    }

    #[test]
    fn an_option_in_a_datalist_of_a_select_follows_its_own_attribute() {
        let (tree, html) = parsed(
            Some("div"),
            "<select><datalist><option id=x selected></datalist><option></select>",
        );
        let select = children(&tree, html.fragment)[0];
        let datalist = children(&tree, select)[0];
        let option = children(&tree, datalist)[0];

        assert!(is_selected(&tree, option));
        assert!(!selected_options(&tree, select, true).contains(&option));
    }
}
