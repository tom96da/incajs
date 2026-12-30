// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The algorithms of `HTMLOptionsCollection` over the list of options of a `select`.

use inca_node::form::{indexed_options, options};
use inca_node::{InsertArg, NodeId, Placed, Placement, TreeError, VirtualNode};

use crate::{DocumentState, View};

/// The longest list that setting the length of the options, or padding up to an index, makes.
const MAX_LENGTH: usize = 100_000;

/// Where `add_option` puts its element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionBefore {
    /// Last.
    None,
    /// Before this element of the `select`, in its parent.
    Node(NodeId),
    /// Before the option at this index, last when there is none.
    Index(i64),
}

/// Why an edit of the options is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectError {
    /// The element is not of the kind the operation takes.
    NotOptionOrGroup,
    /// The element is an ancestor of the node it would go into.
    Hierarchy,
    /// The reference element is not in the `select`.
    NotFound,
}

/// What an edit of the options moved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OptionsEdit {
    /// Where the insertion left its nodes, `None` without one.
    pub placed: Option<Placed>,
    /// The subtrees that left the tree, each in pre-order.
    pub removed: Vec<Vec<NodeId>>,
}

impl DocumentState {
    /// The option of `select` at `index`.
    #[must_use]
    pub fn option_at(&self, select: NodeId, index: usize) -> Option<NodeId> {
        indexed_options(&self.tree, select).get(index).copied()
    }

    /// The first option of `select` whose `id` or `name` is `name`. An empty `name` matches none.
    #[must_use]
    pub fn named_option(&self, select: NodeId, name: &str) -> Option<NodeId> {
        if name.is_empty() {
            return None;
        }
        options(&self.tree, select).into_iter().find(|&option| {
            self.tree.get(option).is_some_and(|node| {
                ["id", "name"].into_iter().any(|key| {
                    node.attributes()
                        .get(key)
                        .is_some_and(|value| value.text() == name)
                })
            })
        })
    }

    /// Appends empty options to `select` or removes its last options until it has `length` of
    /// them. A length that would make a list longer than 100000 changes nothing and sends a
    /// warning.
    pub fn set_options_length(
        &mut self,
        view: &dyn View,
        select: NodeId,
        length: usize,
    ) -> OptionsEdit {
        let list = options(&self.tree, select);
        if length > list.len() {
            if length > MAX_LENGTH {
                self.warnings.report_line(&format!(
                    concat!(
                        "ignoring `length = {}` on node {}: ",
                        "setting the length makes at most {} options"
                    ),
                    length, select, MAX_LENGTH
                ));
                return OptionsEdit::default();
            }
            return self
                .append_options(view, select, length - list.len())
                .unwrap_or_default();
        }
        OptionsEdit {
            placed: None,
            removed: list[length..]
                .iter()
                // From the back, so a removal selects no option that is removed next.
                .rev()
                .filter_map(|&option| self.remove_option(view, option))
                .collect(),
        }
    }

    /// Puts `option` at `index` of the options of `select`, or removes the option there without
    /// one. An index past the end appends `option` after as many empty options as it takes.
    /// Padding makes at most 100000 options. Past the end, an index of 100000 or more changes
    /// nothing and sends a warning.
    ///
    /// # Errors
    ///
    /// `NotOptionOrGroup` when `option` is no `option`, `Hierarchy` when it is an ancestor of the
    /// node it would go into. An append refused past the end leaves the empty options.
    pub fn set_option_at(
        &mut self,
        view: &dyn View,
        select: NodeId,
        index: usize,
        option: Option<NodeId>,
    ) -> Result<OptionsEdit, SelectError> {
        let Some(option) = option else {
            let index = i64::try_from(index).unwrap_or(i64::MAX);
            return Ok(self.remove_option_at(view, select, index));
        };
        if !self.is_one_of(option, &["option"]) {
            return Err(SelectError::NotOptionOrGroup);
        }
        let list = options(&self.tree, select);
        if index > list.len() && index >= MAX_LENGTH {
            self.warnings.report_line(&format!(
                concat!(
                    "ignoring `options[{}]` on node {}: ",
                    "padding makes at most {} options"
                ),
                index, select, MAX_LENGTH
            ));
            return Ok(OptionsEdit::default());
        }
        let Some(&old) = list.get(index) else {
            let padding = self
                .append_options(view, select, index - list.len())
                .unwrap_or_default();
            // A second insertion, so that refusing `option` keeps the padding.
            let moving = self.tree.moving(&[option]);
            if let Err(error) = self.append_child(view, select, option) {
                return refused(error);
            }
            let mut placed = self.tree.placed(select, &moving);
            if let Some(padding) = padding.placed {
                placed.ids.splice(0..0, padding.ids);
            }
            return Ok(OptionsEdit {
                placed: Some(placed),
                removed: Vec::new(),
            });
        };
        let parent = self
            .tree
            .get(old)
            .and_then(VirtualNode::parent)
            .unwrap_or(select);
        let moving = self.tree.moving(&[option]);
        if let Err(error) = self.replace_child(view, parent, option, old) {
            return refused(error);
        }
        let left = self
            .tree
            .get(old)
            .is_some_and(|node| node.parent().is_none());
        Ok(OptionsEdit {
            placed: Some(self.tree.placed(parent, &moving)),
            removed: left.then(|| self.tree.subtree(old)).into_iter().collect(),
        })
    }

