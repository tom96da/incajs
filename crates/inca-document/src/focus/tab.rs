// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Tab order: where a Tab press moves focus.

use inca_node::{NodeId, VirtualTree};
use inca_style::StyleCache;

use super::model::LastInput;
use super::{FocusModel, FocusPlan, FocusReveal, FocusStep, Start};

impl FocusModel {
    /// Plans a move of focus one tab stop forward, or `backward`, from the platform focus last
    /// observed. With no node focused, the move starts from the last press or focus (see
    /// [`Self::press_start`]). Past the last stop nothing holds focus, and the next Tab starts over
    /// at the first. A move that finds no stop forgets where it started. The transition is
    /// reported by the next [`Self::plan_frame`]. Returns the node that takes focus and a plan that
    /// gains its handle when it has none yet. The move also drops the scroll requests of earlier
    /// focus calls. From a node that no longer takes focus, the move goes to the nearest stop after
    /// its place in tree order (before it when `backward`), or forward with none after it to the
    /// first stop. A radio button group has one stop, its checked member or else the one focused
    /// last, and every member is a stop while it has neither.
    pub fn plan_tab(
        &mut self,
        tree: &VirtualTree,
        cache: &StyleCache,
        root: NodeId,
        backward: bool,
    ) -> (Option<NodeId>, FocusPlan) {
        let focused = self.held();
        let focus = self.held_match_focus(tree);
        let start = if focused.is_none() { self.start } else { None };
        let mut stops = Vec::new();
        let from = start.map(Start::node).or(focused);
        let mut from_at = None;
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let Some(node) = tree.get(id) else { continue };
            if from == Some(id) {
                from_at = Some(stops.len());
            }
            if self.focusable_after_frame(tree, cache, id, focus)
                && let Some(index) = Self::tab_index_of(tree, cache, id, focus)
            {
                stops.push((id, index));
            }
            stack.extend(node.children().iter().rev());
        }
        self.radio_stops(tree, &mut stops);
        let target = match (start, from.zip(from_at)) {
            (Some(Start::Press { .. }), Some((node, at))) => {
                after_press(&stops, node, at, backward)
            }
            (_, Some((node, at))) if stops.get(at).is_none_or(|stop| stop.0 != node) => {
                after_press(&stops, node, at, backward)
            }
            (Some(Start::Focus(node)), _) => next_stop(&stops, Some(node), backward),
            _ => next_stop(&stops, focused, backward),
        };
        match target {
            Some(node) => {
                self.last_input = LastInput::Keyboard;
                self.indicate(node, true);
            }
            None => self.start = None,
        }
        self.record_planned(tree, target);
        let plan = FocusPlan {
            gained: self.track(target),
            steps: vec![target.map_or(FocusStep::Blur, FocusStep::Focus)],
            reveal: FocusReveal::Replace(None),
            ..FocusPlan::default()
        };
        (target, plan)
    }

    /// Tracks `target`, so that a later re-check can take its handle back. Returns it when it had
    /// none, for the plan that focuses it to gain one.
    pub(super) fn track(&mut self, target: Option<NodeId>) -> Vec<NodeId> {
        target
            .into_iter()
            .filter(|&id| self.tracked.insert(id))
            .collect()
    }
}

