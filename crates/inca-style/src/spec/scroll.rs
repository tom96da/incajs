// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scroll container rules, the overflow the viewport takes from `html` or `body`, and the axes
//! a wheel step can scroll.

use super::parse::style_spec_from_props;
use super::{OverflowSpec, StyleSpec, is_display_none, is_invisible};
use crate::StyleCache;
use inca_node::form::display_size;
use inca_node::tree::{NodeId, VirtualNode, VirtualTree};

/// The axes a wheel step can scroll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WheelAxes {
    /// Whether the horizontal axis scrolls.
    pub x: bool,
    /// Whether the vertical axis scrolls.
    pub y: bool,
}

/// The axes along which a wheel step can scroll `id` now. `None` when the node
/// is unknown or not connected, or it or an ancestor is a template or has `display: none`, a
/// hiding `hidden` attribute or `inert`, or `id` itself is invisible and is not the document
/// element. Otherwise an axis is `true` when its used
/// overflow is `scroll` or `auto`; a container with any other overflow gives
/// `Some(WheelAxes { x: false, y: false })`.
#[must_use]
pub fn wheel_axes(tree: &VirtualTree, cache: &StyleCache, id: NodeId) -> Option<WheelAxes> {
    tree.get(id)?;
    if !tree.is_connected(id) {
        return None;
    }
    let out = tree.ancestors(id).any(|id| {
        let Some(node) = tree.get(id) else {
            return false;
        };
        node.is_template()
            || node.attributes().contains_key("inert")
            || is_display_none(tree, cache, id)
    });
    if out || (tree.document_element() != Some(id) && is_invisible(tree, cache, id)) {
        return None;
    }
    Some(used_style(tree, cache, id).scroll_axes())
}

/// The element whose overflow goes to the viewport. `None` without a document element or when it
/// is not displayed. The first displayed `body` child of an `html` whose overflow is `visible` on
/// both axes, else the document element.
fn viewport_source(tree: &VirtualTree, cache: &StyleCache) -> Option<NodeId> {
    let root = tree.document_element()?;
    if is_display_none(tree, cache, root) {
        return None;
    }
    if tree
        .document()
        .and_then(|document| tree.html_element(document))
        == Some(root)
    {
        let style = style_spec_from_props(&cache.computed_style(tree, root));
        let visible = |axis| matches!(axis, None | Some(OverflowSpec::Visible));
        if visible(style.overflow_x) && visible(style.overflow_y) {
            let body = tree.child_ids(root, false).into_iter().find(|&child| {
                tree.get(child).is_some_and(|node| node.is_html("body"))
                    && !is_display_none(tree, cache, child)
            });
            if body.is_some() {
                return body;
            }
        }
    }
    Some(root)
}

/// The overflow of the viewport, x first: each axis of the source with `visible` read as `auto`
/// and `clip` as `hidden`, and `auto` on both axes without a source.
fn viewport_overflow(tree: &VirtualTree, cache: &StyleCache) -> (OverflowSpec, OverflowSpec) {
    let Some(source) = viewport_source(tree, cache) else {
        return (OverflowSpec::Auto, OverflowSpec::Auto);
    };
    let style = style_spec_from_props(&cache.computed_style(tree, source));
    let used = |axis| match axis {
        None | Some(OverflowSpec::Visible) => OverflowSpec::Auto,
        Some(OverflowSpec::Clip) => OverflowSpec::Hidden,
        Some(axis) => axis,
    };
    (used(style.overflow_x), used(style.overflow_y))
}

/// Turns the computed `style` of `id` into its used value. The document element takes the
/// overflow of the viewport and no size, so it fills the window. A `body` whose overflow goes to
/// the viewport takes `visible`. A `textarea` reads an unset or `visible` overflow as `auto`.
/// A drop-down `select` takes `clip`. Every other node keeps `style`.
pub(super) fn apply_used_overflow(
    tree: &VirtualTree,
    cache: &StyleCache,
    id: NodeId,
    style: &mut StyleSpec,
) {
    if let Some(root) = tree.document_element() {
        if id == root {
            let (x, y) = viewport_overflow(tree, cache);
            style.overflow_x = Some(x);
            style.overflow_y = Some(y);
            style.width = None;
            style.height = None;
            style.min_width = None;
            style.min_height = None;
            style.max_width = None;
            style.max_height = None;
        } else if tree.get(id).and_then(VirtualNode::parent) == Some(root)
            && viewport_source(tree, cache) == Some(id)
        {
            style.overflow_x = Some(OverflowSpec::Visible);
            style.overflow_y = Some(OverflowSpec::Visible);
        }
    }
    let drop_down = |node: &VirtualNode| {
        node.is_html("select")
            && !node.attributes().contains_key("multiple")
            && display_size(node) <= 1
    };
    if tree.get(id).is_some_and(drop_down) {
        style.overflow_x = Some(OverflowSpec::Clip);
        style.overflow_y = Some(OverflowSpec::Clip);
    }
    if tree.get(id).is_some_and(|node| node.is_html("textarea")) {
        for axis in [&mut style.overflow_x, &mut style.overflow_y] {
            if matches!(axis, None | Some(OverflowSpec::Visible)) {
                *axis = Some(OverflowSpec::Auto);
            }
        }
    }
}

