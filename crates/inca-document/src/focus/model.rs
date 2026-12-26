// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The focus model: the nodes that take focus, the node that holds focus, the queued requests it
//! replays, the transitions it reports and the focus a tree change takes.

use std::collections::{HashSet, VecDeque};

use inca_node::{NodeId, VirtualTree};
use inca_style::StyleCache;

use super::follow::Checked;
use super::{RadioMemory, Start};
use inca_node::form::input_kind;

/// What changed since [`FocusModel::plan_frame`] was last called.
#[derive(Debug, Clone, Copy, Default)]
pub struct FocusTransition {
    pub(super) blurred: Option<NodeId>,
    pub(super) focused: Option<NodeId>,
}

impl FocusTransition {
    /// The window lost (`active` false) or regained the focus of `node`. The node keeps its focus
    /// in the tree. No other node is involved.
    #[must_use]
    pub fn window_activation(node: NodeId, active: bool) -> Self {
        Self {
            blurred: (!active).then_some(node),
            focused: active.then_some(node),
        }
    }

    /// The node that lost focus.
    #[must_use]
    pub fn blurred(&self) -> Option<NodeId> {
        self.blurred
    }

    /// The node that took focus.
    #[must_use]
    pub fn focused(&self) -> Option<NodeId> {
        self.focused
    }
}

/// A focus or blur request left for the next frame to apply.
#[derive(Debug, Clone)]
pub(super) enum PendingFocus {
    /// Focus the node, and scroll it into view when `scroll` is set. `visible` says how the focus
    /// is indicated.
    Focus {
        node: NodeId,
        scroll: bool,
        visible: Visible,
    },
    /// Focus the first of `nodes` that takes focus at the frame.
    First {
        nodes: Vec<NodeId>,
        scroll: bool,
        visible: bool,
    },
    Blur(NodeId),
}

/// How a focus request has its focus indicated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Visible {
    /// No option, so the indication follows the replay.
    Unset,
    /// By the last input at the frame, as a pointer focus does when the input is a key.
    Pointer,
    /// The option a script passed.
    Set(bool),
}

/// The kind of the last user input that counts for the indication of a focus.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum LastInput {
    #[default]
    None,
    Keyboard,
    Pointer,
}

/// The focus the queued requests leave: the node, whether its focus is indicated and the
/// indication of the last node that held focus.
pub(super) struct Replay {
    pub(super) node: Option<NodeId>,
    pub(super) indicated: bool,
    pub(super) last: Option<bool>,
}

/// Whether the node takes keyboard input: a text-entry `input`, a `textarea` or a `select`.
pub(super) fn takes_keyboard_input(tree: &VirtualTree, node_id: NodeId) -> bool {
    tree.get(node_id).is_some_and(|node| {
        node.is_html("textarea")
            || node.is_html("select")
            || (node.is_html("input") && input_kind(node).takes_keyboard_input())
    })
}

/// The nodes that can take focus, the node focused as of the last frame this was checked, and
/// every pending request left by a caller that had no window at hand, oldest first. Two requests
/// queued before the next frame both apply, in order.
///
/// A tree change that takes focus from a node (see [`FocusModel::drop_focus_in`]) owes the window
/// a blur. The next [`FocusModel::plan_frame`] pays it.
#[derive(Debug, Default)]
pub struct FocusModel {
    // The nodes that take focus as of the last frame.
    pub(super) tracked: HashSet<NodeId>,
    pub(super) focused: Option<NodeId>,
    // Whether the focus of `focused` is indicated.
    pub(super) indicated: bool,
    // The indication of the last node that held focus. Absent until a node has held focus.
    pub(super) last_indicated: Option<bool>,
    pub(super) last_input: LastInput,
    // The indication the next focus of the node gets, set by a press, a Tab move or a request.
    pub(super) next_indicated: Option<(NodeId, bool)>,
    // The node the window focused when last asked, owed blur or not. See `observe_node`. Read
    // through `held`, except where `plan_frame` starts its simulated platform focus.
    pub(super) observed: Option<NodeId>,
    pub(super) pending: VecDeque<PendingFocus>,
    // The node a tree change took focus from. The next `plan_frame`
    // releases the window's focus if it still rests on it.
    pub(super) blur_owed: Option<NodeId>,
    // Set while the window is inactive, after the focused node got its `blur`.
    pub(super) window_blurred: bool,
    /// Nodes whose `tabindex` changed and wait for the next re-check.
    pub(super) tab_dirty: HashSet<NodeId>,
    /// Roots of subtrees that wait to be marked in `tab_dirty`.
    pub(crate) subtree_roots: HashSet<NodeId>,
    /// What the last re-check saw.
    pub(super) checked: Checked,
    /// Where the next Tab starts while no node is focused.
    pub(super) start: Option<Start>,
    /// The nodes of a `First` request that the last frames passed over, since they could not take
    /// focus.
    pub(super) skipped: Vec<NodeId>,
    /// The member focused last of each radio button group.
    pub(super) radio: RadioMemory,
}