    /// Inserts the `option` or `optgroup` `element` into `select` at `before`.
    ///
    /// # Errors
    ///
    /// `NotOptionOrGroup` for another element, `Hierarchy` when `element` is an ancestor of the
    /// node it would go into, `NotFound` when the node of `before` is not in `select`.
    pub fn add_option(
        &mut self,
        view: &dyn View,
        select: NodeId,
        element: NodeId,
        before: OptionBefore,
    ) -> Result<OptionsEdit, SelectError> {
        if !self.is_one_of(element, &["option", "optgroup"]) {
            return Err(SelectError::NotOptionOrGroup);
        }
        if self.tree.ancestors(select).any(|id| id == element) {
            return Err(SelectError::Hierarchy);
        }
        let reference = match before {
            OptionBefore::None => None,
            OptionBefore::Node(node) => {
                if !self.tree.ancestors(node).skip(1).any(|id| id == select) {
                    return Err(SelectError::NotFound);
                }
                // Inserting a node before itself would still run the removal steps on it.
                if node == element {
                    return Ok(OptionsEdit::default());
                }
                Some(node)
            }
            OptionBefore::Index(index) => usize::try_from(index)
                .ok()
                .and_then(|index| self.option_at(select, index)),
        };
        let parent = reference
            .and_then(|node| self.tree.get(node))
            .and_then(VirtualNode::parent)
            .unwrap_or(select);
        let moving = self.tree.moving(&[element]);
        if let Err(error) = self.insert_before(view, parent, element, reference) {
            return refused(error);
        }
        Ok(OptionsEdit {
            placed: Some(self.tree.placed(parent, &moving)),
            removed: Vec::new(),
        })
    }

    /// Removes the option of `select` at `index`. An index out of range does nothing.
    pub fn remove_option_at(&mut self, view: &dyn View, select: NodeId, index: i64) -> OptionsEdit {
        let option = usize::try_from(index)
            .ok()
            .and_then(|index| self.option_at(select, index));
        OptionsEdit {
            placed: None,
            removed: option
                .and_then(|option| self.remove_option(view, option))
                .into_iter()
                .collect(),
        }
    }

    fn is_one_of(&self, id: NodeId, names: &[&str]) -> bool {
        self.tree
            .get(id)
            .is_some_and(|node| names.iter().any(|name| node.is_html(name)))
    }

    /// Appends `count` empty options to `select` in one insertion.
    fn append_options(
        &mut self,
        view: &dyn View,
        select: NodeId,
        count: usize,
    ) -> Result<OptionsEdit, TreeError> {
        let mut nodes = Vec::new();
        for _ in 0..count {
            nodes.push(InsertArg::Node(self.create_node("option")?));
        }
        let inserted = self.insert_nodes(view, select, Placement::Append, &nodes)?;
        Ok(
            inserted.map_or_else(OptionsEdit::default, |inserted| OptionsEdit {
                placed: Some(self.tree.placed(select, &inserted.moving)),
                removed: Vec::new(),
            }),
        )
    }

    /// Takes `option` out of its parent and returns its subtree.
    fn remove_option(&mut self, view: &dyn View, option: NodeId) -> Option<Vec<NodeId>> {
        let parent = self.tree.get(option)?.parent()?;
        self.remove_child(view, parent, option).ok()?;
        Some(self.tree.subtree(option))
    }
}

