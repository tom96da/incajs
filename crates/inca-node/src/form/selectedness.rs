// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The selectedness of the `option`s and the steps that keep a `select` consistent.

use super::disabled::is_option_disabled;
use super::options::{display_size, nearest_ancestor_select, option_value, options};
use crate::tree::{NodeId, VirtualTree};

impl VirtualTree {
    /// The selectedness of the `option` `id`, false before it was set.
    #[must_use]
    pub fn selectedness(&self, id: NodeId) -> bool {
        self.checkedness(id)
    }

    /// Sets the selectedness of the `option` `id`, and its dirtiness when `dirty`, then settles its
    /// `select`. A true value unselects the other options of a `select` without `multiple`.
    /// Returns whether the selectedness of `id` changed by the write. A change counts as a change
    /// of the tree.
    pub fn set_selectedness(&mut self, id: NodeId, selected: bool, dirty: bool) -> bool {
        let changed = self.set_checkedness(id, selected, dirty);
        let Some(select) = nearest_ancestor_select(self, id) else {
            return changed;
        };
        let single = self
            .get(select)
            .is_some_and(|node| !node.attributes().contains_key("multiple"));
        if selected && single {
            for other in options(self, select) {
                if other != id {
                    self.set_checkedness(other, false, false);
                }
            }
        }
        settle_select(self, select);
        changed
    }

    /// Selects the option of `select` at `index` alone, or none without one. Sets the dirtiness of
    /// the selected option. Returns whether the selectedness of any option changed.
    pub fn set_selected_index(&mut self, select: NodeId, index: Option<usize>) -> bool {
        let list = options(self, select);
        let chosen = index.and_then(|index| list.get(index).copied());
        self.select_only(&list, chosen)
    }

    /// Selects the first option of `select` whose value is `value` alone, or none without one, as
    /// [`set_selected_index`](Self::set_selected_index) does.
    pub fn set_select_value(&mut self, select: NodeId, value: &str) -> bool {
        let list = options(self, select);
        let chosen = list
            .iter()
            .copied()
            .find(|&option| option_value(self, option) == value);
        self.select_only(&list, chosen)
    }

    /// Resets every option of `select` to its `selected` attribute with dirtiness false, then
    /// settles `select`.
    pub fn reset_select(&mut self, select: NodeId) {
        for option in options(self, select) {
            self.reset_selectedness(option);
        }
        settle_select(self, select);
    }

    /// Follows the addition or removal of `selected` on the `option` `id`.
    pub(crate) fn selected_attribute_changed(&mut self, id: NodeId, present: bool) {
        if !self.has_dirty_checkedness(id) {
            self.set_selectedness(id, present, false);
        }
    }

    /// Keeps the first selected option of the `select` `id` alone once it loses `multiple`, then
    /// settles it.
    pub(crate) fn multiple_removed(&mut self, id: NodeId) {
        let selected = options(self, id)
            .into_iter()
            .filter(|&option| self.selectedness(option))
            .collect::<Vec<_>>();
        for &option in selected.iter().skip(1) {
            self.set_checkedness(option, false, false);
        }
        settle_select(self, id);
    }

    /// Records the `select` above `root` when the subtree of `root` holds an option of its list,
    /// and whether one of those options is selected. Call it while `root` has its parent.
    pub(crate) fn note_select_of(&mut self, root: NodeId) {
        let Some(select) = nearest_ancestor_select(self, root) else {
            return;
        };
        let mut listed = self.subtree(root).into_iter().filter(|&id| {
            self.get(id).is_some_and(|node| node.is_html("option"))
                && nearest_ancestor_select(self, id) == Some(select)
        });
        let Some(first) = listed.next() else {
            return;
        };
        let selected = self.selectedness(first) || listed.any(|id| self.selectedness(id));
        match self
            .selects_to_settle
            .iter_mut()
            .find(|(noted, _)| *noted == select)
        {
            Some((_, earlier)) => *earlier |= selected,
            None => self.selects_to_settle.push((select, selected)),
        }
    }

    /// Settles every `select` whose list of options gained or lost an option since the last call.
    pub(crate) fn settle_selects(&mut self) {
        for (select, selected) in std::mem::take(&mut self.selects_to_settle) {
            // No selected option arrived, and the settled one is still listed and selected or the
            // list still needs none, so the setting algorithm would change nothing.
            let settled = !selected
                && match self.settled_selects.get(&select) {
                    Some(&Some(option)) => {
                        self.selectedness(option)
                            && nearest_ancestor_select(self, option) == Some(select)
                    }
                    Some(None) => self.get(select).is_some_and(|node| display_size(node) != 1),
                    None => false,
                };
            if !settled {
                settle_select(self, select);
            }
        }
    }