impl FocusModel {
    /// Whether a request, a changed `tabindex` or attribute or a blur owed by a tree change waits
    /// for [`Self::plan_frame`].
    #[must_use]
    pub fn has_queued_work(&self) -> bool {
        !self.pending.is_empty()
            || !self.tab_dirty.is_empty()
            || !self.subtree_roots.is_empty()
            || self.blur_owed.is_some()
    }

    /// The node holding focus when the window focuses `window_focus`. A node whose focus a tree
    /// change took is not held.
    #[must_use]
    pub fn held_node(&self, window_focus: Option<NodeId>) -> Option<NodeId> {
        window_focus.filter(|&id| self.blur_owed != Some(id))
    }

    /// The node holding focus as of the last observed platform focus.
    pub(super) fn held(&self) -> Option<NodeId> {
        self.held_node(self.observed)
    }

    /// The node a press focuses: the first node of `path`, the pressed node and then its
    /// ancestors, that takes focus as of the last frame.
    #[must_use]
    pub fn press_target(&self, path: &[NodeId]) -> Option<NodeId> {
        path.iter().copied().find(|id| self.tracked.contains(id))
    }

    /// Records the node the window focuses now, and the radio member of `tree` that a press
    /// focused. Call it before a read of [`Self::active_node`], so the read starts from the focus
    /// the window applied itself.
    pub fn observe_node(&mut self, tree: &VirtualTree, window_focus: Option<NodeId>) {
        // A change that a turn makes after the press can still drop the member.
        if let Some(node) = window_focus.filter(|&node| Some(node) != self.observed) {
            self.radio.record_moved(tree, node, usize::MAX);
        }
        self.observed = window_focus;
    }

    /// The node holding focus once the queued requests apply. It starts from the node last
    /// observed, drops it when a queued check removes its focusability, then replays the queue in
    /// order.
    #[must_use]
    pub fn active_node(&self, tree: &VirtualTree, cache: &StyleCache) -> Option<NodeId> {
        self.replay(tree, cache).node
    }

    /// The node that style rules treat as focused: [`Self::active_node`], or none while the
    /// window is inactive.
    #[must_use]
    pub fn visual_focus(&self, tree: &VirtualTree, cache: &StyleCache) -> Option<NodeId> {
        self.visual_indication(tree, cache).0
    }

    /// [`Self::visual_focus`] with whether its focus is indicated.
    #[must_use]
    pub fn visual_indication(
        &self,
        tree: &VirtualTree,
        cache: &StyleCache,
    ) -> (Option<NodeId>, bool) {
        let replay = self.replay(tree, cache);
        match replay.node.filter(|_| !self.window_blurred) {
            Some(node) => (Some(node), replay.indicated),
            None => (None, false),
        }
    }

    fn replay(&self, tree: &VirtualTree, cache: &StyleCache) -> Replay {
        let focus = self.held_match_focus(tree);
        let held = self
            .held()
            .filter(|&id| self.focusable_after_frame(tree, cache, id, focus));
        let mut replay = self.replay_from(tree, held);
        for request in &self.pending {
            self.replay_request(tree, cache, &mut replay, request);
        }
        replay
    }

