// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The checkedness of a radio button group: one checked member at most.

use std::cmp::Ordering;
use std::collections::HashSet;

use super::owner::{form_owner, is_radio, radio_group_shared};
use crate::tree::{NodeId, VirtualTree};

/// What a tree change touched: the tops of the subtrees it placed, removed or wrote to, and the
/// `id`s that it added, removed or changed. The checked Radios whose key it can have changed are
/// the ones in those subtrees and the ones whose `form` attribute names one of those ids.
#[derive(Debug, Default)]
pub(crate) struct Touched {
    roots: Vec<NodeId>,
    ids: HashSet<String>,
}

impl Touched {
    /// A change of the subtrees under `roots`, which exist as the change left them.
    pub(crate) fn subtrees(tree: &VirtualTree, roots: Vec<NodeId>) -> Self {
        let mut touched = Self::default();
        for &root in &roots {
            for id in tree.subtree(root) {
                touched.add_id_of(tree, id);
            }
        }
        touched.roots = roots;
        touched
    }

    /// A change of the node `node` alone, for a write of its `form` attribute.
    pub(crate) fn node(node: NodeId) -> Self {
        Self {
            roots: vec![node],
            ids: HashSet::new(),
        }
    }

    /// A change of the `id` of an element from `old` to `new`.
    pub(crate) fn ids(old: Option<String>, new: Option<String>) -> Self {
        Self {
            roots: Vec::new(),
            ids: old
                .into_iter()
                .chain(new)
                .filter(|id| !id.is_empty())
                .collect(),
        }
    }

    /// Adds what `other` touched.
    pub(crate) fn merge(&mut self, other: Self) {
        self.roots.extend(other.roots);
        self.ids.extend(other.ids);
    }

    /// Adds the `id` that the freed node `node` had.
    pub(crate) fn add_id_of_freed(&mut self, node: &crate::tree::VirtualNode) {
        if let Some(id) = node
            .attributes()
            .get("id")
            .map(crate::tree::AttributeValue::text)
            && !id.is_empty()
        {
            self.ids.insert(id);
        }
    }

    fn add_id_of(&mut self, tree: &VirtualTree, id: NodeId) {
        if let Some(node) = tree.get(id) {
            self.add_id_of_freed(node);
        }
    }
}

/// The group key of a checked Radio at its last settle. A `name` write settles the group itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SettledGroup {
    connected: bool,
    owner: Option<NodeId>,
}

/// Whether a Radio whose key went from `then` to `now` unchecks the rest of its group: its form
/// owner changed, or it became connected.
fn triggered(then: SettledGroup, now: SettledGroup) -> bool {
    then.owner != now.owner || (!then.connected && now.connected)
}

impl VirtualTree {
    fn group_key(&self, id: NodeId) -> SettledGroup {
        SettledGroup {
            connected: self.is_connected(id),
            owner: form_owner(self, id),
        }
    }

    /// For a checked Radio `id`, unchecks the other members of its group and remembers its key.
    pub(crate) fn settle_group_of(&mut self, id: NodeId) {
        if !(self.get(id).is_some_and(is_radio) && self.checkedness(id)) {
            return;
        }
        for &member in radio_group_shared(self, id).iter() {
            if member != id && self.checkedness(member) {
                self.set_checkedness(member, false, false);
            }
        }
        let key = self.group_key(id);
        self.checked_radios.insert(id, key);
    }

    /// Settles the groups of every checked Radio that the declaration of a document connects. The
    /// declaration changes what connected means for all of them at once, so none of the keys
    /// remembered before it can tell which Radios it connected.
    pub(crate) fn settle_radio_groups_of_new_document(&mut self) {
        for key in self.checked_radios.values_mut() {
            key.connected = false;
        }
        let all = self.checked_radios.keys().copied().collect();
        self.settle_radios(all);
    }

    /// Settles the groups of the checked Radios in the subtrees under `roots`, which a change just
    /// placed or removed. See [`settle_radio_groups_touching`](Self::settle_radio_groups_touching).
    pub(crate) fn settle_radio_groups_in(&mut self, roots: Vec<NodeId>) {
        if self.checked_radios.is_empty() {
            return;
        }
        let touched = Touched::subtrees(self, roots);
        self.settle_radio_groups_touching(&touched);
    }

