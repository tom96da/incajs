// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The interaction state that the rules of a `<style>` element read, and the state of text
//! controls that the rules of form controls read.

use std::collections::HashSet;

use super::{ControlState, NodeId, VirtualTree};
use crate::form::{RadioKey, radio_key};

/// The checkedness changes of the radio button groups since the last
/// [`take_checked_changes`](VirtualTree::take_checked_changes).
#[derive(Debug, Default)]
pub struct CheckedChanges {
    /// The groups in which a member became checked.
    pub checked: HashSet<RadioKey>,
    /// Each Radio that became unchecked, with its group.
    pub unchecked: HashSet<(RadioKey, NodeId)>,
}

/// The open popup of a `select`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectPopup {
    pub select: NodeId,
    /// The option whose row is highlighted.
    pub highlighted: Option<NodeId>,
    /// The option a key moved to, which the `select` shows and a close can choose.
    pub pending: Option<NodeId>,
}

/// The state a script or the user puts on nodes. The tree reads it and never prunes it.
#[derive(Debug, Default)]
pub(super) struct InteractionState {
    focus: Option<NodeId>,
    /// Whether the focus of the focused node is indicated.
    focus_indicated: bool,
    /// The ids on the path from the deepest hovered container to the root.
    hover: HashSet<NodeId>,
    /// The ids on the pressed path.
    active: HashSet<NodeId>,
    popup: Option<SelectPopup>,
    /// The number of changes of the fields above.
    changes: u64,
}

/// Replaces `set` with `path`. Returns whether the set changed.
fn replace(set: &mut HashSet<NodeId>, path: &[NodeId]) -> bool {
    let next: HashSet<NodeId> = path.iter().copied().collect();
    let changed = *set != next;
    *set = next;
    changed
}

impl VirtualTree {
    /// Sets the hover path: the ids of the deepest hovered container and its ancestors. An empty
    /// path clears. Returns whether the set changed.
    pub fn set_hover_path(&mut self, path: &[NodeId]) -> bool {
        let changed = replace(&mut self.interaction.hover, path);
        self.interaction.changes += u64::from(changed);
        changed
    }

    /// Sets the pressed path, like [`Self::set_hover_path`].
    pub fn set_active_path(&mut self, path: &[NodeId]) -> bool {
        let changed = replace(&mut self.interaction.active, path);
        self.interaction.changes += u64::from(changed);
        changed
    }

    /// The change counter of the interaction state. It grows with every change of the hover path,
    /// the pressed path, the focused node, its indication and the popup.
    /// [`Self::generation`] leaves them out.
    #[must_use]
    pub fn interaction_generation(&self) -> u64 {
        self.interaction.changes
    }

    /// Sets the open popup of a `select`, or none. Returns whether the value changed.
    pub fn set_popup(&mut self, popup: Option<SelectPopup>) -> bool {
        let changed = self.interaction.popup != popup;
        self.interaction.popup = popup;
        self.interaction.changes += u64::from(changed);
        changed
    }

    /// The open popup of a `select`, if any.
    #[must_use]
    pub fn popup(&self) -> Option<SelectPopup> {
        self.interaction.popup
    }

    /// Whether `id` is a `select` with its popup open, or a `details` or `dialog` with `open`.
    #[must_use]
    pub fn is_open(&self, id: NodeId) -> bool {
        self.get(id).is_some_and(|node| {
            if node.is_html("select") {
                self.interaction
                    .popup
                    .is_some_and(|popup| popup.select == id)
            } else {
                (node.is_html("details") || node.is_html("dialog"))
                    && node.attributes.contains_key("open")
            }
        })
    }

    /// Whether `id` is on the hover path and is connected.
    #[must_use]
    pub fn is_hovered(&self, id: NodeId) -> bool {
        self.interaction.hover.contains(&id) && self.is_connected(id)
    }

    /// Whether `id` is on the pressed path and is connected.
    #[must_use]
    pub fn is_active(&self, id: NodeId) -> bool {
        self.interaction.active.contains(&id) && self.is_connected(id)
    }

    /// Sets the focused node, or none. Another node clears the indication. Returns whether the
    /// value changed.
    pub fn set_focus(&mut self, node: Option<NodeId>) -> bool {
        let changed = self.interaction.focus != node;
        if changed {
            self.interaction.focus_indicated = false;
        }
        self.interaction.focus = node;
        self.interaction.changes += u64::from(changed);
        changed
    }