/// The computed style of `id` with its used overflow.
fn used_style(tree: &VirtualTree, cache: &StyleCache, id: NodeId) -> StyleSpec {
    let mut style = style_spec_from_props(&cache.computed_style(tree, id));
    apply_used_overflow(tree, cache, id, &mut style);
    style
}

impl StyleSpec {
    /// Whether either axis is `hidden` or scrolls, which makes the node a scroll container.
    #[must_use]
    pub fn is_scroll_container(&self) -> bool {
        let scrollable = |axis| {
            matches!(
                axis,
                Some(OverflowSpec::Hidden | OverflowSpec::Scroll | OverflowSpec::Auto)
            )
        };
        scrollable(self.overflow_x) || scrollable(self.overflow_y)
    }

    /// The axes whose overflow is `scroll` or `auto`.
    #[must_use]
    pub fn scroll_axes(&self) -> WheelAxes {
        let scrolls = |axis| matches!(axis, Some(OverflowSpec::Scroll | OverflowSpec::Auto));
        WheelAxes {
            x: scrolls(self.overflow_x),
            y: scrolls(self.overflow_y),
        }
    }

    /// The axes whose overflow is `scroll`: the axes that reserve the width of a scrollbar.
    #[must_use]
    pub fn scroll_keyword_axes(&self) -> WheelAxes {
        WheelAxes {
            x: self.overflow_x == Some(OverflowSpec::Scroll),
            y: self.overflow_y == Some(OverflowSpec::Scroll),
        }
    }
}

