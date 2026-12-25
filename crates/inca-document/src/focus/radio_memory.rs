// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The member focused last of each radio button group, and the checkedness changes that drop it.

use std::collections::HashMap;
use std::slice;

use inca_node::form::{RadioKey, radio_key};
use inca_node::{NodeId, VirtualTree};
use inca_style::StyleCache;

use super::{FocusModel, PendingFocus};

/// What a Tab needs to know of the radio button groups.
#[derive(Debug, Default)]
pub(super) struct RadioMemory {
    /// The member focused last of each group, under the key of the group at that time.
    pub(super) radio_focused: HashMap<RadioKey, NodeId>,
    /// For each node, how many requests were queued when a change of checkedness or group made
    /// them stale for it. The requests before that position do not record the node.
    pub(super) unrecorded: HashMap<NodeId, usize>,
    /// The form owner that each node of a queued focus request had when it was queued.
    pub(super) queued_owners: HashMap<NodeId, Option<NodeId>>,
    /// The node that a Tab or arrow key recorded since the last frame.
    pub(super) planned: Option<NodeId>,
}

impl RadioMemory {
    /// Records `node` as the member focused last, when it is a member of a group.
    pub(super) fn record(&mut self, tree: &VirtualTree, node: NodeId) {
        if let Some(key) = radio_key(tree, node) {
            self.radio_focused.insert(key, node);
        }
    }

    /// Makes the `queued` requests so far stale for `node`.
    pub(super) fn invalidate(&mut self, node: NodeId, queued: usize) {
        let marker = self.unrecorded.entry(node).or_default();
        *marker = (*marker).max(queued);
    }

    /// Records the node that the request at `position` of the frame moved the focus onto.
    pub(super) fn record_moved(&mut self, tree: &VirtualTree, node: NodeId, position: usize) {
        // A Tab or arrow key recorded its member, and a change since may have dropped it.
        let stale = self
            .unrecorded
            .get(&node)
            .is_some_and(|&marker| position < marker);
        if Some(node) != self.planned && !stale {
            self.record(tree, node);
        }
    }
}

impl PendingFocus {
    /// The nodes that the request can focus.
    pub(super) fn targets(&self) -> &[NodeId] {
        match self {
            Self::Focus { node, .. } => slice::from_ref(node),
            Self::First { nodes, .. } => nodes,
            Self::Blur(_) => &[],
        }
    }
}

impl FocusModel {
    /// Records the node that a key moves the focus to, at the key.
    pub(super) fn record_planned(&mut self, tree: &VirtualTree, target: Option<NodeId>) {
        self.radio.planned = target;
        if let Some(node) = target {
            self.radio.record(tree, node);
        }
    }

    /// Drops the member focused last of the group `key`, and keeps the queued requests for its
    /// members from recording one.
    pub(crate) fn forget_radio_group(&mut self, tree: &VirtualTree, key: &RadioKey) {
        self.radio.radio_focused.remove(key);
        let queued = self.pending.len();
        for &node in self.pending.iter().flat_map(PendingFocus::targets) {
            if radio_key(tree, node).as_ref() == Some(key) {
                self.radio.invalidate(node, queued);
            }
        }
    }

