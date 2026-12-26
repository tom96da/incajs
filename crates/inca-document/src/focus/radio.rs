// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A radio button group under the keys: the step to the next member and the one Tab stop.

use std::collections::HashMap;

use inca_node::form::{radio_group, radio_key};
use inca_node::{NodeId, VirtualTree};
use inca_style::StyleCache;

use super::model::LastInput;
use super::{FocusModel, FocusPlan, FocusReveal, FocusStep};

impl FocusModel {
    /// Plans a move of focus from the radio button `node` to the next member of its group in tree
    /// order, the previous one unless `forward`. It wraps around the group and skips the members
    /// that cannot take focus. Returns the node that takes focus, with its focus indicated, and a
    /// plan with no step when the group has no other member to take it. The transition is
    /// reported by the next [`Self::plan_frame`].
    pub fn plan_radio_step(
        &mut self,
        tree: &VirtualTree,
        cache: &StyleCache,
        node: NodeId,
        forward: bool,
    ) -> (Option<NodeId>, FocusPlan) {
        let members = radio_group(tree, node);
        let len = members.len();
        let focus = self.held_match_focus(tree);
        let target = members
            .iter()
            .position(|&member| member == node)
            .and_then(|at| {
                (1..len)
                    .map(|step| members[(at + if forward { step } else { len - step }) % len])
                    .find(|&member| {
                        self.focusable_after_frame(tree, cache, member, focus)
                            && Self::tab_index_of(tree, cache, member, focus).is_some()
                    })
            });
        self.record_planned(tree, target);
        let Some(target) = target else {
            return (None, FocusPlan::default());
        };
        self.last_input = LastInput::Keyboard;
        self.indicate(target, true);
        let plan = FocusPlan {
            gained: self.track(Some(target)),
            steps: vec![FocusStep::Focus(target)],
            reveal: FocusReveal::Replace(None),
            ..FocusPlan::default()
        };
        (Some(target), plan)
    }

    /// Leaves one Tab stop among the members of each radio button group in `stops`: the checked
    /// one, else the one focused last. The others get a negative index, which is outside the
    /// order. A group with neither keeps every member.
    pub(super) fn radio_stops(&self, tree: &VirtualTree, stops: &mut [(NodeId, i32)]) {
        let mut groups: HashMap<_, Vec<usize>> = HashMap::new();
        for (at, &(id, index)) in stops.iter().enumerate() {
            if index >= 0
                && let Some(key) = radio_key(tree, id)
            {
                groups.entry(key).or_default().push(at);
            }
        }
        for (key, members) in groups {
            let checked = members.iter().find(|&&at| tree.checkedness(stops[at].0));
            let Some(&stop) = checked.or_else(|| {
                let last = self.radio.radio_focused.get(&key)?;
                members.iter().find(|&&at| stops[at].0 == *last)
            }) else {
                continue;
            };
            for at in members.into_iter().filter(|&at| at != stop) {
                stops[at].1 = -1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::{Shown, drawn, radios};
    use rstest::rstest;

    /// The `id` a step from `start` focuses.
    fn step(shown: &mut Shown, start: &str, forward: bool) -> String {
        shown.focus(start);
        let (target, plan) = shown.document.plan_radio_step(shown.id(start), forward);
        shown.window.apply(&plan);
        shown.name(target).to_owned()
    }

    #[rstest]
    #[case::next(["", "", ""], "r1", true, "r2")]
    #[case::previous(["", "", ""], "r2", false, "r1")]
    #[case::next_wraps(["", "", ""], "r3", true, "r1")]
    #[case::previous_wraps(["", "", ""], "r1", false, "r3")]
    #[case::skips_disabled(["", "disabled", ""], "r1", true, "r3")]
    #[case::skips_display_none(["", "style='display: none'", ""], "r1", true, "r3")]
    #[case::skips_hidden_visibility(["", "style='visibility: hidden'", ""], "r1", true, "r3")]
    #[case::reaches_a_negative_tabindex(["", "tabindex=-1", ""], "r1", true, "r2")]
    #[case::none_among_disabled_members(["", "disabled", "disabled"], "r1", true, "none")]
    fn a_radio_step_takes_the_next_member_that_takes_focus(
        #[case] extra: [&str; 3],
        #[case] start: &str,
        #[case] forward: bool,
        #[case] expected: &str,
    ) {
        let mut shown = Shown::new(&radios(extra));

        assert_eq!(step(&mut shown, start, forward), expected);
    }

    #[test]
    fn a_radio_step_skips_a_member_disabled_since_the_last_frame() {
        let mut shown = Shown::new(&radios(["", "", ""]));
        shown.focus("r1");
        let second = shown.id("r2");
        shown
            .document
            .set_attribute(second, "disabled", "")
            .unwrap();

        let (target, _) = shown.document.plan_radio_step(shown.id("r1"), true);

        assert_eq!(shown.name(target), "r3");
    }

    #[rstest]
    #[case::alone("<input type=radio name=g id=r1>")]
    #[case::same_name_in_another_form(concat!(
        "<form><input type=radio name=g id=r1></form>",
        "<form><input type=radio name=g id=r2></form>"
    ))]
    fn a_radio_step_without_another_member_plans_nothing(#[case] markup: &str) {
        let mut shown = Shown::new(markup);

        assert_eq!(step(&mut shown, "r1", true), "none");
        assert_eq!(shown.window.focus, Some(shown.id("r1")));
    }

