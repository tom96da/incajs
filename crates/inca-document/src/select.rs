// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document on its `select`s and their `option`s. None of them fires or
//! queues an event.

use std::collections::HashSet;

use inca_node::form::{
    is_actually_disabled, is_option_disabled, list_items, options, selected_options,
};
use inca_node::{NodeId, SelectPopup};
use inca_style::{is_displayed_in, popup_row_ids};

use crate::DocumentState;
use crate::semantics::not_laid_out;

mod collection;

pub use collection::{OptionBefore, OptionsEdit, SelectError};

/// The option that closing a popup chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Close {
    /// The highlighted option, as Enter and Tab do.
    Highlighted,
    /// The pending option, when a key moved to one.
    Pending,
    /// No option.
    Nothing,
}

/// What closing a popup chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    /// The selection stayed.
    Unchanged,
    /// The selection changed.
    Chosen,
    /// The selection changed to a highlight that was not the pending option, since the pointer
    /// moved it last.
    ChosenByPointer,
}

/// A move of the selection of a closed `select`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectStep {
    /// To the next choosable option.
    Next,
    /// To the previous one.
    Previous,
    /// To the first one.
    First,
    /// To the last one.
    Last,
    /// Three positions on, or to the end of the list, then to a choosable option. A position is
    /// an option, the heading of an `optgroup` or an `hr`.
    PageDown,
    /// Three positions back, as `PageDown` counts them. Nothing without a selected option.
    PageUp,
}

impl DocumentState {
    /// Sets the selectedness of the `option` `node` for a script write, and its dirtiness. A
    /// `select` without `multiple` keeps one option selected.
    pub fn set_option_selected(&mut self, node: NodeId, selected: bool) {
        self.tree.set_selectedness(node, selected, true);
    }

    /// Selects the option of `select` at `index` alone, or none without one.
    pub fn set_selected_index(&mut self, select: NodeId, index: Option<usize>) {
        self.tree.set_selected_index(select, index);
    }

    /// Selects the first option of `select` whose value is `value` alone, or none without one.
    pub fn set_select_value(&mut self, select: NodeId, value: &str) {
        self.tree.set_select_value(select, value);
    }

    /// The options of `select` that are displayed and enabled, in list order.
    #[must_use]
    pub fn choosable_options(&self, select: NodeId) -> Vec<NodeId> {
        options(&self.tree, select)
            .into_iter()
            .filter(|&option| {
                !is_actually_disabled(&self.tree, option)
                    && is_displayed_in(&self.tree, &self.style, select, option)
            })
            .collect()
    }

    /// Moves the selection of `select` by `step` from its first selected option, as a choice of
    /// the user. Returns whether it changed.
    pub fn step_select(&mut self, select: NodeId, step: SelectStep) -> bool {
        let selected = selected_options(&self.tree, select).first().copied();
        let to = match step {
            SelectStep::Next => self.option_step(select, selected, 1),
            SelectStep::Previous => self.option_step(select, selected, -1),
            SelectStep::First => self.choosable_options(select).first().copied(),
            SelectStep::Last => self.choosable_options(select).last().copied(),
            SelectStep::PageDown => self.option_step(select, selected, 3),
            SelectStep::PageUp => self.option_step(select, selected, -3),
        };
        to.is_some_and(|option| self.choose_option(select, option))
    }

