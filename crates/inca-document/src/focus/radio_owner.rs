// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The drops of the member focused last when it leaves its radio button group through the tree.

use inca_node::form::form_owner;
use inca_node::{NodeId, VirtualTree};

use super::{FocusModel, PendingFocus, RadioMemory};

impl RadioMemory {
    /// Drops the members that `gone` names.
    pub(super) fn drop_members(&mut self, gone: impl Fn(NodeId) -> bool) {
        self.radio_focused.retain(|_, &mut node| !gone(node));
    }
}

impl FocusModel {
    /// Drops each member focused last whose form owner is no longer the one of its group, and keeps
    /// a queued request from recording a node whose form owner changed since it was queued.
    pub(crate) fn recheck_radio_owners(&mut self, tree: &VirtualTree) {
        self.radio
            .radio_focused
            .retain(|key, &mut node| form_owner(tree, node) == key.0);
        let queued = self.pending.len();
        let moved: Vec<NodeId> = self
            .radio
            .queued_owners
            .iter()
            .filter(|&(&node, &owner)| form_owner(tree, node) != owner)
            .map(|(&node, _)| node)
            .collect();
        for node in moved {
            self.radio.invalidate(node, queued);
        }
    }

    /// Notes the form owner of each node of the request queued last.
    pub(crate) fn note_queued_owners(&mut self, tree: &VirtualTree) {
        let targets = self.pending.back().map_or(&[][..], PendingFocus::targets);
        for &node in targets {
            self.radio
                .queued_owners
                .insert(node, form_owner(tree, node));
        }
    }