    #[test]
    fn a_radio_step_indicates_the_focus() {
        let mut shown = Shown::new(&radios(["", "", ""]));
        let first = shown.id("r1");
        shown.document.request_focus_visible(first, false, false);
        shown.frame();

        let (_, plan) = shown.document.plan_radio_step(shown.id("r1"), true);
        shown.window.apply(&plan);
        shown.frame();

        assert_eq!(
            drawn(shown.document.focus(), shown.document.tree()),
            (Some(shown.id("r2")), true)
        );
    }

    #[rstest]
    #[case::checked_first(["checked", "", ""], "r1", "r1")]
    #[case::checked_middle(["", "checked", ""], "r2", "r2")]
    #[case::checked_last(["", "", "checked"], "r3", "r3")]
    #[case::none_checked(["", "", ""], "r1", "r3")]
    #[case::checked_disabled(["", "checked disabled", ""], "r1", "r3")]
    #[case::checked_display_none(["checked style='display: none'", "", ""], "r2", "r3")]
    #[case::checked_negative_tabindex(["checked tabindex=-1", "", ""], "r2", "r3")]
    #[case::unchecked_negative_tabindex(["tabindex=-1", "", ""], "r2", "r3")]
    fn tab_enters_a_radio_group_at_its_stop(
        #[case] extra: [&str; 3],
        #[case] forward: &str,
        #[case] backward: &str,
    ) {
        let markup = radios(extra);

        assert_eq!(Shown::new(&markup).enter(false), forward);
        assert_eq!(Shown::new(&markup).enter(true), backward);
    }

    #[rstest]
    #[case::checked(["tabindex=1", "tabindex=1 checked", ""], "r2")]
    #[case::unchecked(["", "tabindex=1", ""], "r2")]
    fn a_radio_stop_keeps_its_positive_tabindex(#[case] extra: [&str; 3], #[case] first: &str) {
        assert_eq!(Shown::new(&radios(extra)).tab(false), first);
    }

    #[rstest]
    #[case::to_the_checked_member_ahead(["", "", "checked"], "r1", false, "r3")]
    #[case::out_of_the_group_forward(["", "", ""], "r2", false, "z")]
    #[case::out_of_the_group_backward(["", "", ""], "r2", true, "a")]
    fn tab_from_a_radio_member_reaches_the_next_stop(
        #[case] extra: [&str; 3],
        #[case] start: &str,
        #[case] backward: bool,
        #[case] expected: &str,
    ) {
        let mut shown = Shown::new(&radios(extra));
        shown.focus(start);

        assert_eq!(shown.tab(backward), expected);
    }

    #[rstest]
    #[case::forward(false, "r2")]
    #[case::backward(true, "r1")]
    fn tab_from_a_node_between_members_reaches_the_neighbouring_member(
        #[case] backward: bool,
        #[case] expected: &str,
    ) {
        let mut shown = Shown::new(concat!(
            "<input type=radio name=g id=r1><input id=m>",
            "<input type=radio name=g id=r2>"
        ));
        shown.focus("m");

        assert_eq!(shown.tab(backward), expected);
    }

    #[rstest]
    #[case::two_forms(
        concat!(
            "<input id=a><form><input type=radio name=g id=r1 checked></form>",
            "<form><input type=radio name=g id=r2></form>"
        ),
        "r1"
    )]
    #[case::no_name(
        "<input id=a><input type=radio id=r1 checked><input type=radio id=r2>",
        "r1"
    )]
    fn tab_stops_at_a_radio_of_another_group(#[case] markup: &str, #[case] first: &str) {
        let mut shown = Shown::new(markup);
        shown.focus("a");

        assert_eq!(shown.tab(false), first);
        shown.frame();
        assert_eq!(shown.tab(false), "r2");
    }

    #[rstest]
    #[case::shown(["", "class=h", ""], "", "r2", true)]
    #[case::hidden(["", "class=x", ""], "h", "r3", false)]
    fn a_radio_step_after_a_class_write_and_before_a_frame_sees_it(
        #[case] extra: [&str; 3],
        #[case] class: &str,
        #[case] want: &str,
        #[case] gains: bool,
    ) {
        let markup = format!("<style>.h {{ display: none }}</style>{}", radios(extra));
        let mut shown = Shown::new(&markup);
        shown.focus("r1");
        let r2 = shown.id("r2");
        shown.document.set_attribute(r2, "class", class).unwrap();

        let (target, plan) = shown.document.plan_radio_step(shown.id("r1"), true);

        assert_eq!(shown.name(target), want);
        assert_eq!(plan.gained, if gains { vec![r2] } else { vec![] });
    }

    #[test]
    fn a_radio_step_before_a_frame_sees_a_sheet_change() {
        let markup = format!(
            "<style id=s>#r2 {{ display: none }}</style>{}",
            radios(["", "", ""])
        );
        let mut shown = Shown::new(&markup);
        shown.focus("r1");
        let style = shown.id("s");
        shown
            .document
            .set_data(shown.document.tree().get(style).unwrap().children()[0], "")
            .unwrap();

        let (target, _) = shown.document.plan_radio_step(shown.id("r1"), true);

        assert_eq!(shown.name(target), "r2");
    }
}