    /// The choosable option `by` positions after `from`, or before it for a negative `by`,
    /// stopping at the ends. A position is an option, the heading of an `optgroup` or an `hr`;
    /// while the popup of `select` is open, it is a row of the popup. From a position that holds
    /// no choosable option the walk goes on the same way, then back towards `from`. `None` when
    /// no choosable option lies beyond `from`, and for a backward walk without `from`.
    #[must_use]
    pub fn option_step(&self, select: NodeId, from: Option<NodeId>, by: isize) -> Option<NodeId> {
        let mut positions = list_items(&self.tree, select);
        if self
            .tree
            .popup()
            .is_some_and(|popup| popup.select == select)
        {
            let rows: HashSet<NodeId> = popup_row_ids(&self.tree, &self.style, select)
                .into_iter()
                .collect();
            // `from` keeps its position when a script hides it under the open popup.
            positions.retain(|&id| from == Some(id) || rows.contains(&id));
        }
        let start = from.and_then(|from| positions.iter().position(|&id| id == from));
        let choosable: HashSet<NodeId> = self.choosable_options(select).into_iter().collect();
        let last = positions.len().checked_sub(1)?;
        let distance = by.unsigned_abs();
        let found = |&at: &usize| {
            let beyond = start.is_none_or(|start| if by < 0 { at < start } else { at > start });
            beyond && choosable.contains(&positions[at])
        };
        let at = if by < 0 {
            let landing = start?.saturating_sub(distance);
            (0..=landing).rev().chain(landing + 1..=last).find(found)
        } else {
            let landing = start
                .map_or(distance.saturating_sub(1), |start| {
                    start.saturating_add(distance)
                })
                .min(last);
            (landing..=last).chain((0..landing).rev()).find(found)
        };
        at.map(|at| positions[at])
    }

    /// Opens the popup of `select`, highlighting its selected option if it has one. Returns false
    /// for any other node, and for a `select` that is disabled, not in the document or has no box.
    pub fn open_popup(&mut self, select: NodeId) -> bool {
        let usable = self
            .tree
            .get(select)
            .is_some_and(|node| node.is_html("select"))
            && !is_actually_disabled(&self.tree, select)
            && self.tree.is_connected(select)
            && !not_laid_out(&self.tree, &self.style, select);
        if !usable {
            return false;
        }
        let highlighted = selected_options(&self.tree, select).first().copied();
        self.set_popup(Some(SelectPopup {
            select,
            highlighted,
            pending: None,
        }));
        true
    }

    /// Highlights `option` in the open popup, and makes it the pending option when `by_key`.
    /// Returns whether the popup changed.
    pub fn highlight(&mut self, option: NodeId, by_key: bool) -> bool {
        let Some(popup) = self
            .tree
            .popup()
            .filter(|popup| self.choosable_options(popup.select).contains(&option))
        else {
            return false;
        };
        self.set_popup(Some(SelectPopup {
            highlighted: Some(option),
            pending: if by_key { Some(option) } else { popup.pending },
            ..popup
        }))
    }

    /// Closes the open popup and chooses the option that `choice` names, if it is still
    /// choosable.
    pub fn close_popup(&mut self, choice: Close) -> Closed {
        let Some(popup) = self.tree.popup() else {
            return Closed::Unchanged;
        };
        let option = match choice {
            Close::Highlighted => popup.highlighted,
            Close::Pending => popup.pending,
            Close::Nothing => None,
        };
        // Chosen before the popup clears, so that `:open` still applies to the option's display.
        let chosen = option.filter(|&option| self.choose_popup_option(popup.select, option));
        self.set_popup(None);
        match chosen {
            Some(option) if popup.pending == Some(option) => Closed::Chosen,
            Some(_) => Closed::ChosenByPointer,
            None => Closed::Unchanged,
        }
    }

    /// Selects `option` of `select` alone, whatever `multiple` is, for a choice of the user, who
    /// then has validity on the `select` when the selection changed. Returns whether the selection
    /// changed.
    pub fn choose_option(&mut self, select: NodeId, option: NodeId) -> bool {
        let Some(index) = options(&self.tree, select)
            .into_iter()
            .position(|listed| listed == option)
        else {
            return false;
        };
        let changed = self.tree.set_selected_index(select, Some(index));
        if changed {
            self.tree.set_user_validity(select, true);
        }
        changed
    }