    /// Sets whether the focus of the focused node is indicated. With no focused node it stays
    /// false. Returns whether the indication changed.
    pub fn set_focus_indicated(&mut self, indicated: bool) -> bool {
        let indicated = indicated && self.interaction.focus.is_some();
        let changed = self.interaction.focus_indicated != indicated;
        self.interaction.focus_indicated = indicated;
        self.interaction.changes += u64::from(changed);
        changed
    }

    /// Whether `id` is the focused node, connected, and its focus is indicated.
    #[must_use]
    pub fn is_focus_indicated(&self, id: NodeId) -> bool {
        self.interaction.focus_indicated && self.is_focused(id)
    }

    /// Whether `id` is the focused node and is connected.
    #[must_use]
    pub fn is_focused(&self, id: NodeId) -> bool {
        self.interaction.focus == Some(id) && self.is_connected(id)
    }

    /// The control state of `id`, `None` before it was set.
    #[must_use]
    pub fn control_state(&self, id: NodeId) -> Option<&ControlState> {
        self.get(id)?.control.as_ref()
    }

    /// The value of the control `id`, empty before its first use.
    #[must_use]
    pub fn control_value(&self, id: NodeId) -> &str {
        self.control_state(id).map_or("", ControlState::value)
    }

    /// Sets the value of the control `id` and whether the change was a user edit. Returns whether
    /// either changed. A change counts as a change of the tree.
    pub fn set_control_value(&mut self, id: NodeId, value: &str, user_edit: bool) -> bool {
        self.change_control(id, |state| {
            let changed = state.value != value || state.user_edit != user_edit;
            if changed {
                value.clone_into(&mut state.value);
                state.user_edit = user_edit;
            }
            changed
        })
    }

    /// Sets whether the user has validity on the control `id`. Returns whether it changed.
    pub fn set_user_validity(&mut self, id: NodeId, user_validity: bool) -> bool {
        self.change_control(id, |state| {
            let changed = state.user_validity != user_validity;
            state.user_validity = user_validity;
            changed
        })
    }

    /// The checkedness of `id`, false before it was set.
    #[must_use]
    pub fn checkedness(&self, id: NodeId) -> bool {
        self.control_state(id)
            .is_some_and(|state| state.check.checked)
    }

    /// The indeterminateness of `id`, false before it was set.
    #[must_use]
    pub fn indeterminate(&self, id: NodeId) -> bool {
        self.control_state(id)
            .is_some_and(|state| state.check.indeterminate)
    }

    /// Whether the dirty checkedness flag of `id` is true.
    #[must_use]
    pub fn has_dirty_checkedness(&self, id: NodeId) -> bool {
        self.control_state(id)
            .is_some_and(|state| state.check.dirty)
    }

    /// Sets the checkedness of `id`, and its dirty checkedness flag when `dirty`. A true value
    /// unchecks the other members of the radio button group of a Radio. Returns whether the
    /// checkedness changed. A change counts as a change of the tree.
    pub fn set_checkedness(&mut self, id: NodeId, checked: bool, dirty: bool) -> bool {
        let changed = self.change_control(id, |state| {
            state.check.dirty |= dirty;
            std::mem::replace(&mut state.check.checked, checked) != checked
        });
        // The key is read here, since the Radio may leave its group before the drain.
        if changed && let Some(key) = radio_key(self, id) {
            if checked {
                self.checked_changes.checked.insert(key);
            } else {
                self.checked_changes.unchecked.insert((key, id));
            }
        }
        if checked {
            self.settle_group_of(id);
        } else {
            self.checked_radios.remove(&id);
        }
        changed
    }

    /// Takes the checkedness changes recorded since the last call.
    pub fn take_checked_changes(&mut self) -> CheckedChanges {
        std::mem::take(&mut self.checked_changes)
    }

    /// Clears the dirty checkedness flag of `id` and sets its checkedness to the presence of
    /// `checked`.
    pub fn reset_checkedness(&mut self, id: NodeId) {
        self.reset_to_attribute(id, "checked");
    }

    /// [`reset_checkedness`](Self::reset_checkedness) for an `option`, whose attribute is
    /// `selected`.
    pub(crate) fn reset_selectedness(&mut self, id: NodeId) {
        self.reset_to_attribute(id, "selected");
    }

