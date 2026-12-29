// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The focus re-check that follows a rule: the queued subtree roots, the style sheets and the
//! states that selectors read.

use std::iter;

use inca_node::{NodeId, VirtualNode, VirtualTree};
use inca_style::{MatchFocus, StyleCache};

use super::FocusModel;
use super::model::Replay;

/// What the last re-check saw.
#[derive(Debug, Default)]
pub(super) struct Checked {
    sheet_revision: u64,
    /// The change counters of the tree and of its interaction state.
    generations: (u64, u64),
}

fn generations(tree: &VirtualTree) -> (u64, u64) {
    (tree.generation(), tree.interaction_generation())
}

impl FocusModel {
    /// Whether the sheets changed since the last re-check, or a state did while a rule can show
    /// or hide a node by it.
    pub(crate) fn check_is_stale(&self, tree: &VirtualTree, cache: &StyleCache) -> bool {
        self.checked.sheet_revision != cache.sheet_revision(tree)
            || (cache.hides_by_state(tree) && self.checked.generations != generations(tree))
    }

    /// Marks the subtrees of the queued roots, then every node of the document when the check is
    /// stale. Call it before `tab_dirty` is drained for a plan.
    pub(crate) fn follow_sheets(&mut self, tree: &VirtualTree, cache: &StyleCache) {
        self.expand_roots(tree);
        if self.check_is_stale(tree, cache)
            && let Some(document) = tree.document()
        {
            self.mark_subtree_dirty(tree, document);
        }
        self.checked = Checked {
            sheet_revision: cache.sheet_revision(tree),
            generations: generations(tree),
        };
    }

    /// The focus that selectors match with while `node` holds it. None while the window is
    /// inactive.
    pub(super) fn match_focus(&self, node: Option<NodeId>, indicated: bool) -> MatchFocus {
        let node = node.filter(|_| !self.window_blurred);
        MatchFocus::Given(node, node.is_some() && indicated)
    }

    /// The replay as the frame starts it: from the held node, which is blurred when a queued
    /// change takes its focusability, so its indication is still the last one.
    pub(super) fn replay_start(&self, tree: &VirtualTree, cache: &StyleCache) -> Replay {
        let held = self.held();
        let mut replay = self.replay_from(tree, held);
        let focus = self.held_match_focus(tree);
        if let Some(id) = held.filter(|&id| !self.focusable_after_frame(tree, cache, id, focus)) {
            replay.blur(id);
        }
        replay
    }

    /// [`Self::match_focus`] of the held node.
    pub(super) fn held_match_focus(&self, tree: &VirtualTree) -> MatchFocus {
        let held = self.held();
        let indicated = held.is_some_and(|node| self.indication_of(tree, node));
        self.match_focus(held, indicated)
    }

    /// Takes the queued roots and marks the subtree of each that no other root covers.
    pub(crate) fn expand_roots(&mut self, tree: &VirtualTree) {
        let roots = std::mem::take(&mut self.subtree_roots);
        for &root in &roots {
            if !ancestors(tree, root).skip(1).any(|id| roots.contains(&id)) {
                self.mark_subtree_dirty(tree, root);
            }
        }
    }

    /// Whether `node_id` or one of its ancestors is a queued root.
    pub(super) fn under_root(&self, tree: &VirtualTree, node_id: NodeId) -> bool {
        !self.subtree_roots.is_empty()
            && ancestors(tree, node_id).any(|id| self.subtree_roots.contains(&id))
    }
}