    /// [`Self::choose_option`] for a choice made in the popup, where a disabled or hidden option
    /// is not chosen.
    pub fn choose_popup_option(&mut self, select: NodeId, option: NodeId) -> bool {
        // A script can disable or hide the option while the popup is open.
        // Not `choosable_options`: a `select` that was disabled still takes its pending option.
        !is_option_disabled(&self.tree, option)
            && is_displayed_in(&self.tree, &self.style, select, option)
            && self.choose_option(select, option)
    }

    /// Closes the popup of a `select` in the subtree of `root`, choosing nothing.
    pub(crate) fn drop_popup_in(&mut self, root: NodeId) {
        let removed = self
            .tree
            .popup()
            .is_some_and(|popup| self.tree.ancestors(popup.select).any(|id| id == root));
        if removed {
            self.set_popup(None);
        }
    }

    fn set_popup(&mut self, popup: Option<SelectPopup>) -> bool {
        let changed = self.tree.set_popup(popup);
        self.changes += u64::from(changed);
        changed
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use inca_node::NodeId;
    use inca_node::form::selected_options;
    use rstest::rstest;

    use super::{Close, Closed};
    use crate::DocumentState;
    use crate::tests::{BODY, RecordingView};

    /// A `select` under `body` with the options `a`, `b` and `c`, and its ids.
    pub(super) fn page() -> (DocumentState, NodeId, [NodeId; 3]) {
        let mut state = DocumentState::default();
        let view = RecordingView::default();
        let select = state.create_node("select").unwrap();
        state.append_child(&view, BODY, select).unwrap();
        let listed = ["a", "b", "c"].map(|value| {
            let option = state.create_node("option").unwrap();
            state.set_attribute(option, "value", value).unwrap();
            state.append_child(&view, select, option).unwrap();
            option
        });
        (state, select, listed)
    }

    #[rstest]
    #[case::highlighted(Close::Highlighted, false, Closed::ChosenByPointer, 2)]
    #[case::highlighted_by_a_key(Close::Highlighted, true, Closed::Chosen, 2)]
    #[case::pending_of_a_key(Close::Pending, true, Closed::Chosen, 2)]
    #[case::pending_without_a_key(Close::Pending, false, Closed::Unchanged, 0)]
    #[case::nothing(Close::Nothing, true, Closed::Unchanged, 0)]
    fn closing_a_popup_chooses_by_its_choice(
        #[case] choice: Close,
        #[case] by_key: bool,
        #[case] want: Closed,
        #[case] selected: usize,
    ) {
        let (mut state, select, listed) = page();
        state.open_popup(select);
        state.highlight(listed[2], by_key);

        assert_eq!(state.close_popup(choice), want);
        assert_eq!(selected_options(state.tree(), select), [listed[selected]]);
        assert_eq!(state.tree().popup(), None);
    }

    #[rstest]
    #[case::the_selected_one(Some(1), Some(1))]
    #[case::nothing_when_none_is_selected(None, None)]
    fn a_popup_opens_on_the_selected_option(
        #[case] selected: Option<usize>,
        #[case] want: Option<usize>,
    ) {
        let (mut state, select, listed) = page();
        state.set_selected_index(select, selected);

        assert!(state.open_popup(select));

        let popup = state.tree().popup().unwrap();
        assert_eq!(
            (popup.highlighted, popup.pending),
            (want.map(|index| listed[index]), None)
        );
    }

    #[test]
    fn a_disabled_option_is_not_highlighted() {
        let (mut state, select, listed) = page();
        state.set_attribute(listed[2], "disabled", "").unwrap();
        state.open_popup(select);

        assert!(!state.highlight(listed[2], false));
    }

    #[rstest]
    #[case::disabled("disabled", "")]
    #[case::not_displayed("style", "display: none")]
    fn an_unusable_select_opens_no_popup(#[case] name: &str, #[case] value: &str) {
        let (mut state, select, _) = page();
        state.set_attribute(select, name, value).unwrap();

        assert!(!state.open_popup(select));
    }

    #[test]
    fn a_removed_select_opens_no_popup() {
        let (mut state, select, _) = page();
        state
            .remove_child(&RecordingView::default(), BODY, select)
            .unwrap();

        assert!(!state.open_popup(select));
    }

    #[rstest]
    #[case::disabled("disabled", "", Close::Highlighted)]
    #[case::not_displayed("style", "display: none", Close::Pending)]
    fn closing_a_popup_chooses_no_option_that_stopped_being_choosable(
        #[case] name: &str,
        #[case] value: &str,
        #[case] choice: Close,
    ) {
        let (mut state, select, listed) = page();
        state.open_popup(select);
        state.highlight(listed[2], true);
        state.set_attribute(listed[2], name, value).unwrap();

        assert_eq!(state.close_popup(choice), Closed::Unchanged);
        assert_eq!(selected_options(state.tree(), select), [listed[0]]);
    }

    #[test]
    fn a_select_hidden_before_its_first_focus_frame_closes_its_popup() {
        let (mut state, select, listed) = page();
        state.open_popup(select);
        state.highlight(listed[2], true);
        state
            .set_attribute(select, "style", "display: none")
            .unwrap();

        let _ = state.plan_focus_frame();

        assert_eq!(state.tree().popup(), None);
        assert_eq!(selected_options(state.tree(), select), [listed[0]]);
    }

    #[test]
    fn a_select_that_only_its_blur_hides_keeps_its_popup_for_the_blur() {
        let (mut state, ids) = crate::tests::page(concat!(
            "<style>.f:not(:focus) { display: none }</style>",
            "<select id=s><option id=a>a<option id=b>b</select>"
        ));
        let select = ids["s"];
        state.request_focus(select, false);
        let _ = state.plan_focus_frame();
        state.observe_focus(Some(select));
        state.set_attribute(select, "class", "f").unwrap();
        let _ = state.plan_focus_frame();
        assert!(state.open_popup(select));
        state.highlight(ids["b"], true);

        state.request_blur(select);
        let _ = state.plan_focus_frame();

        assert_eq!(state.tree().popup().map(|popup| popup.select), Some(select));
        assert_eq!(selected_options(state.tree(), select), [ids["a"]]);
    }

    #[test]
    fn destroying_an_ancestor_of_the_select_closes_the_popup() {
        let (mut state, select, _) = page();
        let mut view = RecordingView::default();
        let wrapper = state.create_node("div").unwrap();
        state.append_child(&view, BODY, wrapper).unwrap();
        state.append_child(&view, wrapper, select).unwrap();
        state.open_popup(select);

        let _released = state.destroy_node(&mut view, wrapper);

        assert_eq!(state.tree().popup(), None);
    }

    #[test]
    fn an_option_displayed_only_while_open_can_be_chosen() {
        let (mut state, ids) = crate::tests::page(concat!(
            "<style>option { display: none } select:open option { display: block }</style>",
            "<select id=s><option>a<option id=b>b</select>"
        ));
        state.open_popup(ids["s"]);
        state.highlight(ids["b"], true);

        assert_eq!(state.close_popup(Close::Pending), Closed::Chosen);
        assert_eq!(selected_options(state.tree(), ids["s"]), [ids["b"]]);
    }

    #[test]
    fn removing_an_ancestor_of_the_select_closes_the_popup() {
        let (mut state, select, listed) = page();
        let view = RecordingView::default();
        let wrapper = state.create_node("div").unwrap();
        state.append_child(&view, BODY, wrapper).unwrap();
        state.append_child(&view, wrapper, select).unwrap();
        state.open_popup(select);
        state.highlight(listed[2], true);

        state.remove_child(&view, BODY, wrapper).unwrap();

        assert_eq!(state.tree().popup(), None);
        assert_eq!(selected_options(state.tree(), select), [listed[0]]);
    }
}