    fn reset_to_attribute(&mut self, id: NodeId, attribute: &str) {
        let checked = self
            .get(id)
            .is_some_and(|node| node.attributes.contains_key(attribute));
        if let Some(state) = self.nodes.get_mut(&id).and_then(|n| n.control.as_mut()) {
            state.check.dirty = false;
        }
        self.set_checkedness(id, checked, false);
    }

    /// Sets the indeterminateness of `id`. Returns whether it changed. A change counts as a change
    /// of the tree.
    pub fn set_indeterminate(&mut self, id: NodeId, indeterminate: bool) -> bool {
        self.change_control(id, |state| {
            std::mem::replace(&mut state.check.indeterminate, indeterminate) != indeterminate
        })
    }

    /// Sets the custom validity message of the control `id`, with each line break turned into LF.
    /// Returns whether it changed. A change counts as a change of the tree.
    pub fn set_custom_validity(&mut self, id: NodeId, message: &str) -> bool {
        let message = crate::input_text::normalized(message);
        self.change_control(id, |state| {
            let changed = state.custom_validity != message;
            if changed {
                state.custom_validity = message;
            }
            changed
        })
    }

    /// Runs `change` on the control state of `id`, made on demand. A change that reports no
    /// change leaves the generation alone.
    fn change_control(
        &mut self,
        id: NodeId,
        change: impl FnOnce(&mut ControlState) -> bool,
    ) -> bool {
        let Some(node) = self.nodes.get_mut(&id) else {
            return false;
        };
        let changed = change(node.control.get_or_insert_with(ControlState::default));
        if changed {
            self.generation += 1;
        }
        changed
    }

