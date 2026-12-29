// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document on its focus and its reveals: the focus and blur requests, the
//! re-checks a change queues, the plan of each frame and of a Tab move, and the reveals that wait
//! for a box.

use inca_node::{AttributeValue, NodeId, VirtualNode};
use inca_style::MatchFocus;

use crate::document::focus_fallback;
use crate::geometry::Align;
use crate::semantics::not_laid_out;
use crate::{Close, DocumentState, FocusModel, FocusPlan, Reveal, RevealOrigin, Reveals};

impl DocumentState {
    /// Moves where Tab starts off `node_id`'s subtree to `before`, the node right before its
    /// place.
    pub(crate) fn move_tab_start(&mut self, node_id: NodeId, before: Option<NodeId>) {
        self.focus.start_leaves(&self.tree, node_id, before);
    }

    /// The focus model, for reads.
    #[must_use]
    pub fn focus(&self) -> &FocusModel {
        &self.focus
    }

    /// Whether a frame has focus work: a queued request or check, or a change that makes the
    /// focus check due.
    #[must_use]
    pub fn has_queued_focus_work(&self) -> bool {
        self.focus.has_queued_work() || self.focus.check_is_stale(&self.tree, &self.style)
    }

    /// The getter steps of `activeElement` for `document`, any document node of the tree: the
    /// focused node of the live document, else the body element, else the document element. A
    /// copy has no focused node. `None` for an id that names no document node.
    #[must_use]
    pub fn active_element(&self, document: NodeId) -> Option<NodeId> {
        if !self
            .tree
            .get(document)
            .is_some_and(VirtualNode::is_document)
        {
            return None;
        }
        (document == self.document())
            .then(|| self.focus.active_node(&self.tree, &self.style))
            .flatten()
            .or_else(|| focus_fallback(&self.tree, document))
    }

    /// Queues that `node_id` should be focused next frame, scrolled into view with `scroll`. See
    /// [`FocusModel::request_focus`].
    pub fn request_focus(&mut self, node_id: NodeId, scroll: bool) {
        self.forget_checked_groups();
        self.focus.request_focus(node_id, scroll);
        self.focus.note_queued_owners(&self.tree);
        self.changes += 1;
    }

    /// Like [`Self::request_focus`], with the `focusVisible` option: `visible` true indicates the
    /// focus and false does not, except that a node that is already indicated stays indicated.
    pub fn request_focus_visible(&mut self, node_id: NodeId, scroll: bool, visible: bool) {
        self.forget_checked_groups();
        self.focus.request_focus_visible(node_id, scroll, visible);
        self.focus.note_queued_owners(&self.tree);
        self.changes += 1;
    }

    /// Queues the focus a `label` asks for its `control`, `trusted` as the click on the label.
    /// See [`FocusModel::request_label_focus`].
    pub fn request_label_focus(&mut self, control: NodeId, trusted: bool) {
        self.forget_checked_groups();
        self.focus.request_label_focus(control, trusted);
        self.focus.note_queued_owners(&self.tree);
        self.changes += 1;
    }

    /// Queues a focus of the first of `nodes` that takes focus. See
    /// [`FocusModel::request_focus_first`].
    pub fn request_focus_first(&mut self, nodes: Vec<NodeId>, scroll: bool, visible: bool) {
        self.forget_checked_groups();
        self.focus.request_focus_first(nodes, scroll, visible);
        self.focus.note_queued_owners(&self.tree);
        self.changes += 1;
    }

    /// Queues that `node_id` should be blurred next frame. See [`FocusModel::request_blur`].
    pub fn request_blur(&mut self, node_id: NodeId) {
        self.focus.request_blur(node_id);
        self.changes += 1;
    }

    /// Queues a focus re-check of the node and its subtree.
    pub(crate) fn mark_focus_dirty(&mut self, node_id: NodeId) {
        self.focus.mark_subtree_dirty(&self.tree, node_id);
    }

    /// Queues the focus re-check of the subtree of each of `parents`, whose children changed. A
    /// selector of a sibling reads them, and so does the first `summary` or `legend`.
    pub(crate) fn mark_children_dirty(&mut self, parents: &[NodeId]) {
        self.focus.subtree_roots.extend(parents);
    }

    /// Queues the focus re-check the change of the attribute `key` of `node_id` needs.
    pub(crate) fn mark_attribute_dirty(&mut self, node_id: NodeId, key: &str) {
        self.focus.mark_attribute_dirty(&self.tree, node_id, key);
    }

