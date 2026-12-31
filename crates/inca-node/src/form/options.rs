// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The options of a `select`, the ones it has selected and the text they show.

use std::collections::HashMap;
use std::rc::Rc;

use super::kind::input_kind;
use crate::tree::{AttributeValue, NodeId, NodeKind, VirtualNode, VirtualTree, parse_wide_integer};

/// The options of the `select` `id` in tree order. An option inside a `select`, `hr`, `option`,
/// `datalist` or nested `optgroup` is not one of them.
#[must_use]
pub fn options(tree: &VirtualTree, id: NodeId) -> Vec<NodeId> {
    let mut list = list_items(tree, id);
    list.retain(|&item| tree.get(item).is_some_and(|node| node.is_html("option")));
    list
}

/// The lists the indexed readers read, all of one generation of the tree.
#[derive(Debug, Default)]
pub(crate) struct OptionLists {
    generation: u64,
    all: HashMap<NodeId, Rc<[NodeId]>>,
    selected: HashMap<NodeId, Rc<[NodeId]>>,
}

impl OptionLists {
    /// Forgets the lists of a generation the tree moved on from.
    fn at(&mut self, generation: u64) -> &mut Self {
        if self.generation != generation {
            self.generation = generation;
            self.all.clear();
            self.selected.clear();
        }
        self
    }
}

/// [`options`], kept until the tree changes, so that reading a list item by item walks it once.
/// Only for a reader between edits, since an edit can change the list before it counts itself.
#[must_use]
pub fn indexed_options(tree: &VirtualTree, id: NodeId) -> Rc<[NodeId]> {
    let mut kept = tree.option_lists.borrow_mut();
    let lists = &mut kept.at(tree.generation()).all;
    Rc::clone(lists.entry(id).or_insert_with(|| options(tree, id).into()))
}

/// [`selected_options`], kept as [`indexed_options`] keeps the list of every option.
#[must_use]
pub fn indexed_selected_options(tree: &VirtualTree, id: NodeId) -> Rc<[NodeId]> {
    let mut kept = tree.option_lists.borrow_mut();
    let lists = &mut kept.at(tree.generation()).selected;
    Rc::clone(
        lists
            .entry(id)
            .or_insert_with(|| selected_options(tree, id).into()),
    )
}

/// The options of the `select` `id`, the `optgroup`s that group them and the `hr`s between them,
/// in tree order.
#[must_use]
pub fn list_items(tree: &VirtualTree, id: NodeId) -> Vec<NodeId> {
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
        let optgroup = node.is_html("optgroup");
        // A nested `optgroup` hides its options and is no item itself.
        if node.is_html("option") || node.is_html("hr") || (optgroup && !in_optgroup) {
            list.push(child);
        }
        let skipped = hides_options(node) || (optgroup && in_optgroup);
        if !skipped {
            collect(tree, child, in_optgroup || optgroup, list);
        }
    }
}