    /// Settles the groups of the checked Radios that `touched` gave another key. A change reaches
    /// the key of a Radio only through its own ancestors, or through the element that its `form`
    /// attribute names, so these are the only ones looked at. The last of the Radios that moved
    /// in tree order stays checked.
    pub(crate) fn settle_radio_groups_touching(&mut self, touched: &Touched) {
        if self.checked_radios.is_empty() {
            return;
        }
        let mut candidates: HashSet<NodeId> = HashSet::new();
        for &root in &touched.roots {
            for id in self.subtree(root) {
                if self.checked_radios.contains_key(&id) {
                    candidates.insert(id);
                }
            }
        }
        if !touched.ids.is_empty() {
            for &id in self.checked_radios.keys() {
                let names_one = self
                    .get(id)
                    .and_then(|node| node.attributes().get("form"))
                    .is_some_and(|form| touched.ids.contains(&form.text()));
                if names_one {
                    candidates.insert(id);
                }
            }
        }
        self.settle_radios(candidates.into_iter().collect());
    }

    /// Settles the groups of the `candidates` among the checked Radios whose key went another way,
    /// and remembers the key of each of them.
    fn settle_radios(&mut self, candidates: Vec<NodeId>) {
        let mut moved: Vec<NodeId> = candidates
            .iter()
            .copied()
            .filter(|id| {
                self.checked_radios
                    .get(id)
                    .is_some_and(|&then| triggered(then, self.group_key(*id)))
            })
            .collect();
        moved.sort_by(|&a, &b| {
            // Bit 4 of the position says that `b` follows `a`.
            if self.compare_position(a, b).is_ok_and(|bits| bits & 4 != 0) {
                Ordering::Less
            } else {
                Ordering::Greater
            }
        });
        for &id in moved.iter().rev() {
            self.settle_group_of(id);
        }
        let keys: Vec<_> = candidates
            .into_iter()
            .filter(|id| self.checked_radios.contains_key(id))
            .map(|id| (id, self.group_key(id)))
            .collect();
        self.checked_radios.extend(keys);
    }

    /// The step of adding or removing `checked` on an `input`.
    pub(crate) fn checked_attribute_changed(&mut self, id: NodeId, added: bool) {
        if !self.has_dirty_checkedness(id) {
            self.set_checkedness(id, added, false);
        }
    }