    /// Takes the nodes that wait for a re-check of their tab index.
    #[cfg(any(test, feature = "test-support"))]
    pub fn take_tab_dirty(&mut self) -> std::collections::HashSet<NodeId> {
        self.focus.expand_roots(&self.tree);
        self.focus.take_tab_dirty()
    }

    /// Records a mouse press on `node_id` as where Tab starts. A `prevented` press records only
    /// that, and leaves the last input and the indication alone. See [`FocusModel::press_start`].
    pub fn press_start(
        &mut self,
        node_id: NodeId,
        top: NodeId,
        focusing: Option<NodeId>,
        prevented: bool,
    ) {
        self.focus.press_start(node_id, top, focusing);
        if !prevented {
            self.focus.press_input(&self.tree, node_id, focusing);
        }
    }

    /// Records the node the window focuses now, and the radio member that a press focused. See
    /// [`FocusModel::observe_node`].
    pub fn observe_focus(&mut self, platform: Option<NodeId>) {
        self.focus.observe_node(&self.tree, platform);
    }

    /// Records that the window lost (`blurred`) or regained focus, and publishes the drawn focus.
    /// Returns whether the drawn focus changed. See [`FocusModel::set_window_blurred`].
    pub fn set_window_blurred(&mut self, blurred: bool) -> bool {
        self.focus.set_window_blurred(blurred);
        self.publish_focus()
    }

    /// The focus a script query matches `:focus`, `:focus-visible` and `:focus-within` against: the
    /// node that holds focus once the queued requests apply, or none while the window is inactive,
    /// with whether its focus is indicated.
    #[must_use]
    pub fn query_focus(&self) -> MatchFocus {
        let (node, indicated) = self.focus.visual_indication(&self.tree, &self.style);
        MatchFocus::Given(node, indicated)
    }

    /// Runs the key step of the focus for a key press that `counts`, and publishes the drawn
    /// focus. Returns whether the drawn focus changed.
    pub fn key_pressed(&mut self, counts: bool) -> bool {
        self.focus.key_pressed(counts);
        self.publish_focus()
    }

    /// Writes the drawn focus and whether it is indicated, the state that style rules read, into
    /// the tree. Returns whether either changed.
    fn publish_focus(&mut self) -> bool {
        let (node, indicated) = self.focus.visual_indication(&self.tree, &self.style);
        let moved = self.tree.set_focus(node);
        self.tree.set_focus_indicated(indicated) || moved
    }

    /// Plans the focus of this frame from the queued requests, queues the reveal it asks for and
    /// publishes the drawn focus. Each invalid form control that the frame skips, since it cannot
    /// take focus, sends one warning line. See [`FocusModel::plan_frame`].
    pub fn plan_focus_frame(&mut self) -> FocusPlan {
        self.forget_checked_groups();
        self.focus.follow_sheets(&self.tree, &self.style);
        let plan = self.focus.plan_frame(&self.tree, &self.style);
        let skipped = self.focus.take_skipped();
        for (node, control) in skipped
            .into_iter()
            .filter_map(|node| Some((node, self.tree.get(node)?)))
        {
            self.report_skipped_control(node, control);
        }
        self.reveals.follow_plan(&plan);
        // A `select` that stopped being laid out closes before the window fires its `blur`. One
        // that only lost its tab index keeps its popup, which the `blur` closes with a choice.
        // Not limited to `plan.lost`, which lacks a `select` hidden before it was tracked.
        if self
            .tree
            .popup()
            .is_some_and(|popup| not_laid_out(&self.tree, &self.style, popup.select))
        {
            self.close_popup(Close::Nothing);
        }
        self.publish_focus();
        plan
    }

    /// Sends the line of an invalid form control that interactive validation skips. Every
    /// submission sends it again.
    fn report_skipped_control(&self, node: NodeId, control: &VirtualNode) {
        let name = control
            .attributes()
            .get("name")
            .map_or_else(String::new, AttributeValue::text);
        self.warnings.report_line(&format!(
            concat!(
                "ignoring the invalid form control `name='{}'` on node {} ({}): ",
                "it cannot take focus"
            ),
            name,
            node,
            control.local_name()
        ));
    }

    /// Plans a Tab move from the document, `backward` or forward, and drops the reveals of earlier
    /// focus calls. Returns the node that takes focus. See [`FocusModel::plan_tab`].
    pub fn plan_tab(&mut self, backward: bool) -> (Option<NodeId>, FocusPlan) {
        self.forget_checked_groups();
        self.focus.follow_sheets(&self.tree, &self.style);
        let root = self.document();
        let (target, plan) = self.focus.plan_tab(&self.tree, &self.style, root, backward);
        self.reveals.follow_plan(&plan);
        (target, plan)
    }

