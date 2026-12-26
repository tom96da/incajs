// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The values a node takes from its ancestors.

use super::VisibilitySpec;
use super::parse::{AutoColorSpec, ColorSpec, auto_color_from};
use crate::MatchFocus;
use crate::StyleCache;
use inca_node::tree::{AttributeValue, NodeId, VirtualTree};

/// What the ancestors of a node pass down to it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Inherited {
    /// An ancestor has the `inert` attribute.
    pub(super) inert: bool,
    /// The used `visibility` of the parent is `visible`.
    pub(super) visible: bool,
    /// The used `accent-color` of the parent; `None` is `auto`.
    pub(super) accent: Option<ColorSpec>,
}

impl Inherited {
    /// What the ancestors of `root` pass down to it. `None` if `root` doesn't resolve.
    pub(super) fn above(tree: &VirtualTree, cache: &StyleCache, root: NodeId) -> Option<Self> {
        let parent = tree.get(root)?.parent();
        let mut inert = false;
        let mut cursor = parent;
        while let Some(ancestor) = cursor.and_then(|id| tree.get(id)) {
            inert |= ancestor.attributes().contains_key("inert");
            cursor = ancestor.parent();
        }
        Some(Self {
            inert,
            visible: parent.is_none_or(|parent| !is_invisible(tree, cache, parent)),
            accent: parent.and_then(|parent| used_accent(tree, cache, parent)),
        })
    }
}

/// Whether the used `visibility` of `id` is `hidden` or `collapse`: the first valid value on the
/// node or its ancestors, nearest first, and `visible` when none is set. `false` for an unknown
/// id.
#[must_use]
pub fn is_invisible(tree: &VirtualTree, cache: &StyleCache, id: NodeId) -> bool {
    is_invisible_with(tree, cache, id, MatchFocus::Drawn)
}

/// [`is_invisible`] with `focus` for the focus pseudo-classes.
#[must_use]
pub fn is_invisible_with(
    tree: &VirtualTree,
    cache: &StyleCache,
    id: NodeId,
    focus: MatchFocus,
) -> bool {
    tree.get(id).is_some()
        && tree
            .ancestors(id)
            .find_map(|id| {
                cache
                    .computed_style_with(tree, id, focus)
                    .get("visibility")
                    .and_then(AttributeValue::as_str)
                    .and_then(VisibilitySpec::from_name)
            })
            .is_some_and(|value| value != VisibilitySpec::Visible)
}