    fn select_only(&mut self, list: &[NodeId], chosen: Option<NodeId>) -> bool {
        let mut changed = false;
        for &option in list {
            let selected = Some(option) == chosen;
            changed |= self.set_checkedness(option, selected, selected);
        }
        changed
    }
}

/// The selectedness setting algorithm: a `select` without `multiple` keeps the last of its
/// selected options, and with a display size of 1 selects the first enabled one when none is.
pub(crate) fn settle_select(tree: &mut VirtualTree, select: NodeId) {
    // A `multiple` select keeps no entry.
    tree.settled_selects.remove(&select);
    let Some(node) = tree
        .get(select)
        .filter(|node| node.is_html("select") && !node.attributes().contains_key("multiple"))
    else {
        return;
    };
    let alone = display_size(node) == 1;
    let list = options(tree, select);
    let selected: Vec<NodeId> = list
        .iter()
        .copied()
        .filter(|&option| tree.selectedness(option))
        .collect();
    if let Some((&last, earlier)) = selected.split_last() {
        for &option in earlier {
            tree.set_checkedness(option, false, false);
        }
        tree.settled_selects.insert(select, Some(last));
    } else if alone
        && let Some(&first) = list
            .iter()
            .find(|&&option| !is_option_disabled(tree, option))
    {
        tree.set_checkedness(first, true, false);
        tree.settled_selects.insert(select, Some(first));
    } else if !alone {
        tree.settled_selects.insert(select, None);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use crate::form::{is_checked, is_default, options, selected_options};
    use crate::tests::{Page, n, page, run};
    use crate::tree::{NodeId, Placement, VirtualTree};

    /// The `id`s of the selected options of the element with `id="s"`, joined by spaces.
    fn selected(page: &Page) -> String {
        selected_options(&page.tree, page.id("s"))
            .into_iter()
            .map(|id| page.tree.get(id).unwrap().attributes()["id"].text())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// A parentless `option` with the `id` `name`, `selected` when `marked`.
    fn option(tree: &mut VirtualTree, name: &str, marked: bool) -> NodeId {
        let id = tree.create_node("option").unwrap();
        tree.set_attribute(id, "id", name).unwrap();
        if marked {
            tree.set_attribute(id, "selected", "").unwrap();
        }
        id
    }

    const THREE: &str = "<select id=s><option id=a><option id=b><option id=c></select>";

    #[rstest]
    #[case::added_to_a_clean_option(THREE, |tree: &mut VirtualTree, id| {
        tree.set_attribute(id, "selected", "").unwrap();
    }, "c")]
    #[case::removed(
        "<select id=s><option id=a><option id=b><option id=c selected></select>",
        |tree: &mut VirtualTree, id| tree.remove_attribute(id, "selected").unwrap(),
        "a"
    )]
    fn the_selected_attribute_of_a_clean_option_sets_its_selectedness(
        #[case] markup: &str,
        #[case] write: fn(&mut VirtualTree, NodeId),
        #[case] want: &str,
    ) {
        let mut page = page(markup);
        let c = page.id("c");

        write(&mut page.tree, c);

        assert_eq!(selected(&page), want);
    }

    #[test]
    fn the_selected_attribute_of_a_dirty_option_changes_nothing() {
        let mut page = page(THREE);
        let b = page.id("b");
        page.tree.set_selectedness(b, false, true);

        page.tree.set_attribute(b, "selected", "").unwrap();

        assert_eq!(selected(&page), "a");
    }

    #[test]
    fn a_selected_option_written_true_stays_selected_without_the_attribute() {
        let mut page = page("<select id=s><option id=a><option id=b selected></select>");
        let b = page.id("b");
        page.tree.set_selectedness(b, true, true);

        page.tree.remove_attribute(b, "selected").unwrap();

        assert_eq!(selected(&page), "b");
    }

    #[rstest]
    #[case::first_into_an_empty_select("<select id=s></select>", &[("x", false)], "x")]
    #[case::a_second_keeps_the_first(
        "<select id=s></select>",
        &[("x", false), ("y", false)],
        "x"
    )]
    #[case::a_selected_one_wins(THREE, &[("x", true)], "x")]
    fn an_appended_option_settles_its_select(
        #[case] markup: &str,
        #[case] added: &[(&str, bool)],
        #[case] want: &str,
    ) {
        let mut page = page(markup);
        let select = page.id("s");

        for &(name, marked) in added {
            let option = option(&mut page.tree, name, marked);
            page.tree.append_child(select, option).unwrap();
        }

        assert_eq!(selected(&page), want);
    }

    #[rstest]
    #[case::removed(|tree: &mut VirtualTree, select, child| {
        tree.remove_child(select, child).unwrap();
    })]
    #[case::destroyed(|tree: &mut VirtualTree, _, child| {
        tree.destroy_node(child);
    })]
    #[case::replaced(|tree: &mut VirtualTree, select, child| {
        let other = tree.create_node("div").unwrap();
        tree.replace_child(select, other, child).unwrap();
    })]
    #[case::moved_out(|tree: &mut VirtualTree, _, child| {
        let other = tree.create_node("div").unwrap();
        tree.append_child(other, child).unwrap();
    })]
    fn losing_the_selected_option_selects_the_first_remaining(
        #[case] lose: fn(&mut VirtualTree, NodeId, NodeId),
    ) {
        let mut page =
            page("<select id=s><option id=a><option id=b selected><option id=c></select>");
        let (select, b) = (page.id("s"), page.id("b"));

        lose(&mut page.tree, select, b);

        assert_eq!(selected(&page), "a");
    }

    #[test]
    fn replacing_all_the_children_of_a_select_settles_it() {
        let mut page = page(THREE);
        let select = page.id("s");
        let x = option(&mut page.tree, "x", false);

        run(&mut page.tree, select, Placement::ReplaceChildren, &[n(x)]).unwrap();

        assert_eq!(selected(&page), "x");
    }

    #[test]
    fn an_inserted_subtree_with_two_selected_options_keeps_the_last() {
        let mut page = page("<select id=s></select>");
        let group = page.tree.create_node("optgroup").unwrap();
        for name in ["x", "y"] {
            let option = option(&mut page.tree, name, true);
            page.tree.append_child(group, option).unwrap();
        }

        page.tree.append_child(page.id("s"), group).unwrap();

        assert_eq!(selected(&page), "y");
    }

    #[test]
    fn a_selected_option_after_an_unselected_one_in_a_fragment_wins() {
        let mut page = page(THREE);
        let select = page.id("s");
        let x = option(&mut page.tree, "x", false);
        let y = option(&mut page.tree, "y", true);

        run(&mut page.tree, select, Placement::Append, &[n(x), n(y)]).unwrap();

        assert_eq!(selected(&page), "y");
    }

    #[rstest]
    #[case::size_added(THREE, |tree: &mut VirtualTree, id| {
        tree.set_attribute(id, "size", "1").unwrap();
    })]
    #[case::size_removed(
        "<select id=s size=4><option id=a><option id=b></select>",
        |tree: &mut VirtualTree, id| tree.remove_attribute(id, "size").unwrap()
    )]
    fn a_change_of_size_runs_no_setting_algorithm(
        #[case] markup: &str,
        #[case] write: fn(&mut VirtualTree, NodeId),
    ) {
        let mut page = page(markup);
        let select = page.id("s");
        page.tree.set_selected_index(select, None);

        write(&mut page.tree, select);

        assert_eq!(selected(&page), "");
    }

    #[rstest]
    #[case::two_selected(
        "<select id=s multiple><option id=a><option id=b selected><option id=c selected></select>",
        "b"
    )]
    #[case::a_selected_one_disabled(
        "<select id=s multiple><option id=a><option id=b selected disabled><option id=c selected></select>",
        "b"
    )]
    #[case::none_selected("<select id=s multiple><option id=a><option id=b></select>", "a")]
    #[case::none_selected_in_a_list_box("<select id=s multiple size=4><option id=a></select>", "")]
    fn removing_multiple_leaves_a_single_selection(#[case] markup: &str, #[case] want: &str) {
        let mut page = page(markup);

        page.tree
            .remove_attribute(page.id("s"), "multiple")
            .unwrap();

        assert_eq!(selected(&page), want);
    }

    #[test]
    fn disabling_an_option_runs_no_setting_algorithm() {
        let mut page = page(THREE);
        page.tree.set_selected_index(page.id("s"), None);

        page.tree
            .set_attribute(page.id("a"), "disabled", "")
            .unwrap();

        assert_eq!(selected(&page), "");
    }

    #[rstest]
    #[case::an_optgroup("optgroup", "x")]
    #[case::a_datalist("datalist", "a")]
    #[case::an_hr("hr", "a")]
    fn only_a_listed_option_settles_the_select(#[case] wrapper: &str, #[case] want: &str) {
        let mut page = page(THREE);
        let wrapper = page.tree.create_node(wrapper).unwrap();
        let option = option(&mut page.tree, "x", true);
        page.tree.append_child(wrapper, option).unwrap();

        page.tree.append_child(page.id("s"), wrapper).unwrap();

        assert_eq!(selected(&page), want);
    }

    #[test]
    fn an_option_in_a_nested_optgroup_does_not_settle_the_select() {
        let mut page = page("<select id=s><optgroup id=g><option id=a></optgroup></select>");
        let inner = page.tree.create_node("optgroup").unwrap();
        let option = option(&mut page.tree, "x", true);
        page.tree.append_child(inner, option).unwrap();

        page.tree.append_child(page.id("g"), inner).unwrap();

        assert_eq!(selected(&page), "a");
    }

    #[rstest]
    #[case::true_unselects_the_others(THREE, "c", true, "c")]
    #[case::false_on_the_only_selected_selects_the_first(
        "<select id=s><option id=a><option id=b selected></select>",
        "b",
        false,
        "a"
    )]
    fn writing_the_selectedness_keeps_one_option_selected(
        #[case] markup: &str,
        #[case] target: &str,
        #[case] value: bool,
        #[case] want: &str,
    ) {
        let mut page = page(markup);

        page.tree.set_selectedness(page.id(target), value, true);

        assert_eq!(selected(&page), want);
    }

    #[test]
    fn selecting_an_option_of_a_multiple_select_keeps_the_others_selected() {
        let mut page = page("<select id=s multiple><option id=a selected><option id=b></select>");

        page.tree.set_selectedness(page.id("b"), true, true);

        assert_eq!(selected(&page), "a b");
    }

    #[rstest]
    #[case::third(Some(2), "c")]
    #[case::none(None, "")]
    #[case::out_of_range(Some(99), "")]
    fn set_selected_index_selects_that_option_alone(
        #[case] index: Option<usize>,
        #[case] want: &str,
    ) {
        let mut page = page(THREE);

        page.tree.set_selected_index(page.id("s"), index);

        assert_eq!(selected(&page), want);
    }

    #[rstest]
    #[case::the_first_match("v", "b")]
    #[case::no_match("w", "")]
    fn set_select_value_selects_the_first_option_of_that_value(
        #[case] value: &str,
        #[case] want: &str,
    ) {
        let mut page =
            page("<select id=s><option id=a><option id=b value=v><option id=c value=v></select>");

        page.tree.set_select_value(page.id("s"), value);

        assert_eq!(selected(&page), want);
    }

    #[test]
    fn an_appended_option_after_no_selection_selects_the_first_enabled() {
        let mut page = page("<select id=s><option id=a disabled><option id=b></select>");
        let select = page.id("s");
        page.tree.set_selected_index(select, None);

        let option = option(&mut page.tree, "x", false);
        page.tree.append_child(select, option).unwrap();

        assert_eq!(selected(&page), "b");
    }

    #[test]
    fn a_reset_restores_the_selectedness_of_the_attributes() {
        let mut page = page("<select id=s><option id=a><option id=b selected></select>");
        let (select, a) = (page.id("s"), page.id("a"));
        page.tree.set_selectedness(a, true, true);

        page.tree.reset_select(select);

        assert_eq!(selected(&page), "b");
    }

    #[test]
    fn a_reset_makes_a_written_option_follow_its_attribute_again() {
        let mut page = page("<select id=s><option id=a><option id=b selected></select>");
        let (select, b) = (page.id("s"), page.id("b"));
        page.tree.set_selectedness(b, true, true);
        page.tree.reset_select(select);

        page.tree.remove_attribute(b, "selected").unwrap();

        assert_eq!(selected(&page), "a");
    }

    #[test]
    fn checked_follows_a_write_of_the_selectedness() {
        let mut page = page("<select id=s><option id=a selected><option id=b></select>");
        let (a, b) = (page.id("a"), page.id("b"));

        page.tree.set_selectedness(b, true, true);

        let checked = |id| is_checked(&page.tree, id);
        assert_eq!((checked(a), checked(b)), (false, true));
    }

    #[test]
    fn default_follows_the_selected_attribute_after_a_write() {
        let mut page = page("<select id=s><option id=a selected><option id=b></select>");
        let (a, b) = (page.id("a"), page.id("b"));

        page.tree.set_selectedness(b, true, true);

        let default = |id| is_default(&page.tree, id);
        assert_eq!((default(a), default(b)), (true, false));
    }

    #[test]
    fn a_single_select_holds_one_selected_option_after_any_operation() {
        let mut page = page(THREE);
        let select = page.id("s");
        let mut seed: u64 = 1;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            usize::try_from(seed >> 33).unwrap() % below
        };

        for step in 0..500 {
            let list = options(&page.tree, select);
            if let Some(&target) = list.get(next(list.len().max(1))) {
                match next(6) {
                    0 => {
                        page.tree.set_selectedness(target, next(2) == 0, true);
                    }
                    1 => {
                        page.tree.set_attribute(target, "selected", "").unwrap();
                    }
                    2 => page.tree.remove_attribute(target, "selected").unwrap(),
                    3 => {
                        page.tree.remove_child(select, target).unwrap();
                    }
                    4 => page.tree.reset_select(select),
                    _ => {}
                }
            }
            if next(3) == 0 {
                let option = option(&mut page.tree, "x", next(2) == 0);
                page.tree.append_child(select, option).unwrap();
            }

            let enabled = usize::from(!options(&page.tree, select).is_empty());
            assert_eq!(
                selected_options(&page.tree, select).len(),
                enabled,
                "step {step}"
            );
        }
    }
}