    /// Replays `request` on `replay`, a focus only when its node takes focus with the focus of
    /// `replay`. Gives the node a focus request focused. The query before the frame and the plan of
    /// the frame both replay the queue with it, so they agree.
    pub(super) fn replay_request(
        &self,
        tree: &VirtualTree,
        cache: &StyleCache,
        replay: &mut Replay,
        request: &PendingFocus,
    ) -> Option<NodeId> {
        let focus = self.match_focus(replay.node, replay.indicated);
        let takes_focus = |node| Self::tab_index_of(tree, cache, node, focus).is_some();
        match *request {
            PendingFocus::Focus { node, visible, .. } if takes_focus(node) => {
                self.replay_focus(tree, replay, node, visible);
                Some(node)
            }
            PendingFocus::Focus { .. } => None,
            PendingFocus::First {
                ref nodes, visible, ..
            } => {
                let node = nodes.iter().copied().find(|&node| takes_focus(node))?;
                self.replay_focus(tree, replay, node, Visible::Set(visible));
                Some(node)
            }
            PendingFocus::Blur(id) => {
                replay.blur(id);
                None
            }
        }
    }

    /// The replay that starts with `node` holding focus.
    pub(super) fn replay_from(&self, tree: &VirtualTree, node: Option<NodeId>) -> Replay {
        let indicated = node.is_some_and(|node| self.indication_of(tree, node));
        Replay {
            node,
            indicated,
            last: node.map(|_| indicated).or(self.last_indicated),
        }
    }

    /// Replays a focus of `node`, which takes focus, with the `focusVisible` option of its request.
    pub(super) fn replay_focus(
        &self,
        tree: &VirtualTree,
        replay: &mut Replay,
        node: NodeId,
        visible: Visible,
    ) {
        let visible = match visible {
            Visible::Unset => None,
            Visible::Pointer => {
                Some(self.last_input == LastInput::Keyboard || takes_keyboard_input(tree, node))
            }
            Visible::Set(visible) => Some(visible),
        };
        if replay.node == Some(node) {
            if visible == Some(true) {
                replay.indicated = true;
                replay.last = Some(true);
            }
            return;
        }
        let indicated = visible.unwrap_or_else(|| {
            self.last_input == LastInput::Keyboard
                || takes_keyboard_input(tree, node)
                || replay.last.unwrap_or(true)
        });
        *replay = Replay {
            node: Some(node),
            indicated,
            last: Some(indicated),
        };
    }

    /// Whether the focus of `node`, which holds the platform focus, is indicated.
    pub(super) fn indication_of(&self, tree: &VirtualTree, node: NodeId) -> bool {
        if self.focused == Some(node) {
            return self.indicated;
        }
        match self.next_indicated {
            Some((expected, indicated)) if expected == node => indicated,
            _ => self.last_input == LastInput::Keyboard || takes_keyboard_input(tree, node),
        }
    }

    /// Writes the indication of the focused node, and so the last indication.
    pub(super) fn set_indicated(&mut self, indicated: bool) {
        self.indicated = indicated;
        self.last_indicated = Some(indicated);
    }

    /// Records the indication of the focus of `node`: at once when it holds the focus, else for
    /// the focus it takes next.
    pub(super) fn indicate(&mut self, node: NodeId, indicated: bool) {
        if self.focused == Some(node) {
            self.set_indicated(indicated);
        } else {
            self.next_indicated = Some((node, indicated));
        }
    }

    /// A key press, `counts` when it shows the focus (not a lone Control, Meta or Alt, and not with
    /// one held). It makes the last input keyboard and indicates the focused node and the node a
    /// press focused before the frame. Returns whether an indication changed.
    pub fn key_pressed(&mut self, counts: bool) -> bool {
        if !counts {
            return false;
        }
        self.last_input = LastInput::Keyboard;
        let before = (self.indicated, self.next_indicated);
        if let Some(node) = self.focused {
            self.indicate(node, true);
        }
        if let Some((node, _)) = self.next_indicated {
            self.indicate(node, true);
        }
        let focused_changed = self.focused.is_some() && !before.0;
        let pending_changed = before
            .1
            .is_some_and(|(node, indicated)| !indicated && Some(node) != self.focused);
        focused_changed || pending_changed
    }

    /// Records that the window lost (`blurred`) or regained focus after the focused node's `blur`
    /// or `focus` was reported.
    pub fn set_window_blurred(&mut self, blurred: bool) {
        self.window_blurred = blurred;
    }