    /// Plans a move of focus from the radio button `node` to the next member of its group,
    /// `forward` in tree order. Returns the node that takes focus. See
    /// [`FocusModel::plan_radio_step`].
    pub fn plan_radio_step(&mut self, node: NodeId, forward: bool) -> (Option<NodeId>, FocusPlan) {
        self.forget_checked_groups();
        self.focus.follow_sheets(&self.tree, &self.style);
        let (target, plan) = self
            .focus
            .plan_radio_step(&self.tree, &self.style, node, forward);
        self.reveals.follow_plan(&plan);
        (target, plan)
    }

    /// Drops the member focused last of each radio button group that a checkedness change since
    /// the last call dropped it for. Call it before the focus model reads or records one.
    pub(crate) fn forget_checked_groups(&mut self) {
        let changes = self.tree.take_checked_changes();
        for key in &changes.checked {
            self.focus.forget_radio_group(&self.tree, key);
        }
        for (key, node) in &changes.unchecked {
            self.focus
                .forget_if_remembered(&self.tree, &self.style, key, *node);
        }
    }

    /// Takes focus from `node_id` and every node below it, with the reveals a focus asked for.
    /// See [`FocusModel::drop_focus_in`].
    pub fn drop_focus_in(&mut self, node_id: NodeId) {
        self.focus.drop_focus_in(&self.tree, node_id);
        self.reveals.drop_focus_in(&self.tree, node_id);
    }

    /// Queues a `scrollIntoView` of `node`, whose box the last frame lacks, for the next frame.
    pub fn queue_reveal(&mut self, node: NodeId, block: Align, inline: Align) {
        self.changes += 1;
        self.reveals.queue(Reveal {
            node,
            block,
            inline,
            origin: RevealOrigin::Script,
        });
    }

    /// Hands over the reveals of this frame.
    pub fn take_reveals(&mut self) -> Reveals {
        self.reveals.take()
    }