    /// Drops `node` as a member focused last, and keeps a queued request from recording it.
    pub(super) fn drop_radio_member(&mut self, node: NodeId) {
        self.radio.drop_members(|member| member == node);
        let queued = self.pending.len();
        if self
            .pending
            .iter()
            .flat_map(PendingFocus::targets)
            .any(|&target| target == node)
        {
            self.radio.invalidate(node, queued);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::{BODY, RecordingView, Shown, radios};
    use rstest::rstest;

    /// The stops that Tab enters the group at, forward and backward, each after its own `arrange`.
    fn stops(arrange: impl Fn() -> Shown) -> [String; 2] {
        [false, true].map(|backward| arrange().enter(backward).to_owned())
    }

    fn set(shown: &mut Shown, name: &str, key: &str, value: &str) {
        let id = shown.id(name);
        shown.document.set_attribute(id, key, value).unwrap();
    }

    fn unset(shown: &mut Shown, name: &str, key: &str) {
        let id = shown.id(name);
        shown.document.remove_attribute(id, key).unwrap();
    }

    #[rstest]
    #[case::freed(|s: &mut Shown| {
        let second = s.id("r2");
        let _ = s
            .document
            .destroy_node(&mut RecordingView::default(), second);
    })]
    #[case::removed_and_put_back(|s: &mut Shown| {
        let (second, third) = (s.id("r2"), s.id("r3"));
        let view = RecordingView::default();
        s.document.remove_child(&view, BODY, second).unwrap();
        s.document
            .insert_before(&view, BODY, second, Some(third))
            .unwrap();
    })]
    #[case::name_removed_and_set(|s: &mut Shown| {
        unset(s, "r2", "name");
        set(s, "r2", "name", "g");
    })]
    #[case::moved_to_a_form_and_back(|s: &mut Shown| {
        set(s, "r2", "form", "other");
        unset(s, "r2", "form");
    })]
    fn a_member_that_leaves_its_group_is_forgotten(#[case] leave: fn(&mut Shown)) {
        let arrange = || {
            let markup = radios(["", "", ""]) + "<form id=other></form>";
            let mut shown = Shown::new(&markup);
            shown.focus("r2");
            shown.focus("z");
            leave(&mut shown);
            shown
        };

        let [forward, backward] = stops(arrange);

        assert_eq!((forward.as_str(), backward.as_str()), ("r1", "r3"));
    }

    #[test]
    fn a_focused_member_that_is_removed_and_put_back_stays_forgotten() {
        let arrange = || {
            let mut shown = Shown::new(&radios(["", "", ""]));
            shown.focus("r2");
            let (second, third) = (shown.id("r2"), shown.id("r3"));
            let view = RecordingView::default();
            shown.document.remove_child(&view, BODY, second).unwrap();
            shown
                .document
                .insert_before(&view, BODY, second, Some(third))
                .unwrap();
            shown.frame();
            shown
        };

        let [forward, backward] = stops(arrange);

        assert_eq!((forward.as_str(), backward.as_str()), ("r1", "r3"));
    }

    #[test]
    fn a_press_on_a_member_whose_focus_a_tree_change_released_focuses_and_records_it() {
        let arrange = || {
            let mut shown = Shown::new(&radios(["", "", ""]));
            shown.focus("r2");
            let (second, third) = (shown.id("r2"), shown.id("r3"));
            let view = RecordingView::default();
            shown.document.remove_child(&view, BODY, second).unwrap();
            shown
                .document
                .insert_before(&view, BODY, second, Some(third))
                .unwrap();
            shown
                .document
                .press_start(second, BODY, Some(second), false);
            shown.frame();
            shown
        };

        let shown = arrange();
        assert_eq!(shown.window.focus, Some(shown.id("r2")));

        let [forward, backward] = stops(arrange);

        assert_eq!((forward.as_str(), backward.as_str()), ("r2", "r2"));
    }

    #[test]
    fn a_freed_element_that_changes_the_form_owner_of_a_member_drops_it() {
        let arrange = || {
            let markup =
                radios(["form=f", "form=f", "form=f"]) + "<div id=f></div><form id=f></form>";
            let mut shown = Shown::new(&markup);
            shown.focus("r2");
            shown.focus("z");
            let tree = shown.document.tree();
            let div = tree
                .get(BODY)
                .unwrap()
                .children()
                .iter()
                .copied()
                .find(|&child| tree.get(child).unwrap().is_html("div"))
                .unwrap();
            let form = shown.id("f");
            for id in [div, form] {
                let _ = shown
                    .document
                    .destroy_node(&mut RecordingView::default(), id);
            }
            shown
        };

        let [forward, backward] = stops(arrange);

        assert_eq!((forward.as_str(), backward.as_str()), ("r1", "r3"));
    }

    /// `r1` to `r3` in the form `k`, `r2` by its `form` attribute, and `s1` in another form.
    const TWO_FORMS: &str = concat!(
        "<input id=a><form id=k><input type=radio name=g id=r1>",
        "<input type=radio name=g id=r2 form=k><input type=radio name=g id=r3></form>",
        "<form id=q><input type=radio name=g id=s1></form><input id=z>"
    );

    /// Gives the `id` `k` to the second form, which `r2` then belongs to.
    fn swap_ids(shown: &mut Shown) {
        set(shown, "k", "id", "x");
        set(shown, "q", "id", "k");
    }

    #[test]
    fn a_member_moved_by_the_ids_is_no_stop_of_the_group_it_reaches() {
        let mut shown = Shown::new(TWO_FORMS);
        shown.focus("r2");
        swap_ids(&mut shown);
        shown.focus("r3");

        assert_eq!(shown.tab(false), "s1");
    }

    #[test]
    fn a_member_moved_and_moved_back_by_the_ids_is_forgotten() {
        let mut shown = Shown::new(TWO_FORMS);
        shown.focus("r2");
        swap_ids(&mut shown);
        set(&mut shown, "q", "id", "q");
        set(&mut shown, "k", "id", "k");

        assert_eq!(shown.enter(false), "r1");
    }

    /// The form `k` and the radios outside it that name it, with `r2` focused.
    fn outside_the_form() -> Shown {
        let mut shown = Shown::new(concat!(
            "<input id=a><form id=k></form><input type=radio name=g id=r1 form=k>",
            "<input type=radio name=g id=r2 form=k><input type=radio name=g id=r3 form=k>",
            "<input id=z>"
        ));
        shown.focus("r2");
        shown
    }

    #[test]
    fn an_inserted_element_with_the_id_of_the_form_drops_the_member() {
        let mut shown = outside_the_form();
        let view = RecordingView::default();
        let other = shown.document.create_node("div").unwrap();
        shown.document.set_attribute(other, "id", "k").unwrap();
        let form = shown.id("k");
        shown
            .document
            .insert_before(&view, BODY, other, Some(form))
            .unwrap();
        shown.document.remove_child(&view, BODY, other).unwrap();

        assert_eq!(shown.enter(false), "r1");
    }

    #[test]
    fn a_removed_form_drops_the_member_that_names_it() {
        let mut shown = outside_the_form();
        let view = RecordingView::default();
        let (form, first) = (shown.id("k"), shown.id("r1"));
        shown.document.remove_child(&view, BODY, form).unwrap();
        shown
            .document
            .insert_before(&view, BODY, form, Some(first))
            .unwrap();

        assert_eq!(shown.enter(false), "r1");
    }

    #[test]
    fn an_id_write_that_changes_no_form_owner_keeps_the_member() {
        let mut shown = outside_the_form();
        set(&mut shown, "a", "id", "other");

        assert_eq!(shown.enter(false), "r2");
    }

    #[test]
    fn a_member_whose_form_lost_its_id_is_a_stop_of_its_own() {
        let mut shown = Shown::new(concat!(
            "<input id=a><form id=k><input type=radio name=g id=r1>",
            "<input type=radio name=g id=r2 form=k>",
            "<input type=radio name=g id=r3 checked></form>"
        ));
        set(&mut shown, "k", "id", "x");
        shown.focus("a");

        assert_eq!(shown.tab(false), "r2");
    }

    #[test]
    fn a_name_write_of_the_same_value_drops_the_member() {
        let mut shown = Shown::new(&radios(["", "", ""]));
        shown.focus("r2");
        set(&mut shown, "r2", "name", "g");

        assert_eq!(shown.enter(false), "r1");
    }

    #[rstest]
    #[case::absent_form_removed("r3", |s: &mut Shown| unset(s, "r3", "form"))]
    #[case::same_value("r2", |s: &mut Shown| set(s, "r2", "form", "k"))]
    #[case::removed("r2", |s: &mut Shown| unset(s, "r2", "form"))]
    #[case::added("r3", |s: &mut Shown| set(s, "r3", "form", "k"))]
    fn a_form_write_that_keeps_the_owner_keeps_the_member(
        #[case] member: &str,
        #[case] write: fn(&mut Shown),
    ) {
        let mut shown = Shown::new(TWO_FORMS);
        shown.focus(member);
        write(&mut shown);

        assert_eq!(shown.enter(false), member);
    }

    #[rstest]
    #[case::to_text_and_back(|s: &mut Shown| {
        set(s, "r2", "type", "text");
        set(s, "r2", "type", "radio");
    }, ["r1", "r3"])]
    #[case::to_text_and_back_across_frames(|s: &mut Shown| {
        for kind in ["text", "radio"] {
            set(s, "r2", "type", kind);
            s.frame();
            s.frame();
        }
    }, ["r1", "r3"])]
    #[case::to_text_and_back_after_focus_left(|s: &mut Shown| {
        s.focus("a");
        set(s, "r2", "type", "text");
        set(s, "r2", "type", "radio");
    }, ["r1", "r3"])]
    #[case::to_checkbox_and_back(|s: &mut Shown| {
        set(s, "r2", "type", "checkbox");
        set(s, "r2", "type", "radio");
    }, ["r1", "r3"])]
    #[case::removed_and_set(|s: &mut Shown| {
        unset(s, "r2", "type");
        set(s, "r2", "type", "radio");
    }, ["r1", "r3"])]
    #[case::same_value(|s: &mut Shown| set(s, "r2", "type", "radio"), ["r2", "r2"])]
    fn a_type_write_that_leaves_radio_drops_the_member(
        #[case] write: fn(&mut Shown),
        #[case] expected: [&str; 2],
    ) {
        let arrange = || {
            let mut shown = Shown::new(&radios(["", "", ""]));
            shown.focus("r2");
            write(&mut shown);
            shown
        };

        assert_eq!(stops(arrange), expected);
    }

    #[rstest]
    #[case::name_written(|s: &mut Shown| set(s, "r2", "name", "g"), ["r1", "r3"])]
    #[case::type_to_text_and_back(|s: &mut Shown| {
        set(s, "r2", "type", "text");
        set(s, "r2", "type", "radio");
    }, ["r1", "r3"])]
    #[case::moved_to_a_form_and_back(|s: &mut Shown| {
        set(s, "r2", "form", "other");
        unset(s, "r2", "form");
    }, ["r1", "r3"])]
    #[case::absent_form_removed(|s: &mut Shown| unset(s, "r2", "form"), ["r2", "r2"])]
    fn a_write_after_a_focus_of_the_same_turn_drops_only_a_moved_member(
        #[case] write: fn(&mut Shown),
        #[case] expected: [&str; 2],
    ) {
        let arrange = || {
            let markup = radios(["", "", ""]) + "<form id=other></form>";
            let mut shown = Shown::new(&markup);
            let second = shown.id("r2");
            shown.document.request_focus(second, false);
            write(&mut shown);
            shown.frame();
            shown
        };

        assert_eq!(stops(arrange), expected);
    }
}
