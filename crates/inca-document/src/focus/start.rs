// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where Tab starts while no node is focused.

use inca_node::tree::VirtualNode;
use inca_node::{NodeId, VirtualTree};

use super::FocusModel;
use super::model::{LastInput, takes_keyboard_input};

/// Where Tab starts while no node is focused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Start {
    /// A mouse press on `node`. `focusing` is the node the press focuses, until the model
    /// sees that focus.
    Press {
        node: NodeId,
        focusing: Option<NodeId>,
    },
    /// The node that took focus last.
    Focus(NodeId),
}

impl Start {
    pub(super) fn node(self) -> NodeId {
        match self {
            Self::Press { node, .. } | Self::Focus(node) => node,
        }
    }
}

/// Whether `node_id` is the document or a child of it. A tree without a document has none.
fn is_document_side(tree: &VirtualTree, node_id: NodeId) -> bool {
    tree.document().is_some_and(|document| {
        node_id == document || tree.get(node_id).and_then(VirtualNode::parent) == Some(document)
    })
}

impl FocusModel {
    /// Records a mouse press on `node_id` as where Tab starts while no node is
    /// focused. `focusing` is the node the press focuses, `None` when it
    /// focuses none or that node already holds focus. A press on `top`
    /// clears the start.
    pub fn press_start(&mut self, node_id: NodeId, top: NodeId, focusing: Option<NodeId>) {
        self.start = (node_id != top).then_some(Start::Press {
            node: node_id,
            focusing,
        });
    }

    /// Records the focus indication of a mouse press on `node_id`. A press on a node that takes
    /// focus makes the last input a pointer, and the node `focusing` it takes a focus that is
    /// indicated when it takes keyboard input. A press that focuses no node leaves both as they
    /// are.
    pub fn press_input(&mut self, tree: &VirtualTree, node_id: NodeId, focusing: Option<NodeId>) {
        if tree
            .ancestors(node_id)
            .all(|id| !self.tracked.contains(&id))
        {
            return;
        }
        self.last_input = LastInput::Pointer;
        if let Some(node) = focusing {
            self.indicate(node, takes_keyboard_input(tree, node));
            // The window still holds the node, so the press takes the owed blur back.
            if self.blur_owed.take_if(|owed| *owed == node).is_some() {
                self.radio.record_moved(tree, node, usize::MAX);
            }
        }
    }

    /// The node Tab starts from while no node is focused.
    #[cfg(test)]
    pub(crate) fn start_node(&self) -> Option<NodeId> {
        self.start.map(Start::node)
    }