/// The result of an insertion that the tree refused. A freed node leaves nothing to edit.
fn refused(error: TreeError) -> Result<OptionsEdit, SelectError> {
    match error {
        TreeError::WouldCycle(_) => Err(SelectError::Hierarchy),
        _ => Ok(OptionsEdit::default()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use inca_node::NodeId;
    use inca_node::form::options;
    use rstest::rstest;

    use super::{OptionBefore, OptionsEdit, SelectError};
    use crate::DocumentState;
    use crate::select::tests::page;
    use crate::tests::{BODY, RecordingView};

    fn listed(state: &DocumentState, select: NodeId) -> Vec<NodeId> {
        options(state.tree(), select)
    }

    fn placed_ids(edit: &OptionsEdit) -> &[NodeId] {
        edit.placed.as_ref().map_or(&[], |placed| &placed.ids)
    }

    #[test]
    fn a_longer_length_appends_empty_options() {
        let (mut state, select, _) = page();

        let edit = state.set_options_length(&RecordingView::default(), select, 5);

        assert_eq!(listed(&state, select).len(), 5);
        assert_eq!(placed_ids(&edit), &listed(&state, select)[3..]);
        assert_eq!(edit.removed, Vec::<Vec<NodeId>>::new());
    }

    #[test]
    fn a_shorter_length_removes_the_last_options() {
        let (mut state, select, [a, b, c]) = page();

        let edit = state.set_options_length(&RecordingView::default(), select, 1);

        assert_eq!(listed(&state, select), [a]);
        assert_eq!(edit.removed, [vec![c], vec![b]]);
        assert_eq!(edit.placed, None);
    }

    #[test]
    fn a_length_above_100000_is_ignored() {
        let (mut state, select, before) = page();
        let lines = state.record_warnings();

        let edit = state.set_options_length(&RecordingView::default(), select, 100_001);

        assert_eq!(edit, OptionsEdit::default());
        assert_eq!(listed(&state, select), before);
        assert_eq!(
            *lines.borrow(),
            [format!(
                concat!(
                    "ignoring `length = 100001` on node {}: ",
                    "setting the length makes at most 100000 options"
                ),
                select
            )]
        );
    }

    #[test]
    fn a_length_that_is_not_ignored_sends_no_warning() {
        let (mut state, select, _) = page();
        let view = RecordingView::default();
        let lines = state.record_warnings();

        state.set_options_length(&view, select, 100_000);
        assert_eq!(listed(&state, select).len(), 100_000);

        let extra = [(); 2].map(|()| state.create_node("option").unwrap());
        for option in extra {
            state.append_child(&view, select, option).unwrap();
        }
        state.set_options_length(&view, select, 100_002);
        let edit = state.set_options_length(&view, select, 100_001);

        assert_eq!(edit.removed, [vec![extra[1]]]);
        assert!(lines.borrow().is_empty());
    }

    #[test]
    fn an_option_set_at_an_index_replaces_the_option_there() {
        let (mut state, select, [a, b, c]) = page();
        let new = state.create_node("option").unwrap();

        let edit = state
            .set_option_at(&RecordingView::default(), select, 1, Some(new))
            .unwrap();

        assert_eq!(listed(&state, select), [a, new, c]);
        assert_eq!(edit.removed, [vec![b]]);
        assert_eq!(placed_ids(&edit), [new]);
    }

    #[test]
    fn no_option_set_at_an_index_removes_the_option_there() {
        let (mut state, select, [a, b, c]) = page();

        let edit = state
            .set_option_at(&RecordingView::default(), select, 0, None)
            .unwrap();

        assert_eq!(listed(&state, select), [b, c]);
        assert_eq!(edit.removed, [vec![a]]);
    }

    #[test]
    fn an_option_set_past_the_end_is_appended_after_empty_options() {
        let (mut state, select, _) = page();
        let new = state.create_node("option").unwrap();

        let edit = state
            .set_option_at(&RecordingView::default(), select, 5, Some(new))
            .unwrap();

        let after = listed(&state, select);
        assert_eq!((after.len(), after[5]), (6, new));
        assert_eq!(placed_ids(&edit), &after[3..]);
    }

    #[test]
    fn an_optgroup_set_at_an_index_is_refused() {
        let (mut state, select, _) = page();
        let group = state.create_node("optgroup").unwrap();

        assert_eq!(
            state.set_option_at(&RecordingView::default(), select, 0, Some(group)),
            Err(SelectError::NotOptionOrGroup)
        );
    }

    #[test]
    fn an_option_set_to_itself_removes_nothing() {
        let (mut state, select, [a, b, c]) = page();

        let edit = state
            .set_option_at(&RecordingView::default(), select, 1, Some(b))
            .unwrap();

        assert_eq!(listed(&state, select), [a, b, c]);
        assert_eq!(edit.removed, Vec::<Vec<NodeId>>::new());
    }

    #[test]
    fn an_option_set_on_a_freed_select_changes_nothing() {
        let mut state = DocumentState::default();
        let mut view = RecordingView::default();
        let select = state.create_node("select").unwrap();
        state.sweep(&mut view);
        let new = state.create_node("option").unwrap();

        assert_eq!(
            state.set_option_at(&view, select, 0, Some(new)),
            Ok(OptionsEdit::default())
        );
    }

    #[test]
    fn padding_to_an_index_of_100000_is_ignored_with_a_warning() {
        let (mut state, select, before) = page();
        let view = RecordingView::default();
        let new = state.create_node("option").unwrap();
        state.append_child(&view, BODY, new).unwrap();
        let lines = state.record_warnings();

        let edit = state.set_option_at(&view, select, 100_000, Some(new));

        assert_eq!(edit, Ok(OptionsEdit::default()));
        assert_eq!(listed(&state, select), before);
        assert_eq!(state.tree().get(new).unwrap().parent(), Some(BODY));
        assert_eq!(
            *lines.borrow(),
            [format!(
                "ignoring `options[100000]` on node {select}: padding makes at most 100000 options"
            )]
        );
    }

    #[test]
    fn an_optgroup_set_at_an_index_of_100000_is_refused_without_a_warning() {
        let (mut state, select, _) = page();
        let group = state.create_node("optgroup").unwrap();
        let lines = state.record_warnings();

        assert_eq!(
            state.set_option_at(&RecordingView::default(), select, 100_000, Some(group)),
            Err(SelectError::NotOptionOrGroup)
        );
        assert!(lines.borrow().is_empty());
    }

    #[test]
    fn the_padding_limit_leaves_an_append_at_the_end_alone() {
        let (mut state, select, _) = page();
        let view = RecordingView::default();
        let [last, appended] = [(); 2].map(|()| state.create_node("option").unwrap());
        let lines = state.record_warnings();

        state
            .set_option_at(&view, select, 99_999, Some(last))
            .unwrap();
        assert_eq!(listed(&state, select).len(), 100_000);

        state
            .set_option_at(&view, select, 100_000, Some(appended))
            .unwrap();
        assert_eq!(listed(&state, select).get(100_000), Some(&appended));
        assert!(lines.borrow().is_empty());
    }

    #[rstest]
    #[case::id("id", "x", "x", Some(1))]
    #[case::name("name", "x", "x", Some(1))]
    #[case::no_match("id", "x", "y", None)]
    #[case::empty_name("id", "", "", None)]
    fn an_option_is_found_by_its_id_or_name(
        #[case] attribute: &str,
        #[case] value: &str,
        #[case] name: &str,
        #[case] want: Option<usize>,
    ) {
        let (mut state, select, listed) = page();
        state.set_attribute(listed[1], attribute, value).unwrap();
        state.set_attribute(listed[2], attribute, value).unwrap();

        assert_eq!(state.named_option(select, name), want.map(|i| listed[i]));
    }

    #[rstest]
    #[case::replace(1, 3)]
    #[case::append_after_padding(5, 5)]
    fn an_ancestor_of_the_select_set_at_an_index_is_refused(
        #[case] index: usize,
        #[case] length: usize,
    ) {
        let (mut state, select, _) = page();
        let view = RecordingView::default();
        let option = state.create_node("option").unwrap();
        state.append_child(&view, BODY, option).unwrap();
        state.append_child(&view, option, select).unwrap();

        assert_eq!(
            state.set_option_at(&view, select, index, Some(option)),
            Err(SelectError::Hierarchy)
        );
        assert_eq!(listed(&state, select).len(), length);
    }

    #[rstest]
    #[case::none(None, 3)]
    #[case::node(Some(1), 1)]
    fn an_option_is_added_before_an_element_else_last(
        #[case] before: Option<usize>,
        #[case] want: usize,
    ) {
        let (mut state, select, before_ids) = page();
        let new = state.create_node("option").unwrap();
        let before = before.map_or(OptionBefore::None, |i| OptionBefore::Node(before_ids[i]));

        let edit = state
            .add_option(&RecordingView::default(), select, new, before)
            .unwrap();

        assert_eq!(listed(&state, select)[want], new);
        assert_eq!(placed_ids(&edit), [new]);
    }

    #[rstest]
    #[case::first(0, 0)]
    #[case::past_the_end(9, 3)]
    #[case::negative(-1, 3)]
    fn an_option_is_added_at_an_index_else_last(#[case] index: i64, #[case] want: usize) {
        let (mut state, select, _) = page();
        let new = state.create_node("option").unwrap();

        state
            .add_option(
                &RecordingView::default(),
                select,
                new,
                OptionBefore::Index(index),
            )
            .unwrap();

        assert_eq!(listed(&state, select)[want], new);
    }

    #[test]
    fn an_option_added_before_an_option_of_an_optgroup_goes_into_it() {
        let (mut state, select, _) = page();
        let view = RecordingView::default();
        let group = state.create_node("optgroup").unwrap();
        let inner = state.create_node("option").unwrap();
        state.append_child(&view, group, inner).unwrap();
        state
            .add_option(&view, select, group, OptionBefore::None)
            .unwrap();
        let new = state.create_node("option").unwrap();

        state
            .add_option(&view, select, new, OptionBefore::Node(inner))
            .unwrap();

        assert_eq!(state.tree().get(group).unwrap().children(), [new, inner]);
    }

    #[test]
    fn an_option_added_before_itself_stays() {
        let (mut state, select, [_, b, _]) = page();

        let edit = state.add_option(&RecordingView::default(), select, b, OptionBefore::Node(b));

        assert_eq!(edit, Ok(OptionsEdit::default()));
    }

    #[test]
    fn adding_an_element_that_is_no_option_or_optgroup_is_refused() {
        let (mut state, select, _) = page();
        let div = state.create_node("div").unwrap();

        assert_eq!(
            state.add_option(&RecordingView::default(), select, div, OptionBefore::None),
            Err(SelectError::NotOptionOrGroup)
        );
    }

    #[test]
    fn adding_an_ancestor_of_the_select_is_refused_before_the_reference_is_checked() {
        let (mut state, select, _) = page();
        let view = RecordingView::default();
        let group = state.create_node("optgroup").unwrap();
        state.append_child(&view, BODY, group).unwrap();
        state.append_child(&view, group, select).unwrap();

        assert_eq!(
            state.add_option(&view, select, group, OptionBefore::Node(BODY)),
            Err(SelectError::Hierarchy)
        );
    }

    #[test]
    fn adding_an_optgroup_before_its_own_option_is_refused() {
        let (mut state, select, _) = page();
        let view = RecordingView::default();
        let group = state.create_node("optgroup").unwrap();
        let inner = state.create_node("option").unwrap();
        state.append_child(&view, group, inner).unwrap();
        state.append_child(&view, select, group).unwrap();

        assert_eq!(
            state.add_option(&view, select, group, OptionBefore::Node(inner)),
            Err(SelectError::Hierarchy)
        );
    }

    #[test]
    fn adding_before_an_element_outside_the_select_is_refused() {
        let (mut state, select, _) = page();
        let new = state.create_node("option").unwrap();

        assert_eq!(
            state.add_option(
                &RecordingView::default(),
                select,
                new,
                OptionBefore::Node(BODY)
            ),
            Err(SelectError::NotFound)
        );
    }

    #[rstest]
    #[case::negative(-1)]
    #[case::past_the_end(3)]
    fn removing_an_option_out_of_range_does_nothing(#[case] index: i64) {
        let (mut state, select, before) = page();

        let edit = state.remove_option_at(&RecordingView::default(), select, index);

        assert_eq!(edit, OptionsEdit::default());
        assert_eq!(listed(&state, select), before);
    }
}