    /// Calls [`Self::forget_radio_group`] when `node` is the member focused last of the group
    /// `key`, counting each queued request by the node it would focus.
    pub(crate) fn forget_if_remembered(
        &mut self,
        tree: &VirtualTree,
        cache: &StyleCache,
        key: &RadioKey,
        node: NodeId,
    ) {
        let queued = self
            .pending
            .iter()
            .rev()
            .filter_map(|request| {
                request
                    .targets()
                    .iter()
                    .copied()
                    .find(|&target| Self::tab_index_of(tree, cache, target).is_some())
            })
            .find(|&target| radio_key(tree, target).as_ref() == Some(key));
        if queued.or_else(|| self.radio.radio_focused.get(key).copied()) == Some(node) {
            self.forget_radio_group(tree, key);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::{BODY, RecordingView, Shown, radios};
    use rstest::rstest;

    /// The group `radios(extra)` with `r2` focused by an earlier turn.
    fn remembered(extra: [&str; 3]) -> Shown {
        let mut shown = Shown::new(&radios(extra));
        shown.focus("r2");
        shown
    }

    /// The stops that Tab enters the group at, forward and backward, each after its own `arrange`.
    fn stops(arrange: impl Fn() -> Shown) -> [String; 2] {
        [false, true].map(|backward| arrange().enter(backward).to_owned())
    }

    fn check(shown: &mut Shown, name: &str, checked: bool) {
        let id = shown.id(name);
        shown.document.set_checkedness(id, checked);
    }

    /// A click on `name` as far as its activation, canceled when `canceled`.
    fn click(shown: &mut Shown, name: &str, canceled: bool) {
        let id = shown.id(name);
        let before = shown.document.pre_activate_input(id, true).unwrap();
        if canceled {
            shown.document.cancel_input_activation(id, before);
        }
    }

    #[rstest]
    #[case::by_script(|s: &mut Shown| s.focus("z"))]
    #[case::by_a_press(|s: &mut Shown| {
        s.window.focus = Some(s.id("z"));
        s.frame();
    })]
    fn the_member_focused_last_stays_the_stop_after_focus_leaves(#[case] leave: fn(&mut Shown)) {
        let arrange = || {
            let mut shown = remembered(["", "", ""]);
            leave(&mut shown);
            shown
        };

        assert_eq!(stops(arrange), ["r2", "r2"]);
    }

    #[test]
    fn a_checked_member_beats_the_member_focused_last() {
        assert_eq!(stops(|| remembered(["", "", "checked"])), ["r3", "r3"]);
    }

    #[rstest]
    #[case::first(["checked disabled", "", ""])]
    #[case::last(["", "", "checked disabled"])]
    fn a_checked_disabled_member_leaves_the_member_focused_last(#[case] extra: [&str; 3]) {
        assert_eq!(stops(|| remembered(extra)), ["r2", "r2"]);
    }

    #[rstest]
    #[case::checked_attribute(["checked", "", ""], ["r1", "r1"])]
    #[case::none_checked(["", "", ""], ["r1", "r3"])]
    #[case::checked_disabled(["checked disabled", "", ""], ["r2", "r3"])]
    fn a_reset_that_changes_a_checkedness_drops_the_member(
        #[case] extra: [&str; 3],
        #[case] expected: [&str; 2],
    ) {
        let arrange = || {
            let markup = format!("<form id=f>{}</form>", radios(extra));
            let mut shown = Shown::new(&markup);
            shown.focus("r2");
            click(&mut shown, "r2", false);
            shown.frame();
            let form = shown.id("f");
            let _ = shown
                .document
                .reset_controls(&RecordingView::default(), form);
            shown
        };

        assert_eq!(stops(arrange), expected);
    }

    #[rstest]
    #[case::setter_on_the_member(["", "", ""], |s: &mut Shown| {
        check(s, "r2", true);
        check(s, "r2", false);
    }, ["r1", "r3"])]
    #[case::another_disabled_member_checked(["", "", "disabled"], |s: &mut Shown| {
        check(s, "r3", true);
    }, ["r1", "r2"])]
    #[case::member_checked_by_click_then_unchecked(["", "", ""], |s: &mut Shown| {
        click(s, "r2", false);
        s.frame();
        check(s, "r2", false);
    }, ["r1", "r3"])]
    #[case::another_member_unchecked(["checked", "", ""], |s: &mut Shown| {
        check(s, "r1", false);
    }, ["r2", "r2"])]
    #[case::write_of_the_same_value(["", "", ""], |s: &mut Shown| {
        check(s, "r3", false);
    }, ["r2", "r2"])]
    #[case::checked_attribute_set_and_removed(["", "", ""], |s: &mut Shown| {
        let third = s.id("r3");
        s.document.set_attribute(third, "checked", "").unwrap();
        s.document.remove_attribute(third, "checked").unwrap();
    }, ["r1", "r3"])]
    #[case::canceled_activation_of_another(["", "", ""], |s: &mut Shown| {
        click(s, "r3", true);
    }, ["r1", "r3"])]
    #[case::reset_without_a_change(["", "", ""], |s: &mut Shown| {
        for name in ["r1", "r2", "r3"] {
            let id = s.id(name);
            s.document.reset_input(id);
        }
    }, ["r2", "r2"])]
    #[case::other_attribute(["", "", ""], |s: &mut Shown| {
        let second = s.id("r2");
        s.document.set_attribute(second, "title", "t").unwrap();
    }, ["r2", "r2"])]
    fn a_change_after_the_member_took_focus_drops_only_a_stale_member(
        #[case] extra: [&str; 3],
        #[case] change: fn(&mut Shown),
        #[case] expected: [&str; 2],
    ) {
        let arrange = || {
            let mut shown = remembered(extra);
            change(&mut shown);
            shown
        };

        assert_eq!(stops(arrange), expected);
    }

    #[test]
    fn a_group_rule_that_unchecks_another_member_keeps_the_member() {
        let arrange = || {
            let mut shown = remembered(["checked", "", ""]);
            let inserted = shown.document.create_node("input").unwrap();
            for (key, value) in [
                ("type", "radio"),
                ("name", "g"),
                ("checked", ""),
                ("disabled", ""),
            ] {
                shown.document.set_attribute(inserted, key, value).unwrap();
            }
            let after = shown.id("z");
            shown
                .document
                .insert_before(&RecordingView::default(), BODY, inserted, Some(after))
                .unwrap();
            shown
        };

        assert_eq!(stops(arrange), ["r2", "r2"]);
    }

    #[rstest]
    #[case::the_focused_member_unchecked(["", "checked", ""], "r2", "r2", ["r1", "r3"])]
    #[case::another_member_unchecked(["checked", "", ""], "r1", "r2", ["r2", "r2"])]
    fn an_uncheck_after_a_focus_of_the_same_turn_drops_only_that_member(
        #[case] extra: [&str; 3],
        #[case] unchecked: &str,
        #[case] focused: &str,
        #[case] expected: [&str; 2],
    ) {
        let arrange = || {
            let mut shown = Shown::new(&radios(extra));
            if focused != unchecked {
                shown.focus(unchecked);
            }
            let id = shown.id(focused);
            shown.document.request_focus(id, false);
            check(&mut shown, unchecked, false);
            shown.frame();
            shown
        };

        assert_eq!(stops(arrange), expected);
    }

    #[test]
    fn an_uncheck_with_no_member_focused_keeps_every_member() {
        let arrange = || {
            let mut shown = Shown::new(&radios(["checked", "", ""]));
            check(&mut shown, "r1", false);
            shown
        };

        assert_eq!(stops(arrange), ["r1", "r3"]);
    }

    #[test]
    fn a_change_in_another_group_keeps_the_member() {
        let arrange = || {
            let markup = radios(["", "", ""]) + "<input type=radio name=h id=h1>";
            let mut shown = Shown::new(&markup);
            shown.focus("r2");
            check(&mut shown, "h1", true);
            shown
        };

        assert_eq!(stops(arrange), ["r2", "r2"]);
    }

    #[test]
    fn a_radio_outside_the_document_drops_no_member() {
        let arrange = || {
            let mut shown = remembered(["", "", ""]);
            let outside = shown.document.create_node("input").unwrap();
            for (key, value) in [("type", "radio"), ("name", "g")] {
                shown.document.set_attribute(outside, key, value).unwrap();
            }
            shown.document.set_checkedness(outside, true);
            shown
        };

        assert_eq!(stops(arrange), ["r2", "r2"]);
    }

    #[rstest]
    #[case::removed("h", false, |s: &mut Shown| {
        let third = s.id("r3");
        s.document
            .remove_child(&RecordingView::default(), BODY, third)
            .unwrap();
    })]
    #[case::renamed("h", false, |s: &mut Shown| {
        let third = s.id("r3");
        s.document.set_attribute(third, "name", "h").unwrap();
    })]
    #[case::given_a_form("g", true, |s: &mut Shown| {
        let third = s.id("r3");
        s.document.set_attribute(third, "form", "f2").unwrap();
    })]
    #[case::turned_to_text("h", false, |s: &mut Shown| {
        let third = s.id("r3");
        s.document.set_attribute(third, "type", "text").unwrap();
    })]
    fn a_checked_member_that_leaves_drops_the_member_of_the_group_it_left(
        #[case] name: &str,
        #[case] in_form: bool,
        #[case] leave: fn(&mut Shown),
    ) {
        let second = format!(
            concat!(
                "<input id=b><input type=radio name={name} id=h1>",
                "<input type=radio name={name} id=h2><input type=radio name={name} id=h3>"
            ),
            name = name
        );
        let second = if in_form {
            format!("<form id=f2>{second}</form>")
        } else {
            second
        };
        let markup = radios(["", "", ""]) + &second;
        let arrange = || {
            let mut shown = Shown::new(&markup);
            shown.focus("h2");
            shown.focus("r2");
            check(&mut shown, "r3", true);
            leave(&mut shown);
            shown.frame();
            check(&mut shown, "r3", false);
            shown
        };
        let mut left = arrange();
        let mut reached = arrange();
        reached.focus("b");

        assert_eq!(left.enter(false), "r1");
        assert_eq!(reached.tab(false), "h2");
    }

    #[test]
    fn the_frame_of_an_arrow_key_does_not_record_its_member_again() {
        let arrange = || {
            let mut shown = Shown::new(&radios(["", "", ""]));
            shown.focus("r1");
            let (_, plan) = shown.document.plan_radio_step(shown.id("r1"), true);
            shown.window.apply(&plan);
            click(&mut shown, "r2", true);
            shown.frame();
            shown
        };

        assert_eq!(stops(arrange), ["r1", "r3"]);
    }

    #[test]
    fn a_focus_back_onto_the_member_of_an_arrow_key_records_it() {
        let arrange = || {
            let mut shown = Shown::new(&radios(["", "", ""]));
            shown.focus("r1");
            let (_, plan) = shown.document.plan_radio_step(shown.id("r1"), true);
            shown.window.apply(&plan);
            request(&mut shown, "r1");
            request(&mut shown, "r2");
            shown.frame();
            shown
        };

        assert_eq!(stops(arrange), ["r2", "r2"]);
    }

    #[test]
    fn the_frame_of_a_tab_does_not_record_its_member_again() {
        let mut shown = Shown::new(&radios(["", "", ""]));
        assert_eq!(shown.enter(false), "r1");
        check(&mut shown, "r3", true);
        check(&mut shown, "r3", false);
        shown.frame();

        assert_eq!(shown.tab(false), "r2");
    }

    /// Checks and unchecks `r3`, which drops the member focused last.
    fn drop_member(shown: &mut Shown) {
        check(shown, "r3", true);
        check(shown, "r3", false);
    }

    #[rstest]
    #[case::in_a_later_turn(|s: &mut Shown| drop_member(s))]
    #[case::then_two_frames(|s: &mut Shown| {
        drop_member(s);
        s.frame();
        s.frame();
    })]
    #[case::after_a_focus_of_the_same_turn(|s: &mut Shown| {
        let second = s.id("r2");
        s.document.request_focus(second, false);
        drop_member(s);
        s.frame();
    })]
    #[case::then_a_focus_of_the_focused_member(|s: &mut Shown| {
        drop_member(s);
        s.frame();
        s.focus("r2");
    })]
    fn a_drop_while_the_member_keeps_the_focus_lasts(#[case] change: fn(&mut Shown)) {
        let arrange = || {
            let mut shown = remembered(["", "", ""]);
            change(&mut shown);
            shown
        };

        assert_eq!(arrange().tab(false), "r3");
        assert_eq!(arrange().enter(false), "r1");
    }

    fn request(shown: &mut Shown, name: &str) {
        let id = shown.id(name);
        shown.document.request_focus(id, false);
    }

    #[rstest]
    #[case::left_in_the_same_turn(["", "", ""], |s: &mut Shown| {
        request(s, "r2");
        request(s, "z");
    }, ["r2", "r2"])]
    #[case::never_focused(["", "", ""], |s: &mut Shown| request(s, "z"), ["r1", "r3"])]
    #[case::refocused_after_a_drop(["", "", ""], |s: &mut Shown| {
        s.focus("r2");
        drop_member(s);
        let second = s.id("r2");
        s.document.request_blur(second);
        request(s, "r2");
    }, ["r2", "r2"])]
    #[case::queued_again_after_a_drop_stays_dropped(["", "", ""], |s: &mut Shown| {
        request(s, "r2");
        drop_member(s);
        request(s, "r2");
    }, ["r1", "r3"])]
    #[case::first_of_a_list_before_a_drop(["", "", ""], |s: &mut Shown| {
        let second = s.id("r2");
        s.document.request_focus_first(vec![second], false, false);
        drop_member(s);
    }, ["r1", "r3"])]
    #[case::disabled_member_asked_before_an_uncheck(["disabled", "checked", ""], |s: &mut Shown| {
        s.focus("r2");
        request(s, "r1");
        check(s, "r2", false);
    }, ["r2", "r3"])]
    #[case::hidden_member_asked_before_an_uncheck(
        ["style='display: none'", "checked", ""],
        |s: &mut Shown| {
            s.focus("r2");
            request(s, "r1");
            check(s, "r2", false);
        },
        ["r2", "r3"]
    )]
    #[case::enabled_member_asked_before_an_uncheck(["", "checked", ""], |s: &mut Shown| {
        s.focus("r2");
        request(s, "r1");
        check(s, "r2", false);
    }, ["r1", "r1"])]
    #[case::first_outside_the_group_before_an_uncheck(["", "checked", ""], |s: &mut Shown| {
        s.focus("r2");
        let nodes = vec![s.id("z"), s.id("r1")];
        s.document.request_focus_first(nodes, false, false);
        check(s, "r2", false);
    }, ["r1", "r3"])]
    #[case::a_request_after_the_removal_of_an_older_one_records(["", "", ""], |s: &mut Shown| {
        request(s, "r2");
        let (second, third) = (s.id("r2"), s.id("r3"));
        s.document.set_attribute(second, "name", "g").unwrap();
        let view = RecordingView::default();
        s.document.remove_child(&view, BODY, second).unwrap();
        s.document
            .insert_before(&view, BODY, second, Some(third))
            .unwrap();
        request(s, "r2");
    }, ["r2", "r2"])]
    #[case::a_press_focus_before_a_drop_of_the_turn(["", "", ""], |s: &mut Shown| {
        s.window.focus = Some(s.id("r2"));
        s.document.observe_focus(s.window.focus);
        drop_member(s);
        request(s, "z");
    }, ["r1", "r3"])]
    fn the_queued_requests_of_a_turn_decide_the_member(
        #[case] extra: [&str; 3],
        #[case] turn: fn(&mut Shown),
        #[case] expected: [&str; 2],
    ) {
        let arrange = || {
            let mut shown = Shown::new(&radios(extra));
            turn(&mut shown);
            shown.frame();
            shown
        };

        assert_eq!(stops(arrange), expected);
    }

    #[test]
    fn a_focus_after_the_change_of_the_same_turn_records_the_member() {
        let mut shown = Shown::new(&radios(["", "", ""]));
        drop_member(&mut shown);
        shown.focus("r2");

        assert_eq!(shown.tab(false), "z");
    }
}