    /// Drops the queued focus requests for the nodes that `gone` names. A `First` request loses
    /// those nodes, and is dropped when none is left. The positions that the stale marks count
    /// follow the requests that stay.
    fn drop_requests(&mut self, gone: impl Fn(NodeId) -> bool) {
        let mut kept = Vec::with_capacity(self.pending.len());
        for mut request in std::mem::take(&mut self.pending) {
            let keep = match &mut request {
                PendingFocus::Focus { node, .. } => !gone(*node),
                PendingFocus::First { nodes, .. } => {
                    nodes.retain(|&node| !gone(node));
                    !nodes.is_empty()
                }
                PendingFocus::Blur(_) => true,
            };
            kept.push(keep);
            if keep {
                self.pending.push_back(request);
            }
        }
        for marker in self.radio.unrecorded.values_mut() {
            *marker = kept.iter().take(*marker).filter(|&&keep| keep).count();
        }
    }

    /// Drops `node_id` from the nodes that take focus, and any queued request to focus it. Call it
    /// for every node a destroyed subtree freed.
    pub fn forget(&mut self, node_id: NodeId) {
        self.tracked.remove(&node_id);
        self.tab_dirty.remove(&node_id);
        self.drop_requests(|node| node == node_id);
        self.radio.drop_members(|node| node == node_id);
        if self.focused == Some(node_id) {
            // The node is gone: nothing left to dispatch a "blur" to.
            self.focused = None;
        }
    }

    /// Takes focus from `node_id` and from every node below it at once. No
    /// `blur` or `focusout` is reported, and requests to focus those nodes
    /// are dropped. The window's own focus is released by the next
    /// [`Self::plan_frame`].
    pub fn drop_focus_in(&mut self, tree: &VirtualTree, node_id: NodeId) {
        let inside = |id: NodeId| tree.ancestors(id).any(|ancestor| ancestor == node_id);
        self.drop_requests(inside);
        self.radio.drop_members(inside);
        if let Some(held) = self.held().filter(|&id| inside(id)) {
            self.blur_owed = Some(held);
        }
        if self.focused.is_some_and(inside) {
            self.focused = None;
        }
    }
}