/// The target of a Tab press. `stops` lists every focusable node with its
/// `tabindex` in tree order. Positive values come first in ascending order,
/// then 0 in tree order, and negative values are outside the order. Past either
/// end the result is `None`. From a node outside the order the result is the
/// nearest stop after it (before it when `backward`) in tree order, or forward
/// with no stop after it the first stop. `current` `None` starts at the first
/// (or, `backward`, last) stop.
fn next_stop(stops: &[(NodeId, i32)], current: Option<NodeId>, backward: bool) -> Option<NodeId> {
    // (sort key, tree position, node)
    let mut ordered: Vec<((bool, i32), usize, NodeId)> = stops
        .iter()
        .enumerate()
        .filter(|(_, (_, index))| *index >= 0)
        // A single integer key gives 0 and the largest positive index the same key.
        .map(|(pos, &(id, index))| ((index == 0, index), pos, id))
        .collect();
    ordered.sort_by_key(|&(key, ..)| key);
    let at = current.and_then(|id| ordered.iter().position(|&(_, _, node)| node == id));
    let found = match (current, at) {
        (Some(_), Some(at)) => {
            if backward {
                at.checked_sub(1).and_then(|i| ordered.get(i))
            } else {
                ordered.get(at + 1)
            }
        }
        (Some(id), None) => match stops.iter().position(|&(node, _)| node == id) {
            Some(here) if backward => ordered.iter().filter(|s| s.1 < here).max_by_key(|s| s.1),
            Some(here) => ordered
                .iter()
                .filter(|s| s.1 > here)
                .min_by_key(|s| s.1)
                .or_else(|| ordered.first()),
            None if backward => ordered.last(),
            None => ordered.first(),
        },
        (None, _) if backward => ordered.last(),
        (None, _) => ordered.first(),
    };
    found.map(|&(_, _, id)| id)
}