    /// Moves where Tab starts off `node_id`'s subtree, which leaves its
    /// place in the tree, to `before`, the node right before that place
    /// ([`VirtualTree::preceding`] taken before the change). A start that
    /// lies outside the subtree stays. `before` being the document or one of its children, or
    /// `None`, clears the start.
    pub fn start_leaves(&mut self, tree: &VirtualTree, node_id: NodeId, before: Option<NodeId>) {
        let Some(start) = self.start else { return };
        if tree
            .ancestors(start.node())
            .any(|ancestor| ancestor == node_id)
        {
            self.start = before
                .filter(|&before| !is_document_side(tree, before))
                .map(|node| Start::Press {
                    node,
                    focusing: None,
                });
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use inca_style::StyleCache;

    use super::*;
    use crate::tests::{
        BODY, DOCUMENT_ELEMENT as DOCUMENT, FakeWindow, apply_frame, drawn, focusable, press,
        rooted_tree, tab, tab_first, tracked,
    };

    #[rstest::rstest]
    #[case::before_is_document(false)]
    #[case::before_is_comment_sibling(true)]
    fn a_start_in_html_clears_when_html_leaves_the_document(#[case] comment: bool) {
        let (mut tree, ids) = rooted_tree(1);
        let document = tree.document().unwrap();
        let html = tree.html_element(document).unwrap();
        if comment {
            let comment = tree.create_node("#comment").unwrap();
            tree.insert_before(document, comment, Some(html)).unwrap();
        }
        let mut registry = FocusModel::default();
        registry.press_start(ids[0], html, None);
        let before = tree.preceding(html);
        tree.remove_child(document, html).unwrap();

        registry.start_leaves(&tree, html, before);

        assert_eq!(registry.start, None);
    }

    #[test]
    fn a_start_clears_when_it_leaves_as_the_first_child_of_html() {
        let (mut tree, _) = rooted_tree(0);
        let html = tree.html_element(tree.document().unwrap()).unwrap();
        let child = tree.create_node("div").unwrap();
        tree.insert_before(html, child, tree.first_child(html))
            .unwrap();
        let mut registry = FocusModel::default();
        registry.press_start(child, html, None);

        registry.start_leaves(&tree, child, tree.preceding(child));

        assert_eq!(registry.start, None);
    }

    #[test]
    fn removing_the_pressed_container_moves_the_start_to_body_where_tab_goes_on() {
        let (mut tree, ids) = rooted_tree(1);
        let document = tree.document().unwrap();
        let html = tree.html_element(document).unwrap();
        let app = tree.create_node("div").unwrap();
        tree.insert_before(BODY, app, Some(ids[0])).unwrap();
        let pressed = tree.create_node("span").unwrap();
        tree.append_child(app, pressed).unwrap();
        let (mut registry, mut surface) = (FocusModel::default(), FakeWindow::default());
        registry.mark_tab_dirty(ids[0]);
        let _ = apply_frame(&mut registry, &tree, &mut surface);
        registry.press_start(pressed, html, None);
        let before = tree.preceding(app);
        tree.remove_child(BODY, app).unwrap();

        registry.start_leaves(&tree, app, before);
        let start = registry.start_node();
        registry.observe_node(&tree, surface.focus);
        let (target, _) = registry.plan_tab(&tree, &StyleCache::new(), document, false);

        assert_eq!((start, target), (Some(BODY), Some(ids[0])));
    }

    #[test]
    fn a_parentless_before_keeps_the_start() {
        let (mut tree, ids) = rooted_tree(1);
        let html = tree.html_element(tree.document().unwrap()).unwrap();
        let (child, loose) = (ids[0], tree.create_node("div").unwrap());
        let mut registry = FocusModel::default();
        registry.press_start(child, html, None);

        registry.start_leaves(&tree, child, Some(loose));

        assert_eq!(
            registry.start,
            Some(Start::Press {
                node: loose,
                focusing: None
            })
        );
    }

    #[rstest::rstest]
    #[case::text_input("input", None, true)]
    #[case::unknown_type("input", Some("nonsense"), true)]
    #[case::search("input", Some("search"), true)]
    #[case::number("input", Some("number"), true)]
    #[case::textarea("textarea", None, true)]
    #[case::select("select", None, true)]
    #[case::button("button", None, false)]
    #[case::checkbox("input", Some("checkbox"), false)]
    #[case::range("input", Some("range"), false)]
    #[case::color("input", Some("color"), false)]
    #[case::submit("input", Some("submit"), false)]
    #[case::link("a", None, false)]
    #[case::div("div", None, false)]
    fn a_press_indicates_the_focus_of_a_node_that_takes_keyboard_input(
        #[case] tag: &str,
        #[case] kind: Option<&str>,
        #[case] expected: bool,
    ) {
        let (mut tree, _) = rooted_tree(0);
        let node = focusable(&mut tree, tag, kind);
        let (mut model, mut window) = tracked(&tree, &[node]);

        press(&mut model, &tree, &mut window, node);

        assert_eq!(drawn(&model, &tree), (Some(node), expected));
    }

    #[test]
    fn a_press_on_the_indicated_focused_node_keeps_the_indication() {
        let (mut tree, _) = rooted_tree(0);
        let node = focusable(&mut tree, "button", None);
        let (mut model, mut window) = tracked(&tree, &[node]);
        tab_first(&mut model, &tree, &mut window);

        model.press_start(node, BODY, None);
        model.press_input(&tree, node, None);
        let _ = apply_frame(&mut model, &tree, &mut window);

        assert_eq!(drawn(&model, &tree), (Some(node), true));
    }

    #[test]
    fn a_press_that_focuses_no_node_leaves_the_last_input() {
        let (mut tree, _) = rooted_tree(0);
        let button = focusable(&mut tree, "button", None);
        let (mut model, mut window) = tracked(&tree, &[button]);
        model.key_pressed(true);

        model.press_input(&tree, BODY, None);
        window.focus = Some(button);
        let _ = apply_frame(&mut model, &tree, &mut window);

        assert_eq!(drawn(&model, &tree), (Some(button), true));
    }

    /// A focus request for `node` and a blur of it, each on a frame of its own.
    fn focus_then_blur(
        model: &mut FocusModel,
        tree: &VirtualTree,
        window: &mut FakeWindow,
        node: NodeId,
    ) {
        model.request_focus(node, false);
        let _ = apply_frame(model, tree, window);
        model.request_blur(node);
        let _ = apply_frame(model, tree, window);
    }

    #[test]
    fn a_press_on_the_document_element_forgets_the_start() {
        let (tree, ids) = rooted_tree(3);
        let (mut model, mut window) = tracked(&tree, &ids);
        model.press_start(ids[1], DOCUMENT, None);
        model.press_start(DOCUMENT, DOCUMENT, None);

        assert_eq!(tab(&mut model, &tree, &mut window, true), Some(ids[2]));
    }

    #[test]
    fn a_press_that_focuses_a_node_stays_the_start() {
        let (tree, ids) = rooted_tree(2);
        let (mut model, mut window) = tracked(&tree, &ids);
        model.press_start(ids[0], DOCUMENT, Some(ids[0]));
        focus_then_blur(&mut model, &tree, &mut window, ids[0]);

        assert_eq!(tab(&mut model, &tree, &mut window, true), Some(ids[0]));
    }

    #[test]
    fn a_later_focus_of_the_pressed_node_becomes_the_start() {
        let (tree, ids) = rooted_tree(2);
        let (mut model, mut window) = tracked(&tree, &ids);
        model.press_start(ids[0], DOCUMENT, Some(ids[0]));
        focus_then_blur(&mut model, &tree, &mut window, ids[0]);
        focus_then_blur(&mut model, &tree, &mut window, ids[0]);

        assert_eq!(tab(&mut model, &tree, &mut window, true), None);
    }

    #[test]
    fn a_start_outside_the_leaving_subtree_stays() {
        let (tree, ids) = rooted_tree(3);
        let (mut model, mut window) = tracked(&tree, &ids);
        model.press_start(ids[1], DOCUMENT, None);
        model.start_leaves(&tree, ids[0], tree.preceding(ids[0]));

        assert_eq!(tab(&mut model, &tree, &mut window, false), Some(ids[2]));
    }
}