    /// The step of a change of the type state of an `input`.
    pub(crate) fn radio_state_changed(&mut self, id: NodeId) {
        if self.get(id).is_some_and(is_radio) {
            self.settle_group_of(id);
        } else {
            self.checked_radios.remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::form::is_checked;
    use crate::tests::{Fixture, node, page};
    use crate::tree::{FRAGMENT_TAG, InsertArg, Placement};

    /// An `input` with `attributes`, written in order before it has a parent.
    fn input(tree: &mut VirtualTree, attributes: &[(&str, &str)]) -> NodeId {
        let id = node(tree, "input");
        for &(key, value) in attributes {
            tree.set_attribute(id, key, value).unwrap();
        }
        id
    }

    /// A checked Radio of the group `g` without a parent.
    fn radio(tree: &mut VirtualTree) -> NodeId {
        input(tree, &[("type", "radio"), ("name", "g"), ("checked", "")])
    }

    /// A checked Radio of the group `g` under `parent`.
    fn radio_in(tree: &mut VirtualTree, parent: NodeId) -> NodeId {
        let id = radio(tree);
        tree.append_child(parent, id).unwrap();
        id
    }

    fn checked<const N: usize>(tree: &VirtualTree, ids: [NodeId; N]) -> [bool; N] {
        ids.map(|id| tree.checkedness(id))
    }

    #[rstest]
    #[case::with_the_attribute("<input id=a type=checkbox checked>", true)]
    #[case::without_it("<input id=a type=checkbox>", false)]
    fn a_parsed_checkbox_takes_its_checkedness_from_checked(
        #[case] markup: &str,
        #[case] want: bool,
    ) {
        let page = page(markup);

        assert_eq!(is_checked(&page.tree, page.id("a")), want);
    }

    #[test]
    fn a_clean_checkbox_follows_its_checked_attribute() {
        let mut tree = VirtualTree::new();
        let a = input(&mut tree, &[("type", "checkbox")]);

        tree.set_attribute(a, "checked", "").unwrap();
        assert!(is_checked(&tree, a));
        tree.remove_attribute(a, "checked").unwrap();
        assert!(!is_checked(&tree, a));
    }

    #[rstest]
    #[case::added(false, false)]
    #[case::removed(true, true)]
    fn checked_leaves_a_checkedness_that_a_script_wrote(#[case] had: bool, #[case] wrote: bool) {
        let mut tree = VirtualTree::new();
        let a = input(&mut tree, &[("type", "checkbox")]);
        if had {
            tree.set_attribute(a, "checked", "").unwrap();
        }
        tree.set_checkedness(a, wrote, true);

        if had {
            tree.remove_attribute(a, "checked").unwrap();
        } else {
            tree.set_attribute(a, "checked", "").unwrap();
        }

        assert_eq!(tree.checkedness(a), wrote);
    }

    #[test]
    fn checked_written_again_does_not_check_a_radio_its_group_unchecked() {
        let mut f = Fixture::new();
        let (a, _) = (radio_in(&mut f.tree, f.root), radio_in(&mut f.tree, f.root));

        f.tree.set_attribute(a, "checked", "").unwrap();

        assert!(!f.tree.checkedness(a));
    }

    #[test]
    fn a_text_input_keeps_a_checkedness_that_a_checkbox_reads() {
        let mut tree = VirtualTree::new();
        let a = input(&mut tree, &[("checked", "")]);
        assert!(tree.checkedness(a));
        assert!(!is_checked(&tree, a));

        tree.set_attribute(a, "type", "checkbox").unwrap();

        assert!(is_checked(&tree, a));
    }

    #[test]
    fn a_radio_unchecked_by_a_check_in_its_group_keeps_its_dirty_flag() {
        let mut f = Fixture::new();
        let a = radio_in(&mut f.tree, f.root);
        f.tree.set_checkedness(a, true, true);
        let b = input(&mut f.tree, &[("type", "radio"), ("name", "g")]);
        f.tree.append_child(f.root, b).unwrap();
        assert_eq!(checked(&f.tree, [a, b]), [true, false]);

        f.tree.set_checkedness(b, true, false);

        assert_eq!(checked(&f.tree, [a, b]), [false, true]);
        assert!(f.tree.has_dirty_checkedness(a));
    }

    #[test]
    fn a_reset_checkbox_follows_its_checked_attribute_again() {
        let mut tree = VirtualTree::new();
        let a = input(&mut tree, &[("type", "checkbox"), ("checked", "")]);
        tree.set_checkedness(a, false, true);

        tree.reset_checkedness(a);

        assert!(tree.checkedness(a));
        tree.remove_attribute(a, "checked").unwrap();
        assert!(!tree.checkedness(a));
    }

    #[rstest]
    #[case::another_name("<input id=b type=radio name=h checked>")]
    #[case::another_form_owner("<form><input id=b type=radio name=g checked></form>")]
    #[case::a_template("<template><input id=b type=radio name=g checked></template>")]
    fn checking_a_radio_leaves_a_radio_outside_its_group(#[case] other: &str) {
        let mut page = page(&format!("<input id=a type=radio name=g>{other}"));
        let [a, b] = ["a", "b"].map(|id| page.id(id));

        page.tree.set_checkedness(a, true, false);

        assert_eq!(checked(&page.tree, [a, b]), [true, true]);
    }

    #[test]
    fn checking_a_radio_leaves_a_radio_of_another_tree() {
        let mut tree = VirtualTree::new();
        let (a, b) = (radio(&mut tree), radio(&mut tree));

        assert_eq!(checked(&tree, [a, b]), [true, true]);
    }

    #[rstest]
    #[case::a_new_name(
        "<input id=b type=radio name=g checked><input id=a type=radio name=h checked>",
        "name",
        "g"
    )]
    #[case::a_form_attribute(
        "<form id=f></form><input id=b type=radio name=g checked form=f><input id=a type=radio name=g checked>",
        "form",
        "f"
    )]
    fn an_attribute_that_moves_a_checked_radio_into_a_group_unchecks_the_member(
        #[case] markup: &str,
        #[case] key: &str,
        #[case] value: &str,
    ) {
        let mut page = page(markup);
        let [a, b] = ["a", "b"].map(|id| page.id(id));

        page.tree.set_attribute(a, key, value).unwrap();

        assert_eq!(checked(&page.tree, [a, b]), [true, false]);
    }

    #[test]
    fn moving_a_checked_radio_into_another_form_unchecks_the_member_there() {
        let mut page = page(concat!(
            "<form><input id=a type=radio name=g checked></form>",
            "<form id=f><input id=b type=radio name=g checked></form>",
        ));
        let [a, b, f] = ["a", "b", "f"].map(|id| page.id(id));

        page.tree.append_child(f, a).unwrap();

        assert_eq!(checked(&page.tree, [a, b]), [true, false]);
    }

    #[test]
    fn an_id_that_a_form_attribute_names_unchecks_the_member_of_that_form() {
        let mut page = page(concat!(
            "<form name=f><input id=b type=radio name=g checked></form>",
            "<input id=a type=radio name=g form=late checked>",
        ));
        let [a, b] = ["a", "b"].map(|id| page.id(id));
        let form = page.tree.get(b).unwrap().parent().unwrap();
        assert_eq!(checked(&page.tree, [a, b]), [true, true]);

        page.tree.set_attribute(form, "id", "late").unwrap();

        assert_eq!(checked(&page.tree, [a, b]), [true, false]);
    }

    #[test]
    fn changing_a_checked_input_to_radio_unchecks_the_member_of_its_group() {
        let mut f = Fixture::new();
        let a = radio_in(&mut f.tree, f.root);
        let b = input(&mut f.tree, &[("name", "g"), ("checked", "")]);
        f.tree.append_child(f.root, b).unwrap();
        assert!(f.tree.checkedness(a));

        f.tree.set_attribute(b, "type", "radio").unwrap();

        assert_eq!(checked(&f.tree, [a, b]), [false, true]);
    }

    #[test]
    fn a_radio_changed_to_checkbox_and_back_leaves_its_group_meanwhile() {
        let mut f = Fixture::new();
        let a = radio_in(&mut f.tree, f.root);

        f.tree.set_attribute(a, "type", "checkbox").unwrap();
        assert!(!f.tree.checked_radios.contains_key(&a));
        let b = radio_in(&mut f.tree, f.root);
        assert_eq!(checked(&f.tree, [a, b]), [true, true]);
        f.tree.set_attribute(a, "type", "radio").unwrap();

        assert_eq!(checked(&f.tree, [a, b]), [true, false]);
    }

    #[test]
    fn declaring_the_first_document_keeps_only_the_last_of_the_checked_radios_it_connects() {
        let mut tree = VirtualTree::new();
        let document = tree.create_node(crate::tree::DOCUMENT_TAG).unwrap();
        let div = node(&mut tree, "div");
        tree.append_child(document, div).unwrap();
        let (a, b) = (radio_in(&mut tree, div), radio_in(&mut tree, div));
        assert_eq!(checked(&tree, [a, b]), [true, true]);

        tree.set_document(document);

        assert_eq!(checked(&tree, [a, b]), [false, true]);
    }

    #[test]
    fn an_insertion_looks_up_no_form_for_a_radio_it_does_not_touch() {
        let mut f = Fixture::new();
        let radio = radio_in(&mut f.tree, f.root);
        f.tree.set_attribute(radio, "form", "missing").unwrap();
        let searches = f.tree.form_searches.get();

        for _ in 0..5 {
            let div = node(&mut f.tree, "div");
            f.tree.append_child(f.root, div).unwrap();
        }

        assert_eq!(f.tree.form_searches.get(), searches);
    }

    #[test]
    fn changing_the_id_of_the_form_a_radio_names_moves_the_radio_out_of_its_group() {
        let mut f = Fixture::new();
        let form = node(&mut f.tree, "form");
        f.tree.set_attribute(form, "id", "old").unwrap();
        f.tree.append_child(f.root, form).unwrap();
        let w = radio_in(&mut f.tree, f.root);
        let y = radio(&mut f.tree);
        f.tree.set_attribute(y, "form", "old").unwrap();
        f.tree.append_child(f.root, y).unwrap();
        assert_eq!(checked(&f.tree, [w, y]), [true, true]);

        f.tree.set_attribute(form, "id", "other").unwrap();

        assert_eq!(checked(&f.tree, [w, y]), [false, true]);
    }

    #[test]
    fn destroying_the_form_around_the_document_settles_the_radios_below_it() {
        let mut tree = VirtualTree::new();
        let form = node(&mut tree, "form");
        let div = node(&mut tree, "div");
        tree.append_child(form, div).unwrap();
        let a = radio_in(&mut tree, div);
        let b = radio(&mut tree);
        tree.set_attribute(b, "form", "missing").unwrap();
        tree.append_child(div, b).unwrap();
        tree.set_document(div);
        assert_eq!(checked(&tree, [a, b]), [true, true]);

        tree.destroy_node(form);

        assert_eq!(checked(&tree, [a, b]), [true, false]);
    }

    #[test]
    fn declaring_the_first_document_leaves_the_radios_outside_it_checked() {
        let mut tree = VirtualTree::new();
        let document = tree.create_node(crate::tree::DOCUMENT_TAG).unwrap();
        let div = node(&mut tree, "div");
        let (a, b) = (radio_in(&mut tree, div), radio_in(&mut tree, div));

        tree.set_document(document);

        assert_eq!(checked(&tree, [a, b]), [true, true]);
    }

    #[test]
    fn appending_a_detached_checked_radio_unchecks_the_member_in_the_document() {
        let mut f = Fixture::new();
        let a = radio_in(&mut f.tree, f.root);
        let b = radio(&mut f.tree);
        assert!(f.tree.checkedness(a));

        f.tree.append_child(f.root, b).unwrap();

        assert_eq!(checked(&f.tree, [a, b]), [false, true]);
    }

    #[test]
    fn an_insertion_of_two_checked_radios_keeps_the_last_in_tree_order() {
        let mut f = Fixture::new();
        let fragment = node(&mut f.tree, FRAGMENT_TAG);
        let holder = node(&mut f.tree, "div");
        f.tree.append_child(fragment, holder).unwrap();
        // The later radio in tree order has the smaller id.
        let b = radio(&mut f.tree);
        let a = radio_in(&mut f.tree, holder);
        f.tree.append_child(fragment, b).unwrap();
        assert_eq!(checked(&f.tree, [a, b]), [true, true]);

        let plan = f
            .tree
            .plan_insertion(f.root, Placement::Append, &[InsertArg::Node(fragment)])
            .unwrap()
            .unwrap();
        f.tree.apply_insertion(plan).unwrap();

        assert_eq!(checked(&f.tree, [a, b]), [false, true]);
    }

    #[test]
    fn two_checked_radios_of_a_detached_div_stay_until_it_is_connected() {
        let mut f = Fixture::new();
        let div = node(&mut f.tree, "div");
        let (a, b) = (radio_in(&mut f.tree, div), radio_in(&mut f.tree, div));
        f.tree.set_attribute(div, "class", "x").unwrap();
        assert_eq!(checked(&f.tree, [a, b]), [true, true]);

        f.tree.append_child(f.root, div).unwrap();

        assert_eq!(checked(&f.tree, [a, b]), [false, true]);
    }

    #[test]
    fn a_reappended_checked_radio_unchecks_the_member_that_took_its_place() {
        let mut f = Fixture::new();
        let a = radio_in(&mut f.tree, f.root);
        f.tree.remove_child(f.root, a).unwrap();
        let b = radio_in(&mut f.tree, f.root);
        assert_eq!(checked(&f.tree, [a, b]), [true, true]);

        f.tree.append_child(f.root, a).unwrap();

        assert_eq!(checked(&f.tree, [a, b]), [true, false]);
    }

    #[rstest]
    #[case::connected((false, None), (true, None), true)]
    #[case::another_owner((true, Some(1)), (true, Some(2)), true)]
    #[case::owner_gone((false, Some(1)), (false, None), true)]
    #[case::disconnected((true, None), (false, None), false)]
    #[case::unchanged((true, Some(1)), (true, Some(1)), false)]
    fn a_key_change_triggers_for_a_new_owner_or_a_connection(
        #[case] then: (bool, Option<NodeId>),
        #[case] now: (bool, Option<NodeId>),
        #[case] want: bool,
    ) {
        let key = |(connected, owner)| SettledGroup { connected, owner };

        assert_eq!(triggered(key(then), key(now)), want);
    }

    #[test]
    fn a_checked_checkbox_is_in_no_radio_map() {
        let mut f = Fixture::new();
        let a = input(&mut f.tree, &[("type", "checkbox"), ("checked", "")]);

        f.tree.append_child(f.root, a).unwrap();

        assert!(f.tree.checked_radios.is_empty());
        assert!(f.tree.checkedness(a));
    }

    #[rstest]
    #[case::destroy(|tree: &mut VirtualTree, id| drop(tree.destroy_node(id)))]
    #[case::sweep(|tree: &mut VirtualTree, _| drop(tree.sweep()))]
    fn a_freed_radio_leaves_the_map(#[case] free: fn(&mut VirtualTree, NodeId)) {
        let mut tree = VirtualTree::new();
        let a = radio(&mut tree);

        free(&mut tree, a);

        assert!(tree.checked_radios.is_empty());
    }

    #[test]
    fn a_radio_parsed_into_a_detached_form_unchecks_the_earlier_one() {
        let mut tree = VirtualTree::new();
        let document = node(&mut tree, "#document");
        tree.set_document(document);
        let context = node(&mut tree, "div");
        let markup = concat!(
            "<form><input id=a type=radio name=g checked>",
            "<input id=b type=radio name=g checked></form>",
        );

        let fragment = tree.parse_html(Some(context), markup).unwrap().fragment;

        let radios = tree.elements_with_ids(fragment, &["a", "b"]);
        assert!(!tree.is_connected(radios[0]));
        assert_eq!(checked(&tree, [radios[0], radios[1]]), [false, true]);
    }

    /// A connected `form` with the id `f`, a checked radio whose `form` names it and a later
    /// checked radio without a form owner.
    fn named_form() -> (Fixture, NodeId, [NodeId; 2]) {
        let mut f = Fixture::new();
        let form = f.add(f.root, "form", "f");
        let a = input(
            &mut f.tree,
            &[
                ("form", "f"),
                ("type", "radio"),
                ("name", "g"),
                ("checked", ""),
            ],
        );
        f.tree.append_child(f.root, a).unwrap();
        let b = radio_in(&mut f.tree, f.root);
        assert_eq!(checked(&f.tree, [a, b]), [true, true]);
        (f, form, [a, b])
    }

    #[rstest]
    #[case::remove_child(|f: &mut Fixture, form| {
        f.tree.remove_child(f.root, form).unwrap();
    })]
    #[case::destroy_node(|f: &mut Fixture, form| {
        f.tree.destroy_node(form);
    })]
    #[case::replace_child(|f: &mut Fixture, form| {
        let div = node(&mut f.tree, "div");
        f.tree.replace_child(f.root, div, form).unwrap();
    })]
    fn removing_the_named_form_keeps_the_first_of_the_radios_it_joins(
        #[case] remove: fn(&mut Fixture, NodeId),
    ) {
        let (mut f, form, radios) = named_form();

        remove(&mut f, form);

        assert_eq!(checked(&f.tree, radios), [true, false]);
    }

    #[test]
    fn move_children_into_a_form_unchecks_the_member_there() {
        let mut tree = VirtualTree::new();
        let (div, form) = (node(&mut tree, "div"), node(&mut tree, "form"));
        let b = radio_in(&mut tree, form);
        let a = radio_in(&mut tree, div);

        tree.move_children(div, form).unwrap();

        assert_eq!(checked(&tree, [a, b]), [true, false]);
    }
}