    /// Keeps `reveal`, whose node had no box, for one more frame.
    pub fn retry_reveal(&mut self, reveal: Reveal) {
        self.reveals.retry(reveal);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::{RecordingView, html_document, page};
    use inca_style::MatchFocus;
    use rstest::rstest;

    #[test]
    fn active_element_of_the_live_document_is_the_focused_node() {
        let view = RecordingView::default();
        let (mut state, nodes) = html_document();
        let button = state.create_node("button").unwrap();
        state.append_child(&view, nodes.body, button).unwrap();
        state.request_focus(button, false);

        assert_eq!(state.active_element(nodes.document), Some(button));
    }

    #[test]
    fn active_element_with_nothing_focused_is_the_body() {
        let (state, nodes) = html_document();

        assert_eq!(state.active_element(nodes.document), Some(nodes.body));
    }

    #[test]
    fn active_element_of_a_copy_is_its_body_while_the_live_document_has_focus() {
        let view = RecordingView::default();
        let (mut state, nodes) = html_document();
        let button = state.create_node("button").unwrap();
        state.append_child(&view, nodes.body, button).unwrap();
        state.request_focus(button, false);
        let copy = state.clone_node(nodes.document, true).unwrap();
        let copied_html = state.tree().html_element(copy).unwrap();
        let copied_body = state.tree().body_element(copy).unwrap();

        assert_ne!(copied_html, nodes.html);
        assert_eq!(state.active_element(copy), Some(copied_body));
    }

    #[test]
    fn active_element_of_an_element_id_is_none() {
        let (state, nodes) = html_document();

        assert_eq!(state.active_element(nodes.body), None);
    }

    fn state_with_button() -> (crate::DocumentState, inca_node::NodeId) {
        let view = RecordingView::default();
        let (mut state, nodes) = html_document();
        let button = state.create_node("button").unwrap();
        state.set_attribute(button, "tabindex", "0").unwrap();
        state.append_child(&view, nodes.body, button).unwrap();
        (state, button)
    }

    #[rstest]
    #[case::visible(true)]
    #[case::not_visible(false)]
    fn a_query_sees_the_indication_of_a_queued_focus_before_the_frame(#[case] visible: bool) {
        let (mut state, button) = state_with_button();
        state.request_focus_visible(button, false, visible);

        assert!(matches!(
            state.query_focus(),
            MatchFocus::Given(Some(node), indicated) if node == button && indicated == visible
        ));
    }

    #[test]
    fn a_query_after_a_queued_blur_has_no_focus() {
        let (mut state, button) = state_with_button();
        state.request_focus_visible(button, false, true);
        state.request_blur(button);

        assert!(matches!(
            state.query_focus(),
            MatchFocus::Given(None, false)
        ));
    }

    #[test]
    fn the_frame_publishes_the_indication_into_the_tree() {
        let (mut state, button) = state_with_button();
        state.request_focus_visible(button, false, true);

        let _ = state.plan_focus_frame();

        assert!(state.tree().is_focus_indicated(button));
    }

    #[test]
    fn a_counting_key_publishes_the_indication_and_reports_the_change() {
        let (mut state, button) = state_with_button();
        state.request_focus_visible(button, false, false);
        let _ = state.plan_focus_frame();

        assert!(!state.tree().is_focus_indicated(button));
        assert!(state.key_pressed(true));
        assert!(state.tree().is_focus_indicated(button));
        assert!(!state.key_pressed(true));
    }

    #[test]
    fn window_deactivation_hides_the_indication_and_activation_brings_it_back() {
        let (mut state, button) = state_with_button();
        state.request_focus_visible(button, false, true);
        let _ = state.plan_focus_frame();

        assert!(state.set_window_blurred(true));
        assert!(!state.tree().is_focus_indicated(button));
        assert!(state.set_window_blurred(false));
        assert!(state.tree().is_focus_indicated(button));
    }

    fn state_with_buttons<const N: usize>() -> (crate::DocumentState, [inca_node::NodeId; N]) {
        let view = RecordingView::default();
        let (mut state, nodes) = html_document();
        let buttons = std::array::from_fn(|_| {
            let button = state.create_node("button").unwrap();
            state.set_attribute(button, "tabindex", "0").unwrap();
            state.append_child(&view, nodes.body, button).unwrap();
            button
        });
        (state, buttons)
    }

    #[test]
    fn a_prevented_press_leaves_the_keyboard_as_the_last_input() {
        let (mut state, [first, second, third]) = state_with_buttons();
        let _ = state.plan_focus_frame();
        state.key_pressed(true);
        state.request_focus_visible(first, false, false);
        let _ = state.plan_focus_frame();

        state.press_start(second, state.top(), None, true);
        state.request_focus(third, false);

        assert!(matches!(
            state.query_focus(),
            MatchFocus::Given(Some(node), true) if node == third
        ));
    }

    type Ids = std::collections::HashMap<String, inca_node::NodeId>;

    /// Takes `x` out of `p`.
    fn remove_x(state: &mut crate::DocumentState, ids: &Ids) {
        let view = RecordingView::default();
        state.remove_child(&view, ids["p"], ids["x"]).unwrap();
    }

    /// Puts a new `tag` element first in `p`.
    fn insert_first(state: &mut crate::DocumentState, ids: &Ids, tag: &str) {
        let view = RecordingView::default();
        let node = state.create_node(tag).unwrap();
        let first = state.tree().get(ids["p"]).unwrap().children()[0];
        state
            .insert_before(&view, ids["p"], node, Some(first))
            .unwrap();
    }

    #[rstest]
    #[case::the_next_summary_when_the_first_goes(
        r#"<details id="p"><summary id="x"></summary><summary id="t"></summary></details>"#,
        remove_x,
        true
    )]
    #[case::a_summary_that_another_one_precedes(
        r#"<details id="p"><summary id="t"></summary></details>"#,
        |s: &mut crate::DocumentState, ids: &Ids| insert_first(s, ids, "summary"),
        false
    )]
    #[case::a_control_in_the_next_legend_when_the_first_goes(
        r#"<fieldset id="p" disabled><legend id="x"></legend><legend><input id="t"></legend></fieldset>"#,
        remove_x,
        true
    )]
    #[case::a_control_in_a_legend_that_another_one_precedes(
        r#"<fieldset id="p" disabled><legend><input id="t"></legend></fieldset>"#,
        |s: &mut crate::DocumentState, ids: &Ids| insert_first(s, ids, "legend"),
        false
    )]
    fn focusability_follows_a_change_of_the_siblings_it_depends_on(
        #[case] markup: &str,
        #[case] change: fn(&mut crate::DocumentState, &Ids),
        #[case] focusable: bool,
    ) {
        let (mut state, ids) = page(markup);
        let _ = state.plan_focus_frame();
        change(&mut state, &ids);
        let _ = state.plan_focus_frame();

        state.request_focus(ids["t"], false);

        let document = state.document();
        assert_eq!(state.active_element(document) == Some(ids["t"]), focusable);
    }

    fn nodes_of(reveals: Vec<crate::Reveal>) -> Vec<inca_node::NodeId> {
        reveals.into_iter().map(|reveal| reveal.node).collect()
    }

    #[rstest]
    #[case::asking_for_a_scroll(true, 1)]
    #[case::asking_for_none(false, 0)]
    fn the_frame_queues_the_reveal_of_a_focus_that_asks_for_a_scroll(
        #[case] scroll: bool,
        #[case] queued: usize,
    ) {
        let (mut state, [button]) = state_with_buttons();
        let _ = state.plan_focus_frame();
        state.request_focus(button, scroll);

        let _ = state.plan_focus_frame();

        assert_eq!(state.take_reveals().fresh.len(), queued);
    }

    #[test]
    fn a_tab_move_drops_the_pending_reveals_and_a_retry() {
        let (mut state, [button, _]) = state_with_buttons();
        let _ = state.plan_focus_frame();
        state.request_focus(button, true);
        let _ = state.plan_focus_frame();
        state.retry_reveal(crate::Reveal::focus(button));

        let _ = state.plan_tab(false);

        let reveals = state.take_reveals();
        assert_eq!(
            (nodes_of(reveals.retries), nodes_of(reveals.fresh)),
            (vec![], vec![])
        );
    }

    #[test]
    fn dropping_focus_in_a_node_drops_the_reveals_of_it_and_below() {
        let (mut state, ids) = page(concat!(
            r#"<div id="p" tabindex="0"><button id="c" tabindex="0"></button></div>"#,
            r#"<button id="k" tabindex="0"></button>"#,
        ));
        for id in ["p", "c", "k"] {
            state.retry_reveal(crate::Reveal::focus(ids[id]));
        }

        state.drop_focus_in(ids["p"]);

        assert_eq!(nodes_of(state.take_reveals().retries), vec![ids["k"]]);
    }

    #[test]
    fn a_skipped_control_with_no_name_is_reported_with_an_empty_name() {
        let (mut state, ids) = page(r#"<input id=a style="display: none">"#);
        let _ = state.plan_focus_frame();
        let lines = state.record_warnings();

        state.request_focus_first(vec![ids["a"]], true, true);
        let _ = state.plan_focus_frame();

        assert_eq!(
            *lines.borrow(),
            [format!(
                concat!(
                    "ignoring the invalid form control `name=''` on node {} (input): ",
                    "it cannot take focus"
                ),
                ids["a"]
            )]
        );
    }

    #[test]
    fn a_skipped_control_whose_name_has_a_line_break_is_reported_on_one_line() {
        let (mut state, ids) = page(r#"<input id=a name="x&#10;y" style="display: none">"#);
        let _ = state.plan_focus_frame();
        let lines = state.record_warnings();

        state.request_focus_first(vec![ids["a"]], true, true);
        let _ = state.plan_focus_frame();

        assert_eq!(lines.borrow().len(), 1);
        assert!(lines.borrow()[0].contains(r"`name='x\ny'`"));
    }

    #[rstest]
    #[case::the_first_is_hidden(&["display: none", "", ""], &["a"], "b")]
    #[case::a_hidden_one_after_the_focused(&["", "display: none", ""], &[], "a")]
    #[case::none_takes_focus(
        &["display: none", "display: none", "display: none"],
        &["a", "b", "c"],
        ""
    )]
    #[case::all_take_focus(&["", "", ""], &[], "a")]
    fn each_skipped_invalid_control_sends_one_line_on_every_request(
        #[case] styles: &[&str; 3],
        #[case] skipped: &[&str],
        #[case] focused: &str,
    ) {
        let [a, b, c] = styles;
        let (mut state, ids) = page(&format!(
            r#"<input id=a name=a style="{a}"><input id=b name=b style="{b}">
               <input id=c name=c style="{c}">"#
        ));
        let _ = state.plan_focus_frame();
        let lines = state.record_warnings();
        let nodes = ["a", "b", "c"].map(|id| ids[id]).to_vec();
        let want: Vec<String> = skipped
            .iter()
            .map(|name| {
                format!(
                    concat!(
                        "ignoring the invalid form control `name='{}'` on node {} (input): ",
                        "it cannot take focus"
                    ),
                    name, ids[*name]
                )
            })
            .collect();

        for _ in 0..2 {
            lines.borrow_mut().clear();
            state.request_focus_first(nodes.clone(), true, true);
            let _ = state.plan_focus_frame();
            assert_eq!(*lines.borrow(), want);
        }

        assert_eq!(
            state.focus().active_node(state.tree(), state.style()),
            ids.get(focused).copied()
        );
    }
}