/// `node_id`, then its ancestors.
fn ancestors(tree: &VirtualTree, node_id: NodeId) -> impl Iterator<Item = NodeId> {
    iter::successors(Some(node_id), |&id| {
        tree.get(id).and_then(VirtualNode::parent)
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::collections::HashSet;

    use inca_node::VirtualTree;
    use inca_style::{MatchFocus, StyleCache, set_style};
    use rstest::rstest;

    use super::*;
    use crate::tests::{BODY, RecordingView, Shown, radios, rooted_tree};

    const SHEET: &str = "<style id=s>.h { display: none }</style>";

    /// A shown page of [`SHEET`] with the button `a` and the button `b`, which the rule hides.
    fn hidden_b() -> Shown {
        Shown::new(&format!(
            "{SHEET}<button id=a></button><button id=b class=h></button>"
        ))
    }

    /// The node Tab reaches from `a` after `change` and a frame.
    fn tab_after(mut shown: Shown, change: impl FnOnce(&mut Shown)) -> String {
        shown.focus("a");
        change(&mut shown);
        shown.frame();
        shown.tab(false).to_owned()
    }

    fn sheet_text(shown: &Shown) -> NodeId {
        shown.document.tree().get(shown.id("s")).unwrap().children()[0]
    }

    /// A `<style>` element holding `css`, detached.
    fn style_node(shown: &mut Shown, css: &str) -> NodeId {
        let style = shown.document.create_node("style").unwrap();
        let text = shown.document.create_node("#text").unwrap();
        shown.document.set_data(text, css).unwrap();
        append(shown, style, text);
        style
    }

    fn append(shown: &mut Shown, parent: NodeId, child: NodeId) {
        shown
            .document
            .append_child(&RecordingView::default(), parent, child)
            .unwrap();
    }

    fn remove(shown: &mut Shown, parent: NodeId, child: NodeId) {
        shown
            .document
            .remove_child(&RecordingView::default(), parent, child)
            .unwrap();
    }

    #[test]
    fn an_edited_sheet_that_stops_hiding_a_control_gives_it_a_tab_stop() {
        let reached = tab_after(hidden_b(), |shown| {
            let text = sheet_text(shown);
            shown.document.set_data(text, "").unwrap();
        });

        assert_eq!(reached, "b");
    }

    /// The focus left after `change` and a frame, from the button `b` of the class `h`.
    fn focus_of_b_after(change: impl FnOnce(&mut Shown)) -> Option<NodeId> {
        let mut shown = Shown::new("<button id=b class=h></button>");
        shown.focus("b");
        change(&mut shown);
        shown.frame();
        shown.window.focus
    }

    #[test]
    fn an_inserted_sheet_that_hides_a_control_blurs_it() {
        let focus = focus_of_b_after(|shown| {
            let style = style_node(shown, ".h { display: none }");
            append(shown, BODY, style);
        });

        assert_eq!(focus, None);
    }

    #[test]
    fn a_removed_sheet_gives_the_control_it_hid_a_tab_stop() {
        let reached = tab_after(hidden_b(), |shown| {
            let style = shown.id("s");
            remove(shown, BODY, style);
        });

        assert_eq!(reached, "b");
    }

    #[test]
    fn a_sheet_inside_an_inserted_subtree_rechecks_a_control_outside_it() {
        let focus = focus_of_b_after(|shown| {
            let wrapper = shown.document.create_node("div").unwrap();
            let style = style_node(shown, ".h { display: none }");
            append(shown, wrapper, style);
            append(shown, BODY, wrapper);
        });

        assert_eq!(focus, None);
    }

    #[test]
    fn a_queued_root_counts_as_queued_work_until_the_frame() {
        let mut shown = hidden_b();
        let a = shown.id("a");
        shown.document.set_attribute(a, "class", "x").unwrap();
        let queued = shown.document.focus().has_queued_work();

        shown.frame();

        assert!(queued);
        assert!(!shown.document.focus().has_queued_work());
    }

    /// A `div` with a child `button`, a child `div` and, under the latter, a `button` with
    /// `display: none`.
    fn nested() -> (VirtualTree, [NodeId; 4]) {
        let (mut tree, _) = rooted_tree(0);
        let ids = ["div", "button", "div", "button"].map(|tag| tree.create_node(tag).unwrap());
        let [outer, button, inner, hidden] = ids;
        tree.append_child(BODY, outer).unwrap();
        tree.append_child(outer, button).unwrap();
        tree.append_child(outer, inner).unwrap();
        tree.append_child(inner, hidden).unwrap();
        set_style(&mut tree, hidden, "display", "none").unwrap();
        (tree, ids)
    }

    #[rstest]
    #[case::takes_focus(1, true)]
    #[case::has_no_tab_index(3, false)]
    #[case::fails_the_filter(2, false)]
    fn a_node_under_a_queued_root_is_focusable_as_after_the_expansion(
        #[case] at: usize,
        #[case] want: bool,
    ) {
        let (tree, ids) = nested();
        let mut model = FocusModel::default();
        model.subtree_roots.insert(ids[0]);
        let cache = StyleCache::new();

        let before = model.focusable_after_frame(&tree, &cache, ids[at], MatchFocus::Drawn);
        model.expand_roots(&tree);

        assert_eq!(before, want);
        assert_eq!(
            model.focusable_after_frame(&tree, &cache, ids[at], MatchFocus::Drawn),
            before
        );
    }

    #[test]
    fn roots_under_a_queued_ancestor_mark_what_the_ancestor_marks() {
        let (tree, [outer, button, inner, hidden]) = nested();
        let mut model = FocusModel::default();
        model.subtree_roots.extend([inner, outer]);

        model.expand_roots(&tree);

        assert_eq!(model.tab_dirty, HashSet::from([button, hidden]));
        assert!(model.subtree_roots.is_empty());
    }

    #[test]
    fn a_tree_without_a_document_marks_nothing() {
        let mut tree = VirtualTree::new();
        let button = tree.create_node("button").unwrap();
        tree.set_attribute(button, "tabindex", "0").unwrap();
        let mut model = FocusModel::default();
        model.checked.sheet_revision = u64::MAX;

        model.follow_sheets(&tree, &StyleCache::new());

        assert!(model.tab_dirty.is_empty());
    }

    #[test]
    fn writes_on_many_siblings_mark_what_one_write_marks() {
        let (tree, [_, button, inner, _]) = nested();
        let cache = StyleCache::new();
        let marked = |written: &[NodeId]| {
            let mut model = FocusModel::default();
            for &node in written {
                model.mark_attribute_dirty(&tree, node, "class");
            }
            model.follow_sheets(&tree, &cache);
            model.tab_dirty
        };

        assert_eq!(marked(&[button, inner]), marked(&[button]));
    }

    #[test]
    fn a_focus_after_a_class_write_that_shows_the_control_is_active_before_the_frame() {
        let mut shown = hidden_b();
        let b = shown.id("b");

        shown.document.set_attribute(b, "class", "").unwrap();
        shown.document.request_focus(b, false);

        let (tree, style) = (shown.document.tree(), &shown.document.style);
        assert_eq!(shown.document.focus().active_node(tree, style), Some(b));
        assert_eq!(shown.document.focus().visual_focus(tree, style), Some(b));
    }

    #[test]
    fn a_class_that_hides_the_focused_control_leaves_no_active_node_before_a_frame() {
        let mut shown = hidden_b();
        shown.focus("a");
        let a = shown.id("a");
        shown.document.observe_focus(shown.window.focus);

        shown.document.set_attribute(a, "class", "h").unwrap();

        let (tree, style) = (shown.document.tree(), &shown.document.style);
        assert_eq!(shown.document.focus().active_node(tree, style), None);
        assert_eq!(shown.document.focus().visual_focus(tree, style), None);
    }

    #[test]
    fn a_control_hidden_before_the_frame_passes_its_indication_on_as_the_frame_does() {
        let mut shown = Shown::new(&format!("{SHEET}<button id=a></button><input id=t>"));
        let (a, t) = (shown.id("a"), shown.id("t"));
        shown.document.press_start(a, a, Some(a), false);
        shown.window.focus = Some(a);
        shown.frame();
        shown.document.press_start(t, t, Some(t), false);
        shown.window.focus = Some(t);
        shown.document.observe_focus(shown.window.focus);

        shown.document.set_attribute(t, "class", "h").unwrap();
        shown.document.request_focus(a, false);
        let before = {
            let (tree, style) = (shown.document.tree(), &shown.document.style);
            shown.document.focus().visual_indication(tree, style)
        };
        shown.frame();
        let (tree, style) = (shown.document.tree(), &shown.document.style);

        assert_eq!(
            before,
            shown.document.focus().visual_indication(tree, style)
        );
    }

    #[test]
    fn an_uncheck_before_the_frame_forgets_a_radio_that_only_a_hidden_focus_held_back() {
        let mut shown = Shown::new(&format!(
            "{SHEET}<style>#a:focus ~ #r1 {{ display: none }}</style>{}",
            radios(["checked", "", ""]).replace("<input id=a>", "<button id=a></button>")
        ));
        shown.focus("a");
        let a = shown.id("a");

        shown.document.set_attribute(a, "class", "h").unwrap();
        request(&mut shown, &["r1"]);
        check(&mut shown, "r1", false);
        shown.frame();
        shown.focus("z");

        assert_eq!(shown.tab(true), "r3");
    }

    /// `b` is hidden until the `input` before it is checked.
    const BY_CHECKED: &str = concat!(
        "<style>#b { display: none } input:checked ~ #b { display: block }</style>",
        "<input type=checkbox id=c><button id=b></button>"
    );

    /// `b` is hidden until the focus is within `w`, between `a` and `y`.
    const BY_FOCUS_WITHIN: &str = concat!(
        "<style>#b { display: none } #w:focus-within #b { display: block }</style>",
        "<div id=w><button id=a></button><button id=b></button></div><button id=y></button>"
    );

    fn request(shown: &mut Shown, names: &[&str]) {
        for name in names {
            shown.document.request_focus(shown.id(name), false);
        }
    }

    fn check(shown: &mut Shown, name: &str, checked: bool) {
        let id = shown.id(name);
        shown.document.set_checkedness(id, checked);
    }

    #[test]
    fn a_check_lets_focus_reach_the_control_it_shows_before_a_frame() {
        let mut shown = Shown::new(BY_CHECKED);
        check(&mut shown, "c", true);
        request(&mut shown, &["b"]);
        let b = shown.id("b");

        assert_eq!(
            shown.document.query_focus(),
            MatchFocus::Given(Some(b), true)
        );
        shown.frame();
        assert_eq!(shown.window.focus, Some(b));
    }

    #[test]
    fn a_tab_right_after_a_check_reaches_the_control_it_shows() {
        let mut shown = Shown::new(BY_CHECKED);
        shown.focus("c");
        check(&mut shown, "c", true);

        assert_eq!(shown.tab(false), "b");
    }

    #[test]
    fn an_inactive_window_drops_a_control_that_only_focus_within_shows_without_a_blur() {
        let mut shown = Shown::new(BY_FOCUS_WITHIN);
        shown.focus("a");
        shown.focus("b");

        shown.document.set_window_blurred(true);
        shown.document.observe_focus(shown.window.focus);
        let plan = shown.document.plan_focus_frame();
        shown.window.apply(&plan);

        assert!(plan.transitions.is_empty());
        assert_eq!(shown.window.focus, None);
    }

    #[test]
    fn a_radio_that_its_group_unchecks_hides_the_control_it_showed() {
        let mut shown = Shown::new(concat!(
            "<style>#b { display: none } #r1:checked ~ #b { display: block }</style>",
            "<input type=radio name=g id=r1 checked><button id=b></button>",
            "<input type=radio name=g id=r2>"
        ));
        shown.focus("b");

        check(&mut shown, "r2", true);
        shown.frame();

        assert_eq!(shown.window.focus, None);
    }

    #[rstest]
    #[case::indeterminate("<input type=checkbox id=i>", "indeterminate", |s: &mut Shown| {
        let id = s.id("i");
        s.document.set_indeterminate(id, true);
    })]
    #[case::valid("<input id=i required>", "valid", |s: &mut Shown| {
        let id = s.id("i");
        s.document.set_text_control_value(id, "y");
    })]
    #[case::placeholder_shown("<input id=i placeholder=p value=v>", "placeholder-shown", |s: &mut Shown| {
        let id = s.id("i");
        s.document.set_text_control_value(id, "");
    })]
    #[case::hover("<div id=i></div>", "hover", |s: &mut Shown| {
        let id = s.id("i");
        s.document.set_hover_path(&[id]);
    })]
    fn a_state_change_lets_focus_reach_the_control_it_shows(
        #[case] markup: &str,
        #[case] state: &str,
        #[case] change: fn(&mut Shown),
    ) {
        let mut shown = Shown::new(&format!(
            "<style>#b {{ display: none }} #i:{state} + #b {{ display: block }}</style>\
             {markup}<button id=b></button>"
        ));
        change(&mut shown);
        request(&mut shown, &["b"]);
        shown.frame();

        assert_eq!(shown.window.focus, Some(shown.id("b")));
    }

    #[test]
    fn a_focus_reaches_a_control_that_the_focus_before_it_shows() {
        let mut shown = Shown::new(BY_FOCUS_WITHIN);
        request(&mut shown, &["a", "b"]);
        let b = shown.id("b");

        assert_eq!(
            shown.document.query_focus(),
            MatchFocus::Given(Some(b), true)
        );
        for _ in 0..3 {
            shown.frame();
        }
        assert_eq!(shown.window.focus, Some(b));
    }

    #[test]
    fn a_control_the_check_drops_and_a_request_focuses_keeps_its_handle() {
        let mut shown = Shown::new(concat!(
            "<div id=w><button id=a></button><button id=b></button></div>",
            "<button id=y></button>"
        ));
        shown.focus("y");
        let style = style_node(
            &mut shown,
            "#b { display: none } #w:focus-within #b { display: block }",
        );
        append(&mut shown, BODY, style);
        request(&mut shown, &["a", "b"]);
        shown.frame();

        assert!(shown.window.handles.contains(&shown.id("b")));
    }

    #[rstest]
    #[case::from_outside(&["y"], &["b"], "y")]
    #[case::after_its_blur(&["a", "b"], &["-b", "b"], "none")]
    fn a_focus_is_judged_with_the_focus_before_it(
        #[case] first: &[&str],
        #[case] then: &[&str],
        #[case] want: &str,
    ) {
        let mut shown = Shown::new(BY_FOCUS_WITHIN);
        request(&mut shown, first);
        shown.frame();

        for name in then {
            match name.strip_prefix('-') {
                Some(name) => shown.document.request_blur(shown.id(name)),
                None => request(&mut shown, &[name]),
            }
        }
        shown.frame();

        assert_eq!(shown.name(shown.window.focus), want);
    }

    #[rstest]
    #[case::forward("a", false, "b")]
    #[case::backward("y", true, "a")]
    fn tab_is_judged_with_the_focus_before_the_move(
        #[case] from: &str,
        #[case] backward: bool,
        #[case] want: &str,
    ) {
        let mut shown = Shown::new(BY_FOCUS_WITHIN);
        shown.focus(from);

        assert_eq!(shown.tab(backward), want);
    }

    #[test]
    fn a_state_change_that_hides_the_focused_control_blurs_it_once() {
        let mut shown = Shown::new(BY_CHECKED);
        check(&mut shown, "c", true);
        shown.focus("b");
        check(&mut shown, "c", false);

        shown.document.observe_focus(shown.window.focus);
        let plan = shown.document.plan_focus_frame();
        shown.window.apply(&plan);

        assert_eq!(plan.transitions.len(), 1);
        assert_eq!(shown.window.focus, None);
    }

    #[test]
    fn no_focus_work_is_queued_once_focus_has_settled() {
        let mut shown = Shown::new(BY_FOCUS_WITHIN);
        request(&mut shown, &["a"]);
        shown.frame();
        let moved = shown.document.has_queued_focus_work();
        shown.frame();

        assert!(moved);
        assert!(!shown.document.has_queued_focus_work());
    }

    #[rstest]
    #[case::no_state_rule("#b { display: none }", false)]
    #[case::state_rule_without_visibility("input:checked { width: 1px }", false)]
    #[case::state_rule_with_display("input:checked { display: none }", true)]
    #[case::state_rule_with_visibility("input:checked { visibility: hidden }", true)]
    #[case::has_rule_with_display("div:has(input) { display: none }", true)]
    fn a_state_change_queues_focus_work_only_for_a_rule_that_can_hide(
        #[case] css: &str,
        #[case] queued: bool,
    ) {
        let mut shown = Shown::new(&format!("<style>{css}</style><input type=checkbox id=c>"));
        shown.frame();

        check(&mut shown, "c", true);

        assert_eq!(shown.document.has_queued_focus_work(), queued);
    }

    #[test]
    fn a_removed_sibling_lets_its_rule_stop_hiding_a_control() {
        let mut shown = Shown::new(concat!(
            "<style>#s + #b { display: none }</style>",
            "<div id=s></div><button id=b></button>"
        ));
        let s = shown.id("s");

        remove(&mut shown, BODY, s);
        shown.frame();

        assert_eq!(shown.tab(false), "b");
    }

    #[rstest]
    #[case::element_added(false)]
    #[case::text_written(true)]
    fn a_node_that_stops_being_empty_gives_its_hidden_sibling_a_tab_stop(#[case] by_text: bool) {
        let mut shown = Shown::new(concat!(
            "<style>#l:empty + #b { display: none }</style>",
            "<button id=a></button><div id=l></div><button id=b></button>"
        ));
        let l = shown.id("l");
        let text = shown.document.create_node("#text").unwrap();
        if by_text {
            append(&mut shown, l, text);
        }

        let reached = tab_after(shown, |shown| {
            if by_text {
                shown.document.set_data(text, "x").unwrap();
            } else {
                let item = shown.document.create_node("div").unwrap();
                append(shown, l, item);
            }
        });

        assert_eq!(reached, "b");
    }

    #[test]
    fn an_edited_sheet_is_seen_by_a_tab_before_a_frame() {
        let mut shown = hidden_b();
        shown.focus("a");
        let text = sheet_text(&shown);
        shown.document.set_data(text, "").unwrap();

        assert_eq!(shown.tab(false), "b");
    }
}