/// Whether script can scroll `id`: either axis of its used overflow is `hidden`, `scroll` or
/// `auto`. The document element takes the overflow of the viewport, and a `body` whose overflow
/// goes to the viewport scrolls nothing. A node other than the document element scrolls nothing
/// while it or an ancestor has `display: none` or a hiding `hidden` attribute.
#[must_use]
pub fn is_scroll_container(tree: &VirtualTree, cache: &StyleCache, id: NodeId) -> bool {
    let hidden = tree.document_element() != Some(id)
        && tree
            .ancestors(id)
            .any(|id| is_display_none(tree, cache, id));
    !hidden && used_style(tree, cache, id).is_scroll_container()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::set_style;
    use crate::tests::{Fixture, SVG, classed, html_and_body};

    /// A chain `[grandparent, parent, node]` under a declared document.
    fn chain() -> (VirtualTree, [NodeId; 3]) {
        let mut tree = VirtualTree::new();
        let document = tree.create_node("#document").unwrap();
        tree.set_document(document);
        let ids = ["div"; 3].map(|tag| tree.create_node(tag).unwrap());
        tree.append_child(document, ids[0]).unwrap();
        tree.append_child(ids[0], ids[1]).unwrap();
        tree.append_child(ids[1], ids[2]).unwrap();
        (tree, ids)
    }

    /// `wheel_axes` with the axes as a tuple.
    fn wheel(tree: &VirtualTree, id: NodeId) -> Option<(bool, bool)> {
        wheel_axes(tree, &StyleCache::new(), id).map(|axes| (axes.x, axes.y))
    }

    /// A style with these overflow values.
    fn overflowing(x: OverflowSpec, y: OverflowSpec) -> StyleSpec {
        StyleSpec {
            overflow_x: Some(x),
            overflow_y: Some(y),
            ..StyleSpec::default()
        }
    }

    #[rstest]
    #[case::scroll_y(Some("hidden"), Some("scroll"), (false, true))]
    #[case::scroll_x(Some("scroll"), Some("hidden"), (true, false))]
    #[case::auto_y(Some("hidden"), Some("auto"), (false, true))]
    #[case::hidden(Some("hidden"), Some("hidden"), (false, false))]
    fn wheel_axes_follow_the_scroll_overflow_of_each_axis(
        #[case] overflow_x: Option<&str>,
        #[case] overflow_y: Option<&str>,
        #[case] want: (bool, bool),
    ) {
        let (mut tree, [_, _, node]) = chain();
        for (key, value) in [("overflow_x", overflow_x), ("overflow_y", overflow_y)] {
            if let Some(value) = value {
                set_style(&mut tree, node, key, value).unwrap();
            }
        }
        assert_eq!(wheel(&tree, node), Some(want));
    }

    enum Where {
        Own,
        Parent,
        Grandparent,
    }

    enum Hide {
        DisplayNone,
        HiddenAttribute,
        Inert,
    }

    #[rstest]
    #[case::own_display_none(Where::Own, Hide::DisplayNone)]
    #[case::own_hidden_attribute(Where::Own, Hide::HiddenAttribute)]
    #[case::own_inert(Where::Own, Hide::Inert)]
    #[case::parent_display_none(Where::Parent, Hide::DisplayNone)]
    #[case::parent_hidden_attribute(Where::Parent, Hide::HiddenAttribute)]
    #[case::parent_inert(Where::Parent, Hide::Inert)]
    #[case::grandparent_display_none(Where::Grandparent, Hide::DisplayNone)]
    fn wheel_axes_is_none_for_a_hidden_or_inert_node(#[case] at: Where, #[case] hide: Hide) {
        let (mut tree, [grandparent, parent, node]) = chain();
        set_style(&mut tree, node, "overflow", "scroll").unwrap();
        let target = match at {
            Where::Own => node,
            Where::Parent => parent,
            Where::Grandparent => grandparent,
        };
        match hide {
            Hide::DisplayNone => set_style(&mut tree, target, "display", "none").unwrap(),
            Hide::HiddenAttribute => tree.set_attribute(target, "hidden", true).unwrap(),
            Hide::Inert => tree.set_attribute(target, "inert", true).unwrap(),
        }
        assert_eq!(wheel(&tree, node), None);
    }

    #[test]
    fn wheel_axes_follow_the_used_visibility_of_the_node() {
        let (mut tree, [_, parent, node]) = chain();
        set_style(&mut tree, parent, "overflow", "scroll").unwrap();
        set_style(&mut tree, node, "overflow", "scroll").unwrap();
        set_style(&mut tree, parent, "visibility", "hidden").unwrap();
        assert_eq!(wheel(&tree, parent), None);
        assert_eq!(wheel(&tree, node), None);

        set_style(&mut tree, node, "visibility", "visible").unwrap();
        assert_eq!(wheel(&tree, node), Some((true, true)));
    }

    #[rstest]
    #[case::the_document_element(0, Some((true, true)))]
    #[case::a_body_that_is_the_viewport_source(1, None)]
    fn wheel_axes_of_a_hidden_viewport_node(#[case] at: usize, #[case] want: Option<(bool, bool)>) {
        let (mut tree, nodes) = html_and_body();
        set_style(&mut tree, nodes[at], "visibility", "hidden").unwrap();
        assert_eq!(wheel(&tree, nodes[at]), want);
    }

    #[test]
    fn wheel_axes_is_none_for_an_unknown_node() {
        assert_eq!(wheel(&VirtualTree::new(), 42), None);
    }

    #[test]
    fn wheel_axes_is_none_for_a_detached_node() {
        let (mut tree, [_, parent, node]) = chain();
        set_style(&mut tree, node, "overflow", "scroll").unwrap();
        tree.remove_child(parent, node).unwrap();
        assert_eq!(wheel(&tree, node), None);
    }

    #[test]
    fn wheel_axes_is_not_none_under_an_svg_template() {
        let (mut tree, [_, parent, node]) = chain();
        set_style(&mut tree, node, "overflow", "scroll").unwrap();
        let template = tree.create_element_ns(Some(SVG), None, "template").unwrap();
        tree.append_child(parent, template).unwrap();
        tree.append_child(template, node).unwrap();

        assert_eq!(wheel(&tree, node), Some((true, true)));
    }

    #[test]
    fn wheel_axes_is_none_under_a_template() {
        let (mut tree, [_, parent, node]) = chain();
        set_style(&mut tree, node, "overflow", "scroll").unwrap();
        let template = tree.create_node("template").unwrap();
        tree.append_child(parent, template).unwrap();
        tree.append_child(template, node).unwrap();

        assert_eq!(wheel(&tree, node), None);
    }

    #[rstest]
    #[case::scroll(OverflowSpec::Scroll, true)]
    #[case::auto(OverflowSpec::Auto, true)]
    #[case::hidden(OverflowSpec::Hidden, false)]
    fn scroll_axes_follow_the_overflow_of_each_axis(
        #[case] overflow: OverflowSpec,
        #[case] want: bool,
    ) {
        let axes = overflowing(overflow, OverflowSpec::Visible).scroll_axes();
        assert_eq!((axes.x, axes.y), (want, false));
    }

    #[rstest]
    #[case::scroll(OverflowSpec::Scroll, true)]
    #[case::auto(OverflowSpec::Auto, false)]
    #[case::hidden(OverflowSpec::Hidden, false)]
    fn scroll_keyword_axes_hold_the_scroll_value_only(
        #[case] overflow: OverflowSpec,
        #[case] want: bool,
    ) {
        let axes = overflowing(OverflowSpec::Visible, overflow).scroll_keyword_axes();
        assert_eq!((axes.x, axes.y), (false, want));
    }

    #[test]
    fn a_hidden_attribute_does_not_hide_a_node_whose_display_is_set() {
        let (mut tree, [_, parent, node]) = chain();
        set_style(&mut tree, node, "overflow_x", "hidden").unwrap();
        set_style(&mut tree, node, "overflow_y", "scroll").unwrap();
        tree.set_attribute(parent, "hidden", true).unwrap();
        set_style(&mut tree, parent, "display", "flex").unwrap();
        assert_eq!(wheel(&tree, node), Some((false, true)));
    }

    #[test]
    fn a_rule_overflow_makes_a_scroll_container() {
        let mut f = Fixture::new();
        f.sheet(".s { overflow: scroll }");
        let node = classed(&mut f, "s");
        let plain = classed(&mut f, "plain");

        assert!(is_scroll_container(&f.tree, &f.cache, node));
        assert!(!is_scroll_container(&f.tree, &f.cache, plain));
    }

    /// Sets each style prop of `styles` on `node`.
    fn styled(tree: &mut VirtualTree, node: NodeId, styles: &[(&str, &str)]) {
        for (key, value) in styles {
            set_style(tree, node, *key, *value).unwrap();
        }
    }

    #[rstest]
    #[case::own_display_none(2, display_none)]
    #[case::own_hidden_attribute(2, hidden)]
    #[case::ancestor_display_none(1, display_none)]
    #[case::ancestor_hidden_attribute(1, hidden)]
    fn a_node_that_is_not_displayed_is_no_scroll_container(
        #[case] at: usize,
        #[case] hide: fn(&mut VirtualTree, NodeId),
    ) {
        let (mut tree, nodes) = chain();
        set_style(&mut tree, nodes[2], "overflow", "scroll").unwrap();
        hide(&mut tree, nodes[at]);
        assert!(!is_scroll_container(&tree, &StyleCache::new(), nodes[2]));
    }

    #[test]
    fn the_document_element_stays_a_scroll_container_while_not_displayed() {
        let (mut tree, [root, ..]) = chain();
        display_none(&mut tree, root);
        assert!(is_scroll_container(&tree, &StyleCache::new(), root));
    }

    fn source(tree: &VirtualTree) -> Option<NodeId> {
        viewport_source(tree, &StyleCache::new())
    }

    fn used_overflow(
        tree: &VirtualTree,
        id: NodeId,
    ) -> (Option<OverflowSpec>, Option<OverflowSpec>) {
        let style = crate::build_spec(tree, &StyleCache::new(), id)
            .unwrap()
            .style;
        (style.overflow_x, style.overflow_y)
    }

    #[rstest]
    #[case::unset(&[], (OverflowSpec::Auto, OverflowSpec::Auto), true)]
    #[case::visible(
        &[("overflow", "visible")],
        (OverflowSpec::Auto, OverflowSpec::Auto),
        true
    )]
    #[case::hidden(
        &[("overflow", "hidden")],
        (OverflowSpec::Hidden, OverflowSpec::Hidden),
        false
    )]
    #[case::each_axis(
        &[("overflow_x", "hidden")],
        (OverflowSpec::Hidden, OverflowSpec::Auto),
        true
    )]
    fn a_textarea_takes_its_used_overflow_from_its_style(
        #[case] styles: &[(&str, &str)],
        #[case] want: (OverflowSpec, OverflowSpec),
        #[case] wheel_y: bool,
    ) {
        let (mut tree, [_, _, node]) = chain();
        let textarea = tree.create_node("textarea").unwrap();
        tree.append_child(node, textarea).unwrap();
        styled(&mut tree, textarea, styles);

        assert_eq!(used_overflow(&tree, textarea), (Some(want.0), Some(want.1)));
        assert!(is_scroll_container(&tree, &StyleCache::new(), textarea));
        assert_eq!(wheel(&tree, textarea).is_some_and(|axes| axes.1), wheel_y);
    }

    #[test]
    fn a_tree_without_a_document_element_gives_the_viewport_auto_from_no_source() {
        let mut tree = VirtualTree::new();
        let document = tree.create_node("#document").unwrap();
        tree.set_document(document);

        assert_eq!(source(&tree), None);
        assert_eq!(
            viewport_overflow(&tree, &StyleCache::new()),
            (OverflowSpec::Auto, OverflowSpec::Auto)
        );
    }

    fn display_none(tree: &mut VirtualTree, node: NodeId) {
        set_style(tree, node, "display", "none").unwrap();
    }

    fn hidden(tree: &mut VirtualTree, node: NodeId) {
        tree.set_attribute(node, "hidden", true).unwrap();
    }

    #[rstest]
    #[case::display_none(display_none)]
    #[case::hidden_attribute(hidden)]
    fn an_html_that_is_not_displayed_gives_no_source(#[case] hide: fn(&mut VirtualTree, NodeId)) {
        let (mut tree, [html, _]) = html_and_body();
        hide(&mut tree, html);
        assert_eq!(source(&tree), None);
    }

    #[test]
    fn an_inert_html_passes_the_viewport_overflow_to_its_body() {
        let (mut tree, [html, body]) = html_and_body();
        tree.set_attribute(html, "inert", true).unwrap();
        assert_eq!(source(&tree), Some(body));
    }

    #[test]
    fn a_visible_html_passes_the_viewport_overflow_to_its_body() {
        let (tree, [_, body]) = html_and_body();
        assert_eq!(source(&tree), Some(body));
    }

    #[test]
    fn the_first_displayed_body_child_is_the_source() {
        let (mut tree, [html, first]) = html_and_body();
        display_none(&mut tree, first);
        let second = tree.create_node("body").unwrap();
        tree.append_child(html, second).unwrap();

        assert_eq!(source(&tree), Some(second));
    }

    #[rstest]
    #[case::no_child(None)]
    #[case::a_div_child(Some("div"))]
    fn a_visible_html_without_a_body_child_is_the_source(#[case] child: Option<&str>) {
        let (mut tree, [html, body]) = html_and_body();
        tree.remove_child(html, body).unwrap();
        if let Some(tag) = child {
            let node = tree.create_node(tag).unwrap();
            tree.append_child(html, node).unwrap();
        }
        assert_eq!(source(&tree), Some(html));
    }

    #[rstest]
    #[case::hidden(&[("overflow", "hidden")])]
    #[case::x_hidden_alone(&[("overflow_x", "hidden")])]
    #[case::clip_visible(&[("overflow", "clip visible")])]
    fn an_html_with_overflow_that_is_not_visible_is_the_source(#[case] styles: &[(&str, &str)]) {
        let (mut tree, [html, _]) = html_and_body();
        styled(&mut tree, html, styles);
        assert_eq!(source(&tree), Some(html));
    }

    #[rstest]
    #[case::svg_html(Some(SVG), "html")]
    #[case::div(None, "div")]
    fn a_document_element_that_is_no_html_element_never_passes_to_body(
        #[case] namespace: Option<&str>,
        #[case] tag: &str,
    ) {
        let mut tree = VirtualTree::new();
        let document = tree.create_node("#document").unwrap();
        tree.set_document(document);
        let root = tree.create_element_ns(namespace, None, tag).unwrap();
        let body = tree.create_node("body").unwrap();
        tree.append_child(document, root).unwrap();
        tree.append_child(root, body).unwrap();

        assert_eq!(source(&tree), Some(root));
    }

    #[rstest]
    #[case::visible("visible", "visible", (OverflowSpec::Auto, OverflowSpec::Auto))]
    #[case::clip("clip", "clip", (OverflowSpec::Hidden, OverflowSpec::Hidden))]
    #[case::hidden("hidden", "scroll", (OverflowSpec::Hidden, OverflowSpec::Scroll))]
    #[case::scroll("scroll", "auto", (OverflowSpec::Scroll, OverflowSpec::Auto))]
    #[case::auto("auto", "scroll", (OverflowSpec::Auto, OverflowSpec::Scroll))]
    fn the_viewport_reads_each_axis_of_the_source(
        #[case] x: &str,
        #[case] y: &str,
        #[case] want: (OverflowSpec, OverflowSpec),
    ) {
        let (mut tree, [html, body]) = html_and_body();
        tree.remove_child(html, body).unwrap();
        styled(&mut tree, html, &[("overflow_x", x), ("overflow_y", y)]);

        assert_eq!(viewport_overflow(&tree, &StyleCache::new()), want);
    }

    #[test]
    fn the_document_element_reads_the_overflow_of_the_viewport() {
        let (mut tree, [html, body]) = html_and_body();
        styled(
            &mut tree,
            body,
            &[("overflow_x", "hidden"), ("overflow_y", "scroll")],
        );
        let cache = StyleCache::new();

        assert!(is_scroll_container(&tree, &cache, html));
        assert_eq!(wheel(&tree, html), Some((false, true)));
        assert_eq!(
            used_overflow(&tree, html),
            (Some(OverflowSpec::Hidden), Some(OverflowSpec::Scroll))
        );
    }

    #[test]
    fn a_body_that_is_the_source_reads_visible() {
        let (mut tree, [_, body]) = html_and_body();
        set_style(&mut tree, body, "overflow", "scroll").unwrap();

        assert!(!is_scroll_container(&tree, &StyleCache::new(), body));
        assert_eq!(wheel(&tree, body), Some((false, false)));
        assert_eq!(
            used_overflow(&tree, body),
            (Some(OverflowSpec::Visible), Some(OverflowSpec::Visible))
        );
    }

    #[test]
    fn a_body_that_is_not_the_source_keeps_its_overflow() {
        let (mut tree, [html, body]) = html_and_body();
        set_style(&mut tree, html, "overflow", "hidden").unwrap();
        set_style(&mut tree, body, "overflow", "scroll").unwrap();

        assert_eq!(
            used_overflow(&tree, body),
            (Some(OverflowSpec::Scroll), Some(OverflowSpec::Scroll))
        );
    }

    #[test]
    fn a_node_below_body_keeps_its_overflow() {
        let (mut tree, [_, body]) = html_and_body();
        let node = tree.create_node("div").unwrap();
        tree.append_child(body, node).unwrap();
        set_style(&mut tree, node, "overflow", "scroll").unwrap();

        assert_eq!(
            used_overflow(&tree, node),
            (Some(OverflowSpec::Scroll), Some(OverflowSpec::Scroll))
        );
    }

    #[test]
    fn a_rule_display_none_leaves_the_wheel_no_axes() {
        let mut f = Fixture::new();
        f.sheet(".s { overflow: scroll } .h { display: none }");
        let hidden = classed(&mut f, "h");
        let node = f.add(hidden, "div", "node");
        f.attr(node, "class", "s");

        assert_eq!(wheel(&f.tree, node), None);
    }

    #[rstest]
    #[case::drop_down(&[], OverflowSpec::Clip, false)]
    #[case::size_one(&[("size", "1")], OverflowSpec::Clip, false)]
    #[case::multiple(&[("multiple", "")], OverflowSpec::Scroll, true)]
    #[case::listbox(&[("size", "3")], OverflowSpec::Scroll, true)]
    fn only_a_listbox_select_takes_the_overflow_of_its_style(
        #[case] attributes: &[(&str, &str)],
        #[case] want: OverflowSpec,
        #[case] scrolls: bool,
    ) {
        let (mut tree, [_, _, node]) = chain();
        let select = tree.create_node("select").unwrap();
        tree.append_child(node, select).unwrap();
        for (name, value) in attributes {
            tree.set_attribute(select, *name, *value).unwrap();
        }
        styled(
            &mut tree,
            select,
            &[("overflow_x", "scroll"), ("overflow_y", "scroll")],
        );

        assert_eq!(used_overflow(&tree, select), (Some(want), Some(want)));
        assert_eq!(
            is_scroll_container(&tree, &StyleCache::new(), select),
            scrolls
        );
    }
}