/// The used `accent-color` of `id`: the first valid value on the node or its ancestors, nearest
/// first. `None` is `auto`, which is also the value when none is set.
fn used_accent(tree: &VirtualTree, cache: &StyleCache, id: NodeId) -> Option<ColorSpec> {
    let value = tree.ancestors(id).find_map(|id| {
        cache
            .computed_style(tree, id)
            .get("accent_color")
            .and_then(auto_color_from)
    })?;
    match value {
        AutoColorSpec::Color(color) => Some(color),
        AutoColorSpec::Auto => None,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::spec::{DisplaySpec, ElementSpec, ElementTag, build_spec};
    use crate::tests::{Fixture, classed};
    use crate::{set_style, set_style_text};

    /// `document > a > b > c`, each node with the `visibility` of `values` when it is not empty.
    fn visibility_chain(values: [&str; 3]) -> (VirtualTree, [NodeId; 3]) {
        let mut tree = VirtualTree::new();
        let document = tree.create_node("#document").unwrap();
        tree.set_document(document);
        let ids = ["div"; 3].map(|tag| tree.create_node(tag).unwrap());
        tree.append_child(document, ids[0]).unwrap();
        tree.append_child(ids[0], ids[1]).unwrap();
        tree.append_child(ids[1], ids[2]).unwrap();
        for (id, value) in ids.into_iter().zip(values) {
            if !value.is_empty() {
                set_style(&mut tree, id, "visibility", value).unwrap();
            }
        }
        (tree, ids)
    }

    #[rstest]
    #[case::unset(["", "", ""], [true, true, true])]
    #[case::own_hidden(["", "hidden", ""], [true, false, false])]
    #[case::collapse_hides_like_hidden(["collapse", "", ""], [false, false, false])]
    #[case::visible_below_hidden(["hidden", "visible", ""], [false, true, true])]
    #[case::hidden_below_visible(["hidden", "visible", "hidden"], [false, true, false])]
    #[case::an_invalid_value_inherits(["hidden", "nope", ""], [false, false, false])]
    fn the_used_visibility_is_the_nearest_valid_value(
        #[case] values: [&str; 3],
        #[case] want: [bool; 3],
    ) {
        let (tree, ids) = visibility_chain(values);
        let spec = build_spec(&tree, &StyleCache::new(), ids[0]).unwrap();

        let walked = [&spec, &spec.children[0], &spec.children[0].children[0]];
        assert_eq!(walked.map(|spec| spec.visible), want);
    }

    #[rstest]
    #[case::own_hidden(["", "hidden", ""], [true, false, false])]
    #[case::collapse_hides_like_hidden(["collapse", "", ""], [false, false, false])]
    #[case::visible_below_hidden(["hidden", "visible", ""], [false, true, true])]
    #[case::hidden_below_visible(["hidden", "visible", "hidden"], [false, true, false])]
    #[case::an_invalid_value_inherits(["hidden", "nope", ""], [false, false, false])]
    fn a_node_built_alone_takes_the_used_visibility_of_its_chain(
        #[case] values: [&str; 3],
        #[case] want: [bool; 3],
    ) {
        let (tree, ids) = visibility_chain(values);
        let cache = StyleCache::new();

        assert_eq!(ids.map(|id| !is_invisible(&tree, &cache, id)), want);
        assert_eq!(
            ids.map(|id| build_spec(&tree, &cache, id).unwrap().visible),
            want
        );
    }

    #[test]
    fn an_unknown_id_is_not_invisible() {
        assert!(!is_invisible(&VirtualTree::new(), &StyleCache::new(), 42));
    }

    #[rstest]
    #[case::from_a_sheet(".a { visibility: hidden }", "", false)]
    #[case::from_style_text("", "visibility: hidden", false)]
    #[case::style_text_beats_a_sheet(".a { visibility: hidden }", "visibility: visible", true)]
    fn visibility_is_read_from_a_sheet_and_from_style_text(
        #[case] css: &str,
        #[case] style_text: &str,
        #[case] visible: bool,
    ) {
        let mut f = Fixture::new();
        f.sheet(css);
        let node = classed(&mut f, "a");
        set_style_text(&mut f.tree, node, style_text).unwrap();

        assert_eq!(is_invisible(&f.tree, &f.cache, node), !visible);
        assert_eq!(
            build_spec(&f.tree, &f.cache, node).unwrap().visible,
            visible
        );
    }

    #[rstest]
    #[case::text_node("#text")]
    #[case::text_control("input")]
    fn a_child_takes_the_visibility_of_its_hidden_parent(#[case] tag: &str) {
        let mut tree = VirtualTree::new();
        let [parent, child] = ["div", tag].map(|tag| tree.create_node(tag).unwrap());
        tree.append_child(parent, child).unwrap();
        set_style(&mut tree, parent, "visibility", "hidden").unwrap();

        let spec = build_spec(&tree, &StyleCache::new(), parent).unwrap();

        assert!(!spec.children[0].visible);
    }

    #[test]
    fn visibility_leaves_the_display_of_a_child_alone() {
        let (mut tree, ids) = visibility_chain(["hidden", "", ""]);
        set_style(&mut tree, ids[2], "display", "none").unwrap();

        let spec = build_spec(&tree, &StyleCache::new(), ids[2]).unwrap();

        assert_eq!(
            (spec.style.display, spec.visible),
            (Some(DisplaySpec::None), false)
        );
    }

    const RED: Option<ColorSpec> = Some(ColorSpec::opaque(0xff_0000));
    const BLUE: Option<ColorSpec> = Some(ColorSpec::opaque(0x00_00ff));

    /// `div > div > input[type=checkbox]` with the `accentColor` of `values`, outermost first.
    fn accent_chain(values: [&str; 3]) -> (VirtualTree, [NodeId; 3]) {
        let mut tree = VirtualTree::new();
        let ids = ["div", "div", "input"].map(|tag| tree.create_node(tag).unwrap());
        tree.set_attribute(ids[2], "type", "checkbox").unwrap();
        tree.append_child(ids[0], ids[1]).unwrap();
        tree.append_child(ids[1], ids[2]).unwrap();
        for (id, value) in ids.into_iter().zip(values) {
            if !value.is_empty() {
                set_style(&mut tree, id, "accent_color", value).unwrap();
            }
        }
        (tree, ids)
    }

    fn accent_of_the_checkbox(spec: &ElementSpec) -> Option<ColorSpec> {
        match spec.tag {
            ElementTag::Toggle(toggle) => toggle.accent,
            _ => accent_of_the_checkbox(&spec.children[0]),
        }
    }

    #[rstest]
    #[case::own_color(["#0000ff", "", "#ff0000"], RED)]
    #[case::own_auto_under_a_colored_parent(["", "#ff0000", "auto"], None)]
    #[case::from_a_grandparent(["#ff0000", "", ""], RED)]
    #[case::nearest_parent(["#ff0000", "#0000ff", ""], BLUE)]
    #[case::an_invalid_value_inherits(["#ff0000", "nope", ""], RED)]
    #[case::unset_to_the_root(["", "", ""], None)]
    fn the_used_accent_color_is_the_nearest_valid_value(
        #[case] values: [&str; 3],
        #[case] want: Option<ColorSpec>,
    ) {
        let (tree, ids) = accent_chain(values);
        let spec = build_spec(&tree, &StyleCache::new(), ids[0]).unwrap();

        assert_eq!(accent_of_the_checkbox(&spec), want);
    }

    #[test]
    fn a_checkbox_built_as_root_takes_the_accent_of_its_ancestors() {
        let (tree, ids) = accent_chain(["#ff0000", "", ""]);
        let spec = build_spec(&tree, &StyleCache::new(), ids[2]).unwrap();

        assert_eq!(accent_of_the_checkbox(&spec), RED);
    }
}