/// The options of the `select` `id` whose selectedness is true, in tree order.
#[must_use]
pub fn selected_options(tree: &VirtualTree, id: NodeId) -> Vec<NodeId> {
    let mut list = options(tree, id);
    list.retain(|&option| tree.selectedness(option));
    list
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

/// Whether `id` is an `option` whose selectedness is true.
#[must_use]
pub fn is_selected(tree: &VirtualTree, id: NodeId) -> bool {
    tree.get(id).is_some_and(|node| node.is_html("option")) && tree.selectedness(id)
}

/// The text of the `option` `id`: the text below it without that of a `script`, with ASCII white
/// space stripped and collapsed.
#[must_use]
pub fn option_text(tree: &VirtualTree, id: NodeId) -> String {
    let mut text = String::new();
    let mut pending: Vec<NodeId> = tree.get(id).map_or_else(Vec::new, |node| {
        node.children().iter().rev().copied().collect()
    });
    while let Some(next) = pending.pop() {
        let Some(node) = tree.get(next) else {
            continue;
        };
        if node.kind() == NodeKind::Text {
            text.push_str(node.data());
        } else if !(node.is_element() && node.local_name() == "script") {
            pending.extend(node.children().iter().rev());
        }
    }
    text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

/// The label of the `option` `id`: its `label` attribute when that is not empty, else its text.
#[must_use]
pub fn option_label(tree: &VirtualTree, id: NodeId) -> String {
    tree.get(id)
        .and_then(|node| node.attributes().get("label"))
        .map(AttributeValue::text)
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| option_text(tree, id))
}

/// The value of the `option` `id`: its `value` attribute when present, else its text.
#[must_use]
pub fn option_value(tree: &VirtualTree, id: NodeId) -> String {
    tree.get(id)
        .and_then(|node| node.attributes().get("value"))
        .map_or_else(|| option_text(tree, id), AttributeValue::text)
}

/// The position of the `option` `id` among the options of its `select`, 0 without one.
#[must_use]
pub fn option_index(tree: &VirtualTree, id: NodeId) -> usize {
    nearest_ancestor_select(tree, id)
        .and_then(|select| {
            options(tree, select)
                .into_iter()
                .position(|option| option == id)
        })
        .unwrap_or(0)
}

/// The pending option of the open popup of `select`, while it is still an option of `select`.
#[must_use]
pub fn pending_option(tree: &VirtualTree, select: NodeId) -> Option<NodeId> {
    tree.popup()
        .filter(|popup| popup.select == select)
        .and_then(|popup| popup.pending)
        // A script can remove or move the pending option while the popup is open.
        .filter(|&option| nearest_ancestor_select(tree, option) == Some(select))
}

/// The label a `select` shows: that of its pending option while its popup is open and has one,
/// else that of its first selected option, else empty.
#[must_use]
pub fn shown_label(tree: &VirtualTree, select: NodeId) -> String {
    pending_option(tree, select)
        .or_else(|| selected_options(tree, select).first().copied())
        .map_or_else(String::new, |option| option_label(tree, option))
}

/// The nearest `select` above `id`, when no `hr`, `option`, `datalist` or second `optgroup` lies
/// between them.
pub(crate) fn nearest_ancestor_select(tree: &VirtualTree, id: NodeId) -> Option<NodeId> {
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

/// Whether `id` is checked: an `input` in the Checkbox or Radio state with its checkedness true,
/// or a selected `option`.
#[must_use]
pub fn is_checked(tree: &VirtualTree, id: NodeId) -> bool {
    let Some(node) = tree.get(id) else {
        return false;
    };
    if node.is_html("option") {
        return is_selected(tree, id);
    }
    node.is_html("input") && input_kind(node).checkedness_applies() && tree.checkedness(id)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{
        display_size, indexed_options, indexed_selected_options, is_checked, is_selected,
        list_items, option_index, option_label, option_text, option_value, options,
        selected_options, shown_label,
    };
    use crate::tests::{Fixture, children, page, parsed};
    use crate::tree::{SelectPopup, VirtualTree};
    use rstest::rstest;
    use std::rc::Rc;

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
    #[case::groups_and_separators(
        "<select><optgroup value=g><option value=a></optgroup><hr value=r></select>",
        "g a r"
    )]
    #[case::no_nested_group(
        "<select><optgroup value=g><div><optgroup value=n></optgroup></div></optgroup></select>",
        "g"
    )]
    fn the_list_items_of_a_select_are_listed(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(values(markup, list_items), want);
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
    #[case::none_when_all_are_disabled("<select><option value=a disabled></select>", "")]
    #[case::none_with_a_size_above_one("<select size=4><option value=a></select>", "")]
    #[case::last_selected_with_a_size_above_one(
        "<select size=4><option value=a selected><option value=b selected></select>",
        "b"
    )]
    fn the_selected_options_follow_the_selectedness_rules(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(values(markup, selected_options), want);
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

    #[rstest]
    #[case::script_left_out(
        "<select><option id=x>a<script type='application/json'>b</script>c</select>",
        "ac"
    )]
    #[case::collapsed("<select><option id=x>  a   b </select>", "a b")]
    fn the_text_of_an_option_is_its_collapsed_text_without_scripts(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        let page = page(markup);

        assert_eq!(option_text(&page.tree, page.id("x")), want);
    }

    #[rstest]
    #[case::label_attribute("<option id=x label=l value=v>t", "l", "v")]
    #[case::empty_label("<option id=x label=''>t", "t", "t")]
    #[case::empty_value("<option id=x value=''>t", "t", "")]
    fn the_label_and_the_value_of_an_option_prefer_their_attributes(
        #[case] markup: &str,
        #[case] label: &str,
        #[case] value: &str,
    ) {
        let page = page(markup);
        let option = page.id("x");

        assert_eq!(
            (
                option_label(&page.tree, option),
                option_value(&page.tree, option)
            ),
            (label.to_owned(), value.to_owned())
        );
    }

    #[rstest]
    #[case::in_an_optgroup(
        "<select><option><optgroup><option><option id=x></optgroup></select>",
        2
    )]
    #[case::outside_a_select("<div><option></option><option id=x></option></div>", 0)]
    fn the_index_of_an_option_is_its_position_in_its_select(
        #[case] markup: &str,
        #[case] want: usize,
    ) {
        let page = page(markup);

        assert_eq!(option_index(&page.tree, page.id("x")), want);
    }

    #[rstest]
    #[case::selected("<select id=s><option>a<option selected>b</select>", None, "b")]
    #[case::none("<select id=s size=4><option>a</select>", None, "")]
    #[case::pending("<select id=s><option>a<option id=p>b</select>", Some((true, "p")), "b")]
    #[case::only_highlighted("<select id=s><option>a<option id=p>b</select>", Some((false, "p")), "a")]
    #[case::pending_of_another("<select id=s><option>a</select><select><option id=p>b</select>", Some((true, "p")), "a")]
    fn a_select_shows_the_pending_option_else_the_first_selected(
        #[case] markup: &str,
        #[case] popup: Option<(bool, &str)>,
        #[case] want: &str,
    ) {
        let mut page = page(markup);
        let select = page.id("s");
        if let Some((by_key, option)) = popup {
            let option = Some(page.id(option));
            page.tree.set_popup(Some(SelectPopup {
                select,
                highlighted: option,
                pending: option.filter(|_| by_key),
            }));
        }

        assert_eq!(shown_label(&page.tree, select), want);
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
        assert!(!selected_options(&tree, select).contains(&option));
    }

    #[test]
    fn indexed_options_follow_an_edit_of_the_tree() {
        let mut tree = VirtualTree::new();
        let select = tree.create_node("select").unwrap();
        let [first, second] = [(); 2].map(|()| tree.create_node("option").unwrap());
        tree.append_child(select, first).unwrap();
        let before = indexed_options(&tree, select);

        tree.append_child(select, second).unwrap();

        assert_eq!(*before, [first]);
        assert_eq!(*indexed_options(&tree, select), [first, second]);
    }

    #[test]
    fn indexed_options_of_an_unchanged_tree_are_the_same_list() {
        let mut tree = VirtualTree::new();
        let select = tree.create_node("select").unwrap();

        let [once, again] = [(); 2].map(|()| indexed_options(&tree, select));

        assert!(Rc::ptr_eq(&once, &again));
    }

    #[test]
    fn indexed_selected_options_follow_a_change_of_the_selectedness() {
        let mut tree = VirtualTree::new();
        let select = tree.create_node("select").unwrap();
        let [first, second] = [(); 2].map(|()| tree.create_node("option").unwrap());
        for option in [first, second] {
            tree.append_child(select, option).unwrap();
        }
        tree.set_selected_index(select, Some(0));
        let before = indexed_selected_options(&tree, select);

        tree.set_selected_index(select, Some(1));

        assert_eq!(*before, [first]);
        assert_eq!(*indexed_selected_options(&tree, select), [second]);
    }
}