impl Replay {
    /// A queued blur of `node` releases it when it holds focus. The last indication stays.
    pub(super) fn blur(&mut self, node: NodeId) {
        if self.node == Some(node) {
            self.node = None;
            self.indicated = false;
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::{BODY, apply_frame, drawn, focusable, press, tab_first, tracked, tree_with};
    use inca_node::AttributeValue;
    use rstest::rstest;

    /// A `button` and a second node `tag` of `kind`, both tracked, the first one focused by a press
    /// or by Tab.
    fn after_focus(
        by_tab: bool,
        tag: &str,
        kind: Option<&str>,
    ) -> (
        VirtualTree,
        [NodeId; 2],
        FocusModel,
        crate::tests::FakeWindow,
    ) {
        let (mut tree, _) = crate::tests::rooted_tree(0);
        let first = focusable(&mut tree, "button", None);
        let second = focusable(&mut tree, tag, kind);
        let (mut model, mut window) = tracked(&tree, &[first, second]);
        if by_tab {
            tab_first(&mut model, &tree, &mut window);
        } else {
            press(&mut model, &tree, &mut window, first);
        }
        (tree, [first, second], model, window)
    }

    #[test]
    fn visual_focus_counts_a_queued_request() {
        let (tree, id) = tree_with("div", Some(AttributeValue::from("0")));
        let mut registry = FocusModel::default();
        registry.mark_tab_dirty(id);
        registry.request_focus(id, true);

        assert_eq!(registry.visual_focus(&tree, &StyleCache::new()), Some(id));
    }

    #[test]
    fn visual_focus_is_none_while_the_window_is_inactive() {
        let (tree, id) = tree_with("div", Some(AttributeValue::from("0")));
        let mut registry = FocusModel::default();
        registry.mark_tab_dirty(id);
        registry.request_focus(id, true);
        registry.set_window_blurred(true);

        assert_eq!(registry.visual_focus(&tree, &StyleCache::new()), None);
    }

    #[test]
    fn a_pending_blur_of_the_observed_node_clears_it() {
        let (tree, id) = tree_with("div", Some(AttributeValue::from("0")));
        let mut registry = FocusModel::default();
        registry.mark_tab_dirty(id);
        registry.observed = Some(id);
        registry.request_blur(id);
        assert_eq!(registry.active_node(&tree, &StyleCache::new()), None);
    }

    #[test]
    fn a_pending_blur_of_another_node_keeps_the_observed_one() {
        let (mut tree, id) = tree_with("div", Some(AttributeValue::from("0")));
        let other = tree.create_node("div").unwrap();
        let mut registry = FocusModel::default();
        registry.mark_tab_dirty(id);
        registry.observed = Some(id);
        registry.request_blur(other);
        assert_eq!(registry.active_node(&tree, &StyleCache::new()), Some(id));
    }

    #[test]
    fn a_pending_focus_on_an_unfocusable_node_changes_nothing() {
        let (mut tree, id) = tree_with("div", Some(AttributeValue::from("0")));
        let plain = tree.create_node("div").unwrap();
        let mut registry = FocusModel::default();
        registry.mark_tab_dirty(id);
        registry.observed = Some(id);
        registry.request_focus(plain, true);
        assert_eq!(registry.active_node(&tree, &StyleCache::new()), Some(id));
    }

    #[rstest::rstest]
    #[case::the_pressed_node(&[1, 0], Some(1))]
    #[case::an_ancestor(&[2, 1, 0], Some(1))]
    #[case::none(&[2], None)]
    fn the_press_target_is_the_first_ancestor_that_takes_focus(
        #[case] path: &[NodeId],
        #[case] target: Option<NodeId>,
    ) {
        let mut registry = FocusModel::default();
        registry.tracked.extend([0, 1]);

        assert_eq!(registry.press_target(path), target);
    }

    #[test]
    fn a_transition_names_its_nodes() {
        let lost = FocusTransition::window_activation(3, false);
        assert_eq!((lost.blurred(), lost.focused()), (Some(3), None));
        let regained = FocusTransition::window_activation(3, true);
        assert_eq!((regained.blurred(), regained.focused()), (None, Some(3)));
    }

    #[rstest]
    #[case::tab_then_script_focus(true, true)]
    #[case::press_then_script_focus(false, false)]
    fn a_focus_request_indicates_the_new_node_when_the_last_input_is_the_keyboard(
        #[case] by_tab: bool,
        #[case] expected: bool,
    ) {
        let (tree, [_, second], mut model, _) = after_focus(by_tab, "button", None);
        model.request_focus(second, false);

        assert_eq!(drawn(&model, &tree), (Some(second), expected));
    }

    #[rstest]
    #[case::text_input("input", None, true)]
    #[case::select("select", None, true)]
    #[case::textarea("textarea", None, true)]
    fn a_focus_request_after_a_press_indicates_a_node_that_takes_keyboard_input(
        #[case] tag: &str,
        #[case] kind: Option<&str>,
        #[case] expected: bool,
    ) {
        let (tree, [_, second], mut model, _) = after_focus(false, tag, kind);
        model.request_focus(second, false);

        assert_eq!(drawn(&model, &tree), (Some(second), expected));
    }

    #[rstest]
    #[case::true_after_a_press(false, true, true)]
    #[case::false_after_a_tab(true, false, false)]
    fn the_focus_visible_option_decides_the_indication(
        #[case] by_tab: bool,
        #[case] visible: bool,
        #[case] expected: bool,
    ) {
        let (tree, [_, second], mut model, _) = after_focus(by_tab, "button", None);
        model.request_focus_visible(second, false, visible);

        assert_eq!(drawn(&model, &tree), (Some(second), expected));
    }

    #[test]
    fn a_focus_request_with_no_earlier_focus_and_no_input_indicates() {
        let (mut tree, _) = crate::tests::rooted_tree(0);
        let button = focusable(&mut tree, "button", None);
        let (mut model, _) = tracked(&tree, &[button]);
        model.request_focus(button, false);

        assert_eq!(drawn(&model, &tree), (Some(button), true));
    }

    #[rstest]
    #[case::true_on_a_press_focused_node(false, Some(true), true)]
    #[case::false_on_an_indicated_node(true, Some(false), true)]
    #[case::none_on_a_press_focused_node(false, None, false)]
    fn a_focus_request_of_the_focused_node_changes_the_indication_only_to_true(
        #[case] by_tab: bool,
        #[case] visible: Option<bool>,
        #[case] expected: bool,
    ) {
        let (tree, [first, _], mut model, mut window) = after_focus(by_tab, "button", None);
        match visible {
            Some(visible) => model.request_focus_visible(first, false, visible),
            None => model.request_focus(first, false),
        }
        assert_eq!(drawn(&model, &tree), (Some(first), expected));

        let _ = apply_frame(&mut model, &tree, &mut window);

        assert_eq!(drawn(&model, &tree), (Some(first), expected));
    }

    #[test]
    fn a_focus_request_of_a_press_focused_text_input_indicates_it() {
        let (tree, [_, second], mut model, mut window) = after_focus(false, "input", None);
        press(&mut model, &tree, &mut window, second);
        model.request_focus(second, false);
        assert_eq!(drawn(&model, &tree), (Some(second), true));

        let _ = apply_frame(&mut model, &tree, &mut window);

        assert_eq!(drawn(&model, &tree), (Some(second), true));
    }

    #[test]
    fn a_focus_request_after_a_press_on_a_non_focusable_area_is_not_indicated() {
        let (tree, [_, second], mut model, mut window) = after_focus(false, "button", None);
        model.press_input(&tree, BODY, None);
        window.focus = None;
        let _ = apply_frame(&mut model, &tree, &mut window);
        model.request_focus(second, false);

        assert_eq!(drawn(&model, &tree), (Some(second), false));
    }

    #[test]
    fn a_focus_request_after_a_press_on_a_non_focusable_area_with_no_focus_indicates() {
        let (mut tree, _) = crate::tests::rooted_tree(0);
        let button = focusable(&mut tree, "button", None);
        let (mut model, _) = tracked(&tree, &[button]);
        model.press_input(&tree, BODY, None);
        model.request_focus(button, false);

        assert_eq!(drawn(&model, &tree), (Some(button), true));
    }

    #[test]
    fn a_key_then_a_press_on_a_non_focusable_area_keeps_the_next_script_focus_indicated() {
        let (tree, [first, second], mut model, mut window) = after_focus(false, "button", None);
        model.request_blur(first);
        let _ = apply_frame(&mut model, &tree, &mut window);
        model.key_pressed(true);
        model.press_input(&tree, BODY, None);
        model.request_focus(second, false);
        assert_eq!(drawn(&model, &tree), (Some(second), true));

        let _ = apply_frame(&mut model, &tree, &mut window);

        assert_eq!(drawn(&model, &tree), (Some(second), true));
    }

    #[rstest]
    #[case::after_a_press(false, false)]
    #[case::after_a_tab(true, true)]
    fn a_blur_and_focus_of_one_node_in_a_turn_keeps_its_indication(
        #[case] by_tab: bool,
        #[case] expected: bool,
    ) {
        let (tree, [first, _], mut model, mut window) = after_focus(by_tab, "button", None);
        model.request_blur(first);
        model.request_focus(first, false);
        assert_eq!(drawn(&model, &tree), (Some(first), expected));

        let _ = apply_frame(&mut model, &tree, &mut window);

        assert_eq!(drawn(&model, &tree), (Some(first), expected));
    }

    #[test]
    fn a_blur_and_focus_with_no_earlier_focus_indicates() {
        let (mut tree, _) = crate::tests::rooted_tree(0);
        let button = focusable(&mut tree, "button", None);
        let (mut model, _) = tracked(&tree, &[button]);
        model.request_blur(button);
        model.request_focus(button, false);

        assert_eq!(drawn(&model, &tree), (Some(button), true));
    }

    #[test]
    fn a_node_focused_after_a_script_blur_takes_the_indication_of_the_blurred_node() {
        let (tree, [first, second], mut model, mut window) = after_focus(false, "button", None);
        model.request_blur(first);
        let _ = apply_frame(&mut model, &tree, &mut window);
        model.request_focus(second, false);

        assert_eq!(drawn(&model, &tree), (Some(second), false));
    }

    #[rstest]
    #[case::a_counting_key(true, true)]
    #[case::a_key_that_does_not_count(false, false)]
    fn a_key_with_nothing_focused_decides_the_next_script_focus(
        #[case] counts: bool,
        #[case] expected: bool,
    ) {
        let (tree, [first, second], mut model, mut window) = after_focus(false, "button", None);
        model.request_blur(first);
        let _ = apply_frame(&mut model, &tree, &mut window);
        model.key_pressed(counts);
        model.request_focus(second, false);

        assert_eq!(drawn(&model, &tree), (Some(second), expected));
    }

    #[test]
    fn a_counting_key_indicates_a_press_focused_node_and_reports_it() {
        let (tree, [first, _], mut model, _) = after_focus(false, "button", None);

        assert!(model.key_pressed(true));
        assert_eq!(drawn(&model, &tree), (Some(first), true));
        assert!(!model.key_pressed(true));
    }

    #[rstest]
    #[case::a_counting_key(true, true)]
    #[case::a_key_that_does_not_count(false, false)]
    fn a_key_before_the_frame_decides_the_indication_of_the_node_a_press_focused(
        #[case] counts: bool,
        #[case] expected: bool,
    ) {
        let (tree, [_, second], mut model, _) = after_focus(false, "button", None);
        model.press_input(&tree, second, Some(second));

        assert_eq!(model.key_pressed(counts), counts);

        assert_eq!(model.indication_of(&tree, second), expected);
    }

    #[test]
    fn a_blur_and_a_focus_after_a_press_keep_the_indication_the_query_gave() {
        let (mut tree, _) = crate::tests::rooted_tree(0);
        let first = focusable(&mut tree, "button", None);
        let field = focusable(&mut tree, "input", Some("text"));
        let last = focusable(&mut tree, "button", None);
        let (mut model, mut window) = tracked(&tree, &[first, field, last]);
        press(&mut model, &tree, &mut window, first);
        model.press_input(&tree, field, Some(field));
        window.focus = Some(field);
        model.request_blur(field);
        model.request_focus(last, false);
        model.observe_node(&tree, window.focus);
        let asked = drawn(&model, &tree);

        let _ = apply_frame(&mut model, &tree, &mut window);

        assert_eq!(asked, (Some(last), true));
        assert_eq!(drawn(&model, &tree), asked);
    }

    #[test]
    fn a_key_that_does_not_count_changes_nothing() {
        let (tree, [first, second], mut model, mut window) = after_focus(false, "button", None);

        assert!(!model.key_pressed(false));
        assert_eq!(drawn(&model, &tree), (Some(first), false));
        window.focus = Some(second);
        let _ = apply_frame(&mut model, &tree, &mut window);
        assert_eq!(drawn(&model, &tree), (Some(second), false));
    }

    #[test]
    fn a_counting_key_with_no_focused_node_reports_no_change() {
        let mut model = FocusModel::default();

        assert!(!model.key_pressed(true));
    }

    #[rstest]
    #[case::after_a_key_to_a_button(true, "button", None, true)]
    #[case::after_a_press_to_a_button(false, "button", None, false)]
    #[case::after_a_press_to_a_text_input(false, "input", None, true)]
    fn a_focus_the_platform_moves_follows_the_last_input_and_the_node(
        #[case] key: bool,
        #[case] tag: &str,
        #[case] kind: Option<&str>,
        #[case] expected: bool,
    ) {
        let (tree, [_, second], mut model, mut window) = after_focus(false, tag, kind);
        if key {
            model.key_pressed(true);
        }
        window.focus = Some(second);
        let _ = apply_frame(&mut model, &tree, &mut window);

        assert_eq!(drawn(&model, &tree), (Some(second), expected));
    }

    #[test]
    fn a_blur_by_script_clears_the_indication() {
        let (tree, [first, _], mut model, mut window) = after_focus(true, "button", None);
        model.request_blur(first);
        let _ = apply_frame(&mut model, &tree, &mut window);

        assert_eq!(drawn(&model, &tree), (None, false));
    }
}