    /// Whether `id` is the focused node or an ancestor of it, and the focused node is connected.
    #[must_use]
    pub fn is_focus_within(&self, id: NodeId) -> bool {
        self.interaction
            .focus
            .is_some_and(|focus| self.is_connected(focus) && self.ancestors(focus).any(|a| a == id))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::tests::Fixture;

    /// `root > card > input`.
    struct Scene {
        f: Fixture,
        card: NodeId,
        input: NodeId,
    }

    fn scene() -> Scene {
        let mut f = Fixture::new();
        let card = f.add(f.root, "div", "card");
        let input = f.add(card, "input", "input");
        Scene { f, card, input }
    }

    /// A connected Radio `input` with the `name` `g` under `parent`.
    fn radio(parent: NodeId, f: &mut Fixture, id: &str) -> NodeId {
        let radio = f.add(parent, "input", id);
        f.tree.set_attribute(radio, "type", "radio").unwrap();
        f.tree.set_attribute(radio, "name", "g").unwrap();
        radio
    }

    /// The names of the groups in `checked` and the Radios in `unchecked`.
    fn drained(tree: &mut VirtualTree) -> (Vec<RadioKey>, Vec<(RadioKey, NodeId)>) {
        let changes = tree.take_checked_changes();
        (
            changes.checked.into_iter().collect(),
            changes.unchecked.into_iter().collect(),
        )
    }

    fn key(owner: Option<NodeId>) -> RadioKey {
        (owner, "g".to_owned())
    }

    #[rstest]
    #[case::a_select_with_its_popup("select", &[], true, true)]
    #[case::a_select_without_its_popup("select", &["open"], false, false)]
    #[case::an_open_details("details", &["open"], false, true)]
    #[case::an_open_dialog("dialog", &["open"], false, true)]
    #[case::a_closed_details("details", &[], false, false)]
    #[case::another_element_with_open("div", &["open"], false, false)]
    fn a_node_is_open_by_its_popup_or_its_open_attribute(
        #[case] tag: &str,
        #[case] attributes: &[&str],
        #[case] popup: bool,
        #[case] want: bool,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_node(tag).unwrap();
        for &name in attributes {
            tree.set_attribute(id, name, "").unwrap();
        }
        tree.set_popup(popup.then_some(SelectPopup {
            select: id,
            highlighted: None,
            pending: None,
        }));

        assert_eq!(tree.is_open(id), want);
    }

    #[rstest]
    #[case::the_setter(|tree: &mut VirtualTree, id| {
        tree.set_checkedness(id, true, true);
    })]
    #[case::the_attribute(|tree: &mut VirtualTree, id| {
        tree.set_attribute(id, "checked", "").unwrap();
    })]
    fn a_radio_that_becomes_checked_records_its_group(#[case] check: fn(&mut VirtualTree, NodeId)) {
        let mut f = Fixture::new();
        let a = radio(f.root, &mut f, "a");

        check(&mut f.tree, a);

        assert_eq!(drained(&mut f.tree), (vec![key(None)], vec![]));
    }

    #[test]
    fn a_radio_the_group_unchecks_is_recorded_with_its_group() {
        let mut f = Fixture::new();
        let a = radio(f.root, &mut f, "a");
        let b = radio(f.root, &mut f, "b");
        f.tree.set_checkedness(a, true, true);
        f.tree.take_checked_changes();

        f.tree.set_checkedness(b, true, true);

        assert_eq!(
            drained(&mut f.tree),
            (vec![key(None)], vec![(key(None), a)])
        );
    }

    #[rstest]
    #[case::moved_to_another_form("form", "f2")]
    #[case::renamed("name", "h")]
    fn a_change_keeps_the_group_the_radio_was_in(#[case] attribute: &str, #[case] value: &str) {
        let mut f = Fixture::new();
        let f1 = f.add(f.root, "form", "f1");
        f.add(f.root, "form", "f2");
        let a = radio(f1, &mut f, "a");
        f.tree.set_checkedness(a, true, true);

        f.tree.set_attribute(a, attribute, value).unwrap();

        assert_eq!(drained(&mut f.tree), (vec![key(Some(f1))], vec![]));
    }

    #[test]
    fn several_checks_in_one_group_record_it_once_until_the_drain() {
        let mut f = Fixture::new();
        let ids = ["a", "b", "c"].map(|id| radio(f.root, &mut f, id));

        for id in ids {
            f.tree.set_checkedness(id, true, true);
        }

        assert_eq!(drained(&mut f.tree).0, [key(None)]);
        assert_eq!(drained(&mut f.tree), (vec![], vec![]));
    }

    #[rstest]
    #[case::the_same_value(&[("type", "radio"), ("name", "g")], true, false)]
    #[case::a_checkbox(&[("type", "checkbox"), ("name", "g")], true, true)]
    #[case::a_radio_with_no_name(&[("type", "radio")], true, true)]
    #[case::a_radio_outside_the_document(&[("type", "radio"), ("name", "g")], false, true)]
    fn a_write_with_no_group_change_records_nothing(
        #[case] attributes: &[(&str, &str)],
        #[case] connected: bool,
        #[case] checked: bool,
    ) {
        let mut f = Fixture::new();
        let a = crate::tests::node(&mut f.tree, "input");
        for &(name, value) in attributes {
            f.tree.set_attribute(a, name, value).unwrap();
        }
        if connected {
            f.tree.append_child(f.root, a).unwrap();
        }

        f.tree.set_checkedness(a, checked, true);

        assert_eq!(drained(&mut f.tree), (vec![], vec![]));
    }

    #[rstest]
    #[case::a_first_node(None, Some(1), true)]
    #[case::the_same_node(Some(1), Some(1), false)]
    #[case::another_node(Some(1), Some(2), true)]
    #[case::none_again(None, None, false)]
    fn set_focus_reports_whether_the_value_changed(
        #[case] before: Option<NodeId>,
        #[case] after: Option<NodeId>,
        #[case] expected: bool,
    ) {
        let mut tree = VirtualTree::new();
        tree.set_focus(before);

        assert_eq!(tree.set_focus(after), expected);
    }

    #[test]
    fn a_focused_node_of_a_tree_without_a_document_matches() {
        let mut tree = VirtualTree::new();
        let node = tree.create_node("input").unwrap();
        tree.set_focus(Some(node));

        assert!(tree.is_focused(node));
        assert!(tree.is_focus_within(node));
    }

    #[test]
    fn a_destroyed_focused_node_is_not_focused_under_a_document() {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));
        s.f.tree.destroy_node(s.input);

        assert!(!s.f.tree.is_focused(s.input));
        assert!(!s.f.tree.is_focus_within(s.card));
    }

    #[rstest]
    #[case::a_new_value("", false, "a", false, true)]
    #[case::the_same_value("a", false, "a", false, false)]
    #[case::the_same_value_by_the_user("a", false, "a", true, true)]
    #[case::another_value("a", true, "b", true, true)]
    #[case::empty_before_first_use("", false, "", false, false)]
    fn set_control_value_reports_whether_the_state_changed(
        #[case] value: &str,
        #[case] user_edit: bool,
        #[case] next: &str,
        #[case] next_user_edit: bool,
        #[case] expected: bool,
    ) {
        let mut s = scene();
        s.f.tree.set_control_value(s.input, value, user_edit);

        assert_eq!(
            s.f.tree.set_control_value(s.input, next, next_user_edit),
            expected
        );
        assert_eq!(s.f.tree.control_value(s.input), next);
    }

    #[test]
    fn set_user_validity_reports_whether_it_changed() {
        let mut s = scene();

        assert!(s.f.tree.set_user_validity(s.input, true));
        assert!(!s.f.tree.set_user_validity(s.input, true));
        assert!(s.f.tree.control_state(s.input).unwrap().has_user_validity());
    }

    #[test]
    fn a_control_write_changes_the_generation_only_when_it_changed() {
        let mut s = scene();
        s.f.tree.set_control_value(s.input, "a", true);
        let before = s.f.tree.generation();

        s.f.tree.set_control_value(s.input, "a", true);
        assert_eq!(s.f.tree.generation(), before);

        s.f.tree.set_control_value(s.input, "b", true);
        assert!(s.f.tree.generation() > before);
    }

    #[rstest]
    #[case::indeterminateness(VirtualTree::set_indeterminate)]
    #[case::checkedness(|tree: &mut VirtualTree, id, value| tree.set_checkedness(id, value, true))]
    fn a_checkedness_or_indeterminate_write_changes_the_generation_only_for_a_new_value(
        #[case] write: fn(&mut VirtualTree, NodeId, bool) -> bool,
    ) {
        let mut s = scene();
        write(&mut s.f.tree, s.input, true);
        let before = s.f.tree.generation();

        assert!(!write(&mut s.f.tree, s.input, true));
        assert_eq!(s.f.tree.generation(), before);
        assert!(write(&mut s.f.tree, s.input, false));
        assert!(s.f.tree.generation() > before);
    }

    #[test]
    fn a_control_write_to_an_unknown_node_changes_nothing() {
        let mut tree = VirtualTree::new();

        assert!(!tree.set_control_value(9, "a", true));
        assert!(!tree.set_user_validity(9, true));
        assert_eq!(tree.control_value(9), "");
    }

    #[test]
    fn a_freed_node_drops_its_control_state() {
        let mut s = scene();
        s.f.tree.set_control_value(s.input, "a", true);
        s.f.tree.destroy_node(s.input);

        assert!(s.f.tree.control_state(s.input).is_none());
    }

    #[test]
    fn a_clone_has_no_control_state() {
        let mut s = scene();
        s.f.tree.set_control_value(s.input, "a", true);
        let copy = s.f.tree.clone_subtree(s.input, false).unwrap()[0].1;

        assert!(s.f.tree.control_state(copy).is_none());
    }

    #[rstest]
    #[case::a_first_message("", "a", true, "a")]
    #[case::the_same_message("a", "a", false, "a")]
    #[case::another_message("a", "b", true, "b")]
    #[case::cleared("a", "", true, "")]
    #[case::crlf_as_lf("", "a\r\nb", true, "a\nb")]
    #[case::cr_as_lf("", "a\rb", true, "a\nb")]
    #[case::crlf_over_the_stored_lf("a\nb", "a\r\nb", false, "a\nb")]
    fn set_custom_validity_reports_whether_the_stored_text_changed(
        #[case] before: &str,
        #[case] message: &str,
        #[case] expected: bool,
        #[case] stored: &str,
    ) {
        let mut s = scene();
        s.f.tree.set_custom_validity(s.input, before);

        assert_eq!(s.f.tree.set_custom_validity(s.input, message), expected);
        assert_eq!(
            s.f.tree.control_state(s.input).unwrap().custom_validity(),
            stored
        );
    }

    #[test]
    fn a_custom_validity_write_changes_the_generation_only_when_it_changed() {
        let mut s = scene();
        s.f.tree.set_custom_validity(s.input, "a");
        let before = s.f.tree.generation();

        s.f.tree.set_custom_validity(s.input, "a");
        assert_eq!(s.f.tree.generation(), before);

        s.f.tree.set_custom_validity(s.input, "b");
        assert!(s.f.tree.generation() > before);
    }

    #[rstest]
    #[case::indicating(false, true, true)]
    #[case::indicating_again(true, true, false)]
    #[case::clearing(true, false, true)]
    #[case::clearing_again(false, false, false)]
    fn set_focus_indicated_reports_whether_the_indication_changed(
        #[case] before: bool,
        #[case] after: bool,
        #[case] expected: bool,
    ) {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));
        s.f.tree.set_focus_indicated(before);

        assert_eq!(s.f.tree.set_focus_indicated(after), expected);
    }

    #[test]
    fn set_focus_indicated_without_a_focused_node_changes_nothing() {
        let mut s = scene();

        assert!(!s.f.tree.set_focus_indicated(true));
        s.f.tree.set_focus(Some(s.input));
        assert!(!s.f.tree.is_focus_indicated(s.input));
    }

    #[test]
    fn set_focus_to_another_node_clears_the_indication() {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));
        s.f.tree.set_focus_indicated(true);
        s.f.tree.set_focus(Some(s.card));

        assert!(!s.f.tree.is_focus_indicated(s.card));
        s.f.tree.set_focus(Some(s.input));
        assert!(!s.f.tree.is_focus_indicated(s.input));
    }

    #[test]
    fn set_focus_to_the_same_node_keeps_the_indication() {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));
        s.f.tree.set_focus_indicated(true);
        s.f.tree.set_focus(Some(s.input));

        assert!(s.f.tree.is_focus_indicated(s.input));
    }

    #[test]
    fn only_the_indicated_focused_node_is_focus_indicated() {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));
        assert!(!s.f.tree.is_focus_indicated(s.input));

        s.f.tree.set_focus_indicated(true);
        assert!(s.f.tree.is_focus_indicated(s.input));
        assert!(!s.f.tree.is_focus_indicated(s.card));
    }

    #[test]
    fn a_destroyed_indicated_node_is_not_focus_indicated_under_a_document() {
        let mut s = scene();
        s.f.tree.set_focus(Some(s.input));
        s.f.tree.set_focus_indicated(true);
        s.f.tree.destroy_node(s.input);

        assert!(!s.f.tree.is_focus_indicated(s.input));
    }

    #[rstest]
    #[case::a_first_path(&[], &[1, 2], true)]
    #[case::the_same_path(&[1, 2], &[1, 2], false)]
    #[case::the_same_ids_reordered(&[1, 2], &[2, 1], false)]
    #[case::another_path(&[1, 2], &[1, 3], true)]
    #[case::cleared(&[1, 2], &[], true)]
    #[case::empty_again(&[], &[], false)]
    fn the_path_setters_report_whether_the_set_changed(
        #[case] before: &[NodeId],
        #[case] after: &[NodeId],
        #[case] expected: bool,
        #[values(VirtualTree::set_hover_path, VirtualTree::set_active_path)] set: fn(
            &mut VirtualTree,
            &[NodeId],
        )
            -> bool,
    ) {
        let mut tree = VirtualTree::new();
        set(&mut tree, before);

        assert_eq!(set(&mut tree, after), expected);
    }

    #[rstest]
    #[case::a_hover_path(|tree: &mut VirtualTree| tree.set_hover_path(&[1]), true)]
    #[case::the_same_hover_path(|tree: &mut VirtualTree| tree.set_hover_path(&[]), false)]
    #[case::a_pressed_path(|tree: &mut VirtualTree| tree.set_active_path(&[1]), true)]
    #[case::the_same_pressed_path(|tree: &mut VirtualTree| tree.set_active_path(&[]), false)]
    #[case::another_focus(|tree: &mut VirtualTree| tree.set_focus(Some(1)), true)]
    #[case::the_same_focus(|tree: &mut VirtualTree| tree.set_focus(Some(7)), false)]
    #[case::an_indication(|tree: &mut VirtualTree| tree.set_focus_indicated(true), true)]
    #[case::the_same_indication(|tree: &mut VirtualTree| tree.set_focus_indicated(false), false)]
    #[case::a_popup(
        |tree: &mut VirtualTree| tree.set_popup(Some(SelectPopup {
            select: 1,
            highlighted: None,
            pending: None,
        })),
        true
    )]
    #[case::the_same_popup(|tree: &mut VirtualTree| tree.set_popup(None), false)]
    fn the_interaction_generation_grows_only_with_a_change(
        #[case] write: fn(&mut VirtualTree) -> bool,
        #[case] grows: bool,
    ) {
        let mut tree = VirtualTree::new();
        tree.set_focus(Some(7));
        let before = tree.interaction_generation();

        write(&mut tree);

        assert_eq!(tree.interaction_generation() > before, grows);
    }
}