/// The target of a Tab press from `node`, which sits at `at` among `stops` in tree order and is a
/// pressed node or a node outside the order. Forward, it is the first stop after `node`, or with
/// none after it the first stop of the order when `node` is outside the order. Backward, it is the
/// last stop up to `node` itself.
fn after_press(stops: &[(NodeId, i32)], node: NodeId, at: usize, backward: bool) -> Option<NodeId> {
    let own = stops.get(at).filter(|&&(id, _)| id == node);
    let split = at + usize::from(own.is_some());
    let in_order = |stop: &&(NodeId, i32)| stop.1 >= 0;
    if backward {
        return stops[..split]
            .iter()
            .rev()
            .find(in_order)
            .map(|&(id, _)| id);
    }
    match stops[split..].iter().find(in_order) {
        Some(&(id, _)) => Some(id),
        None if own.is_some_and(|&(_, index)| index >= 0) => None,
        None => next_stop(stops, None, false),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::{
        BODY, DOCUMENT_ELEMENT, FakeWindow, Shown, apply_frame, rooted_tree, tracked,
    };
    use rstest::rstest;

    // Nodes 1 to 6 have tabindex 3, 1, 0, 0, -1 and the largest value.
    const STOPS: [(NodeId, i32); 6] = [(1, 3), (2, 1), (3, 0), (4, 0), (5, -1), (6, i32::MAX)];

    fn walk(stops: &[(NodeId, i32)], start: Option<NodeId>, backward: bool) -> Vec<Option<NodeId>> {
        let mut current = start;
        let mut moves = Vec::new();
        for _ in 0..stops.len() + 2 {
            let target = next_stop(stops, current, backward);
            moves.push(target);
            current = target;
        }
        moves
    }

    #[test]
    fn next_stop_orders_positive_values_then_zeros_in_tree_order() {
        assert_eq!(
            walk(&STOPS, None, false),
            [
                Some(2),
                Some(1),
                Some(6),
                Some(3),
                Some(4),
                None,
                Some(2),
                Some(1)
            ]
        );
        assert_eq!(
            walk(&STOPS, None, true),
            [
                Some(4),
                Some(3),
                Some(6),
                Some(1),
                Some(2),
                None,
                Some(4),
                Some(3)
            ]
        );
    }

    #[test]
    fn next_stop_from_a_negative_stop_continues_in_tree_order() {
        assert_eq!(next_stop(&STOPS, Some(5), false), Some(6));
        assert_eq!(next_stop(&STOPS, Some(5), true), Some(4));
        let stops = [(1, 3), (2, -1), (3, 0), (4, 1)];
        assert_eq!(next_stop(&stops, Some(2), false), Some(3));
        assert_eq!(next_stop(&stops, Some(2), true), Some(1));
        let stops = [(1, 1), (2, 0), (3, -1)];
        assert_eq!(next_stop(&stops, Some(3), false), Some(1));
        let stops = [(1, -1), (2, 1)];
        assert_eq!(next_stop(&stops, Some(1), true), None);
    }

    #[test]
    fn next_stop_from_an_unknown_node_starts_at_an_end() {
        assert_eq!(next_stop(&STOPS, Some(99), false), Some(2));
        assert_eq!(next_stop(&STOPS, Some(99), true), Some(4));
    }

    #[rstest]
    #[case::forward(false)]
    #[case::backward(true)]
    fn next_stop_is_none_without_a_reachable_stop(#[case] backward: bool) {
        assert_eq!(next_stop(&[], None, backward), None);
        assert_eq!(next_stop(&[(1, -1)], None, backward), None);
    }

    /// Three tab stops under `body`, all with a handle, and a model that applied them.
    fn three_stops() -> (VirtualTree, [NodeId; 3], FocusModel, FakeWindow) {
        let (tree, ids) = rooted_tree(3);
        let mut model = FocusModel::default();
        let mut surface = FakeWindow::default();
        for &id in &ids {
            model.mark_tab_dirty(id);
        }
        let _ = apply_frame(&mut model, &tree, &mut surface);
        (tree, [ids[0], ids[1], ids[2]], model, surface)
    }

    fn tab(
        (tree, _, model, surface): &mut (VirtualTree, [NodeId; 3], FocusModel, FakeWindow),
        backward: bool,
    ) -> Option<NodeId> {
        crate::tests::tab(model, tree, surface, backward)
    }

    #[rstest]
    #[case::forward(false, 0)]
    #[case::backward(true, 2)]
    fn tab_from_no_focus_takes_the_first_or_last_stop(#[case] backward: bool, #[case] stop: usize) {
        let mut stops = three_stops();
        let expected = stops.1[stop];

        assert_eq!(tab(&mut stops, backward), Some(expected));
        assert_eq!(stops.3.focus, Some(expected));
    }

    #[rstest]
    #[case::forward(false, 2)]
    #[case::backward(true, 0)]
    fn tab_from_a_focused_stop_takes_its_neighbour(#[case] backward: bool, #[case] stop: usize) {
        let mut stops = three_stops();
        stops.3.focus = Some(stops.1[1]);
        let expected = stops.1[stop];

        assert_eq!(tab(&mut stops, backward), Some(expected));
    }

    #[rstest]
    #[case::forward_takes_the_next_stop(false, 2)]
    #[case::backward_takes_the_pressed_stop(true, 1)]
    fn tab_after_a_press_on_a_stop_continues_from_it(#[case] backward: bool, #[case] stop: usize) {
        let mut stops = three_stops();
        let pressed = stops.1[1];
        stops.2.press_start(pressed, DOCUMENT_ELEMENT, None);
        let expected = stops.1[stop];

        assert_eq!(tab(&mut stops, backward), Some(expected));
    }

    #[test]
    fn tab_past_the_last_stop_blurs_and_forgets_where_tab_started() {
        let mut stops = three_stops();
        stops.3.focus = Some(stops.1[2]);
        stops.2.press_start(stops.1[2], DOCUMENT_ELEMENT, None);

        assert_eq!(tab(&mut stops, false), None);
        assert_eq!(stops.3.focus, None);
        assert_eq!(stops.2.start_node(), None);
    }

    #[test]
    fn tab_skips_a_stop_without_a_handle() {
        let mut stops = three_stops();
        stops.3.handles.remove(&stops.1[0]);
        stops.2.tracked.remove(&stops.1[0]);
        let expected = stops.1[1];

        assert_eq!(tab(&mut stops, false), Some(expected));
    }

    #[test]
    fn a_tab_move_drops_the_scroll_requests_of_earlier_focus_calls() {
        let mut stops = three_stops();
        stops.2.request_focus(stops.1[0], true);
        let _ = apply_frame(&mut stops.2, &stops.0, &mut stops.3);

        let _ = tab(&mut stops, false);

        assert_eq!(stops.3.take_reveals(), (vec![], vec![]));
    }

    #[test]
    fn a_tab_move_indicates_the_focus_after_a_press_unindicated_it() {
        let mut stops = three_stops();
        let (first, second) = (stops.1[0], stops.1[1]);
        crate::tests::press(&mut stops.2, &stops.0, &mut stops.3, first);
        assert_eq!(
            crate::tests::drawn(&stops.2, &stops.0),
            (Some(first), false)
        );

        tab(&mut stops, false);
        let _ = apply_frame(&mut stops.2, &stops.0, &mut stops.3);

        assert_eq!(
            crate::tests::drawn(&stops.2, &stops.0),
            (Some(second), true)
        );
    }

    #[test]
    fn a_press_after_a_tab_move_leaves_the_focus_of_the_tab_indicated() {
        let mut stops = three_stops();
        let first = stops.1[0];
        tab(&mut stops, false);
        stops.2.press_start(first, DOCUMENT_ELEMENT, None);
        stops.2.press_input(&stops.0, first, None);
        let _ = apply_frame(&mut stops.2, &stops.0, &mut stops.3);

        assert_eq!(crate::tests::drawn(&stops.2, &stops.0), (Some(first), true));
    }

    type Spec<'a> = (&'a str, &'a [(&'a str, &'a str)]);

    /// Nodes of `spec` under `body`, in order, each tracked by a model that applied them.
    fn nodes(spec: &[Spec]) -> (VirtualTree, Vec<NodeId>, FocusModel, FakeWindow) {
        let (mut tree, _) = rooted_tree(0);
        let ids: Vec<NodeId> = spec
            .iter()
            .map(|&(tag, attributes)| {
                let id = tree.create_node(tag).unwrap();
                tree.append_child(BODY, id).unwrap();
                for &(key, value) in attributes {
                    tree.set_attribute(id, key, value).unwrap();
                }
                id
            })
            .collect();
        let (model, surface) = tracked(&tree, &ids);
        (tree, ids, model, surface)
    }

    const STOP: Spec = ("div", &[("tabindex", "0")]);
    const PLAIN: Spec = ("div", &[]);
    const NEGATIVE: Spec = ("div", &[("tabindex", "-1")]);
    const POSITIVE: Spec = ("div", &[("tabindex", "1")]);

    #[rstest]
    #[case::next_stop(&[STOP, PLAIN, STOP], 1, false, Some(2))]
    #[case::previous_stop(&[STOP, PLAIN, STOP], 1, true, Some(0))]
    #[case::none_after_the_last_stop(&[STOP, STOP], 1, false, None)]
    #[case::first_stop_after_a_trailing_node(&[STOP, STOP, PLAIN], 2, false, Some(0))]
    #[case::none_before_the_first_stop_backward(&[PLAIN, STOP, STOP], 0, true, None)]
    #[case::forward_skips_a_negative_stop(&[PLAIN, NEGATIVE, STOP], 0, false, Some(2))]
    #[case::backward_skips_a_negative_stop(&[STOP, NEGATIVE, PLAIN], 2, true, Some(0))]
    #[case::first_stop_after_a_trailing_negative_stop(&[STOP, NEGATIVE], 1, false, Some(0))]
    #[case::ignores_a_positive_tabindex(&[PLAIN, STOP, POSITIVE], 0, false, Some(1))]
    fn tab_after_a_press_follows_the_tree_order_from_the_pressed_node(
        #[case] tabindex: &[Spec],
        #[case] pressed: usize,
        #[case] backward: bool,
        #[case] expected: Option<usize>,
    ) {
        let (tree, ids, mut model, mut surface) = nodes(tabindex);
        model.press_start(ids[pressed], DOCUMENT_ELEMENT, None);

        let target = crate::tests::tab(&mut model, &tree, &mut surface, backward);

        assert_eq!(target, expected.map(|at| ids[at]));
    }

    #[test]
    fn tab_from_a_focused_node_ignores_the_press_start() {
        let (tree, ids, mut model, mut surface) = nodes(&[STOP, STOP, STOP]);
        model.request_focus(ids[0], false);
        let _ = apply_frame(&mut model, &tree, &mut surface);
        model.press_start(ids[2], DOCUMENT_ELEMENT, None);

        assert_eq!(
            crate::tests::tab(&mut model, &tree, &mut surface, false),
            Some(ids[1])
        );
    }

    #[test]
    fn tab_after_a_blur_continues_from_the_blurred_node() {
        let (tree, ids, mut model, mut surface) = nodes(&[STOP, STOP, STOP]);
        model.request_focus(ids[1], false);
        let _ = apply_frame(&mut model, &tree, &mut surface);
        model.request_blur(ids[1]);
        let _ = apply_frame(&mut model, &tree, &mut surface);

        assert_eq!(
            crate::tests::tab(&mut model, &tree, &mut surface, false),
            Some(ids[2])
        );
    }

    #[test]
    fn a_dropped_focus_leaves_no_node_active() {
        let (tree, ids, mut model, mut surface) = nodes(&[STOP, STOP]);
        model.request_focus(ids[1], false);
        let _ = apply_frame(&mut model, &tree, &mut surface);
        model.observe_node(&tree, surface.focus);

        model.drop_focus_in(&tree, ids[1]);

        assert_eq!(model.active_node(&tree, &StyleCache::new()), None);
    }

    #[test]
    fn tab_after_a_drop_continues_after_the_dropped_node() {
        let (tree, ids, mut model, mut surface) = nodes(&[STOP, STOP, STOP]);
        model.request_focus(ids[1], false);
        let _ = apply_frame(&mut model, &tree, &mut surface);
        model.observe_node(&tree, surface.focus);
        model.drop_focus_in(&tree, ids[1]);

        assert_eq!(
            crate::tests::tab(&mut model, &tree, &mut surface, false),
            Some(ids[2])
        );
    }

    const LINK_BETWEEN_BUTTONS: &[Spec] =
        &[("button", &[]), ("a", &[("href", "u")]), ("button", &[])];
    const LINK_LAST: &[Spec] = &[("button", &[]), ("a", &[("href", "u")])];
    const LINK_FIRST: &[Spec] = &[("a", &[("href", "u")]), ("button", &[])];
    const POSITIVES: &[Spec] = &[
        ("button", &[("tabindex", "1")]),
        ("div", &[("tabindex", "0")]),
        ("button", &[]),
        ("button", &[("tabindex", "2")]),
    ];
    const DIV_BETWEEN_BUTTONS: &[Spec] = &[
        ("button", &[]),
        ("div", &[("tabindex", "0")]),
        ("button", &[]),
    ];

    #[rstest]
    #[case::link_forward(LINK_BETWEEN_BUTTONS, (1, "href"), false, Some(2))]
    #[case::link_backward(LINK_BETWEEN_BUTTONS, (1, "href"), true, Some(0))]
    #[case::div_forward(DIV_BETWEEN_BUTTONS, (1, "tabindex"), false, Some(2))]
    #[case::none_after_forward(LINK_LAST, (1, "href"), false, Some(0))]
    #[case::none_before_backward(LINK_FIRST, (0, "href"), true, None)]
    #[case::positive_after_removed(POSITIVES, (1, "tabindex"), false, Some(2))]
    fn a_tab_move_from_a_node_that_lost_its_stop_continues_in_tree_order(
        #[case] spec: &[Spec],
        #[case] lost: (usize, &str),
        #[case] backward: bool,
        #[case] expected: Option<usize>,
    ) {
        let (mut tree, ids, mut model, mut surface) = nodes(spec);
        model.request_focus(ids[lost.0], false);
        let _ = apply_frame(&mut model, &tree, &mut surface);
        tree.remove_attribute(ids[lost.0], lost.1).unwrap();
        model.mark_tab_dirty(ids[lost.0]);
        let _ = apply_frame(&mut model, &tree, &mut surface);

        let target = crate::tests::tab(&mut model, &tree, &mut surface, backward);

        assert_eq!(target, expected.map(|at| ids[at]));
    }

    #[test]
    fn a_second_tab_after_the_wrap_to_the_first_stop_focuses_nothing() {
        let (mut tree, ids, mut model, mut surface) =
            nodes(&[("button", &[]), ("a", &[("href", "u")])]);
        model.request_focus(ids[1], false);
        let _ = apply_frame(&mut model, &tree, &mut surface);
        tree.remove_attribute(ids[1], "href").unwrap();
        model.mark_tab_dirty(ids[1]);
        let _ = apply_frame(&mut model, &tree, &mut surface);

        let first = crate::tests::tab(&mut model, &tree, &mut surface, false);
        let _ = apply_frame(&mut model, &tree, &mut surface);
        let second = crate::tests::tab(&mut model, &tree, &mut surface, false);

        assert_eq!((first, second), (Some(ids[0]), None));
    }

    #[test]
    fn a_tab_move_from_a_focused_a_that_lost_href_before_the_frame_continues_after_it() {
        let (mut tree, ids, mut model, mut surface) = nodes(LINK_BETWEEN_BUTTONS);
        model.request_focus(ids[1], false);
        let _ = apply_frame(&mut model, &tree, &mut surface);
        tree.remove_attribute(ids[1], "href").unwrap();

        assert_eq!(
            crate::tests::tab(&mut model, &tree, &mut surface, false),
            Some(ids[2])
        );
    }

    /// A shown page with the focused `a`, then `b`, which the class `h` hides, and `c`.
    fn three_with_a_hidden_b() -> Shown {
        let mut shown = Shown::new(concat!(
            "<style>.h { display: none }</style>",
            "<button id=a></button><button id=b class=h></button><button id=c></button>"
        ));
        shown.focus("a");
        shown
    }

    #[rstest]
    #[case::shown("b", "", "b")]
    #[case::hidden("c", "h", "none")]
    fn tab_after_a_class_write_and_before_a_frame_sees_it(
        #[case] id: &str,
        #[case] class: &str,
        #[case] want: &str,
    ) {
        let mut shown = three_with_a_hidden_b();
        let node = shown.id(id);
        shown.document.set_attribute(node, "class", class).unwrap();

        assert_eq!(shown.tab(false), want);
    }

    #[rstest]
    #[case::untracked("", &["b"])]
    #[case::tracked("h", &[])]
    fn a_tab_plan_gains_the_target_without_a_handle(#[case] class: &str, #[case] gained: &[&str]) {
        let mut shown = three_with_a_hidden_b();
        let b = shown.id("b");
        shown.document.set_attribute(b, "class", class).unwrap();
        shown.document.observe_focus(shown.window.focus);

        let (_, plan) = shown.document.plan_tab(false);

        let want: Vec<NodeId> = gained.iter().map(|name| shown.id(name)).collect();
        assert_eq!(plan.gained, want);
        assert!(shown.document.focus().has_queued_work());
    }

    #[test]
    fn a_tab_target_that_is_hidden_again_before_the_frame_loses_focus() {
        let mut shown = three_with_a_hidden_b();
        let b = shown.id("b");
        shown.document.set_attribute(b, "class", "").unwrap();
        shown.tab(false);

        shown.document.set_attribute(b, "class", "h").unwrap();
        shown.frame();

        assert_eq!(shown.window.focus, None);
    }
}
