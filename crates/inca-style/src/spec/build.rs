// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The element spec of a node and its subtree: the kind of each element, its style, its
//! inertness and the hiding by the `hidden` attribute.

use std::sync::Arc;

use super::parse::style_spec_from_props;
use super::scroll::apply_used_overflow;
use super::{DisplaySpec, StyleSpec, VisibilitySpec};
use crate::StyleCache;
use inca_node::form::{InputKind, input_kind, is_read_only_control};
use inca_node::tree::{AttributeValue, NodeId, NodeKind, StyleMap, VirtualNode, VirtualTree};

/// What kind of element a [`VirtualNode`] maps to.
///
/// Three kinds exist, chosen by the node kind and the `"input"` and `"textarea"` tag names.
///
/// Text is always its own node with a stable id, never a bare string child
/// of a container. Every rendered text run is addressable by [`NodeId`].
#[derive(Debug, Clone, PartialEq)]
pub enum ElementTag {
    /// Any element tag name other than `"input"` and `"textarea"`: a generic styled box.
    Container,
    /// A `"#text"` tag: its data. Its children are not rendered.
    Text(Arc<str>),
    /// An `"input"` or `"textarea"` tag: the text held per node, drawn over the box.
    /// `placeholder` is its `placeholder` attribute under the line-break rule of the control
    /// (missing or non-string → empty). `editable` is false with a `readonly` or `disabled`
    /// attribute. `size` is `None` for an `input` and the `(cols, rows)` of a `textarea`. Its
    /// children are not rendered.
    TextControl {
        placeholder: String,
        editable: bool,
        /// Whether the value is drawn as its mask.
        password: bool,
        size: Option<(u32, u32)>,
    },
}

/// A recursive description of one [`VirtualNode`] and its subtree.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementSpec {
    pub id: NodeId,
    pub tag: ElementTag,
    pub style: StyleSpec,
    /// The node or an ancestor has the `inert` attribute. The node reports
    /// no mouse target and no hover.
    pub inert: bool,
    /// The used `visibility` is `visible`: the node's own value, else its parent's.
    pub visible: bool,
    pub children: Vec<ElementSpec>,
}

/// Builds an [`ElementSpec`] for `root` and its whole subtree. `None` if `root` doesn't resolve
/// (the convention of [`VirtualTree::get`]) or is a comment, a `<style>` element, a template or an
/// HTML `head`.
/// It skips a child id that doesn't resolve.
#[must_use]
pub fn build_spec(tree: &VirtualTree, cache: &StyleCache, root: NodeId) -> Option<ElementSpec> {
    let mut inert = false;
    let mut cursor = tree.get(root)?.parent();
    while let Some(ancestor) = cursor.and_then(|id| tree.get(id)) {
        inert |= ancestor.attributes().contains_key("inert");
        cursor = ancestor.parent();
    }
    let visible = tree
        .get(root)?
        .parent()
        .is_none_or(|parent| !is_invisible(tree, cache, parent));
    build_spec_inner(tree, cache, root, inert, visible)
}

/// Whether the `hidden` attribute hides `node`: it is present in the Hidden
/// state (any value except `until-found`) and `computed` sets no `display`.
fn hidden_with(node: &VirtualNode, computed: &StyleMap) -> bool {
    let until_found = matches!(
        node.attributes().get("hidden"),
        Some(AttributeValue::String(value)) if value.eq_ignore_ascii_case("until-found")
    );
    let display_set = computed
        .get("display")
        .is_some_and(|value| value.as_str() != Some(""));
    node.attributes().contains_key("hidden") && !until_found && !display_set
}

/// Whether `node` is of a kind that takes part in the layout. `false` for a `<style>` element, a
/// template, a comment and an HTML `head`, whatever their style.
#[must_use]
pub fn is_drawn_kind(node: &VirtualNode) -> bool {
    !(node.is_style()
        || node.is_template()
        || node.is_html("head")
        || node.kind() == NodeKind::Comment)
}

/// The `display` of the computed style of `id` that the element spec reads. `None` when no
/// `display` is set or its value is not one the spec knows.
#[must_use]
pub fn computed_display(tree: &VirtualTree, cache: &StyleCache, id: NodeId) -> Option<DisplaySpec> {
    style_spec_from_props(&cache.computed_style(tree, id)).display
}

/// Whether `id` is not displayed: its computed `display` is `none`, or the `hidden` attribute
/// hides it. `false` for an unknown id.
#[must_use]
pub fn is_display_none(tree: &VirtualTree, cache: &StyleCache, id: NodeId) -> bool {
    tree.get(id).is_some_and(|node| {
        let computed = cache.computed_style(tree, id);
        style_spec_from_props(&computed).display == Some(DisplaySpec::None)
            || hidden_with(node, &computed)
    })
}

/// Whether the used `visibility` of `id` is `hidden` or `collapse`: the first valid value on the
/// node or its ancestors, nearest first, and `visible` when none is set. `false` for an unknown
/// id.
#[must_use]
pub fn is_invisible(tree: &VirtualTree, cache: &StyleCache, id: NodeId) -> bool {
    tree.get(id).is_some()
        && tree
            .ancestors(id)
            .find_map(|id| {
                cache
                    .computed_style(tree, id)
                    .get("visibility")
                    .and_then(AttributeValue::as_str)
                    .and_then(VisibilitySpec::from_name)
            })
            .is_some_and(|value| value != VisibilitySpec::Visible)
}

fn build_spec_inner(
    tree: &VirtualTree,
    cache: &StyleCache,
    root: NodeId,
    inert_above: bool,
    visible_above: bool,
) -> Option<ElementSpec> {
    let node = tree.get(root)?;
    if !is_drawn_kind(node) {
        return None;
    }
    let inert = inert_above || node.attributes().contains_key("inert");

    let tag = match node.kind() {
        NodeKind::Text => ElementTag::Text(node.data().into()),
        _ => match node.text_control() {
            Some(line_breaks) => {
                let attributes = node.attributes();
                ElementTag::TextControl {
                    placeholder: attributes
                        .get("placeholder")
                        .and_then(AttributeValue::as_str)
                        .map_or_default(|text| line_breaks.value(text)),
                    editable: !is_read_only_control(tree, root),
                    password: node.is_html("input") && input_kind(node) == InputKind::Password,
                    size: node.character_size(),
                }
            }
            None => ElementTag::Container,
        },
    };

    let computed = cache.computed_style(tree, root);
    let mut style = style_spec_from_props(&computed);
    apply_used_overflow(tree, cache, root, &mut style);
    if hidden_with(node, &computed) {
        style.display = Some(DisplaySpec::None);
    }
    let visible = match style.visibility {
        Some(VisibilitySpec::Visible) => true,
        Some(VisibilitySpec::Hidden | VisibilitySpec::Collapse) => false,
        None => visible_above,
    };
    let children = if matches!(tag, ElementTag::Text(_) | ElementTag::TextControl { .. }) {
        Vec::new()
    } else {
        node.children()
            .iter()
            .filter_map(|&child_id| build_spec_inner(tree, cache, child_id, inert, visible))
            .collect()
    };

    Some(ElementSpec {
        id: root,
        tag,
        style,
        inert,
        visible,
        children,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::tests::{Fixture, HTML, SVG, classed, html_and_body};
    use crate::{remove_style, set_style, set_style_text};

    #[test]
    fn unknown_root_returns_none() {
        let tree = VirtualTree::new();
        assert!(build_spec(&tree, &StyleCache::new(), 42).is_none());
    }

    #[test]
    fn an_unknown_id_is_not_display_none() {
        let tree = VirtualTree::new();
        assert!(!is_display_none(&tree, &StyleCache::new(), 42));
    }

    #[rstest]
    #[case::display_none(&["none"], "", &[], true)]
    #[case::display_none_in_capitals(&["NONE"], "", &[], true)]
    #[case::hidden(&[], "", &[""], true)]
    #[case::hidden_with_display(&["flex"], "", &[""], false)]
    #[case::hidden_with_a_rule_display(&[], ".s { display: flex }", &[""], false)]
    #[case::hidden_until_found(&[], "", &["until-found"], false)]
    fn is_display_none_agrees_with_the_display_of_the_spec(
        #[case] display: &[&str],
        #[case] css: &str,
        #[case] hidden: &[&str],
        #[case] want: bool,
    ) {
        let mut f = Fixture::new();
        f.sheet(css);
        let id = classed(&mut f, "s");
        for value in display {
            set_style(&mut f.tree, id, "display", *value).unwrap();
        }
        for value in hidden {
            f.attr(id, "hidden", *value);
        }

        assert_eq!(is_display_none(&f.tree, &f.cache, id), want);
        assert_eq!(
            build_spec(&f.tree, &f.cache, id).unwrap().style.display == Some(DisplaySpec::None),
            want
        );
    }

    #[rstest]
    #[case::block_from_style_text("display: block", "", Some(DisplaySpec::Block))]
    #[case::flex_from_a_sheet("", ".a { display: flex }", Some(DisplaySpec::Flex))]
    #[case::grid_from_style_text("display: grid", "", Some(DisplaySpec::Grid))]
    #[case::none_from_a_sheet("", ".a { display: none }", Some(DisplaySpec::None))]
    #[case::no_display("width: 1px", ".a { width: 1px }", None)]
    fn computed_display_reads_the_display_of_the_computed_style(
        #[case] style_text: &str,
        #[case] css: &str,
        #[case] want: Option<DisplaySpec>,
    ) {
        let mut f = Fixture::new();
        f.sheet(css);
        let node = classed(&mut f, "a");
        set_style_text(&mut f.tree, node, style_text).unwrap();

        assert_eq!(computed_display(&f.tree, &f.cache, node), want);
    }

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

    #[test]
    fn computed_display_reads_nothing_for_an_inline_block() {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("div").unwrap();
        set_style(&mut tree, id, "display", "inline-block").unwrap();

        assert_eq!(computed_display(&tree, &StyleCache::new(), id), None);
    }

    #[rstest]
    #[case::style_element(HTML, "style", false)]
    #[case::template(HTML, "template", false)]
    #[case::html_head(HTML, "head", false)]
    #[case::div(HTML, "div", true)]
    #[case::svg_head(SVG, "head", true)]
    fn is_drawn_kind_is_false_for_elements_without_layout(
        #[case] namespace: &str,
        #[case] tag: &str,
        #[case] want: bool,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_element_ns(Some(namespace), None, tag).unwrap();

        assert_eq!(is_drawn_kind(tree.get(id).unwrap()), want);
    }

    #[rstest]
    #[case::comment("#comment", false)]
    #[case::text("#text", true)]
    fn is_drawn_kind_tells_a_comment_from_a_text_node(#[case] tag: &str, #[case] want: bool) {
        let mut tree = VirtualTree::new();
        let id = tree.create_node(tag).unwrap();

        assert_eq!(is_drawn_kind(tree.get(id).unwrap()), want);
    }

    #[test]
    fn non_text_tag_is_a_container() {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("div").unwrap();

        let spec = build_spec(&tree, &StyleCache::new(), id).unwrap();
        assert_eq!(spec.tag, ElementTag::Container);
    }

    #[rstest]
    #[case::plain(vec![], "", true, false)]
    #[case::placeholder(vec![("placeholder", "hi".into())], "hi", true, false)]
    #[case::placeholder_with_newline(vec![("placeholder", "a\nb".into())], "ab", true, false)]
    #[case::number_placeholder(vec![("placeholder", 3.0.into())], "", true, false)]
    #[case::readonly(vec![("readonly", true.into())], "", false, false)]
    #[case::disabled(vec![("disabled", true.into())], "", false, false)]
    #[case::password(vec![("type", "password".into())], "", true, true)]
    #[case::password_in_capitals(vec![("type", "PASSWORD".into())], "", true, true)]
    #[case::text(vec![("type", "text".into())], "", true, false)]
    fn an_input_spec_reads_its_attributes(
        #[case] attributes: Vec<(&str, AttributeValue)>,
        #[case] placeholder: &str,
        #[case] editable: bool,
        #[case] password: bool,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("input").unwrap();
        for (name, value) in attributes {
            tree.set_attribute(id, name, value).unwrap();
        }
        let want = ElementTag::TextControl {
            placeholder: placeholder.to_owned(),
            editable,
            password,
            size: None,
        };
        assert_eq!(build_spec(&tree, &StyleCache::new(), id).unwrap().tag, want);
    }

    #[rstest]
    #[case::plain(&[], "", true, (20, 2))]
    #[case::size(&[("cols", "40"), ("rows", "5")], "", true, (40, 5))]
    #[case::placeholder_keeps_line_breaks(&[("placeholder", "a\r\nb")], "a\nb", true, (20, 2))]
    #[case::readonly(&[("readonly", "")], "", false, (20, 2))]
    #[case::disabled(&[("disabled", "")], "", false, (20, 2))]
    fn a_textarea_spec_is_a_text_control_with_its_character_size(
        #[case] attributes: &[(&str, &str)],
        #[case] placeholder: &str,
        #[case] editable: bool,
        #[case] size: (u32, u32),
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("textarea").unwrap();
        for (name, value) in attributes {
            tree.set_attribute(id, *name, *value).unwrap();
        }
        let want = ElementTag::TextControl {
            placeholder: placeholder.to_owned(),
            editable,
            password: false,
            size: Some(size),
        };
        assert_eq!(build_spec(&tree, &StyleCache::new(), id).unwrap().tag, want);
    }

    #[test]
    fn a_textarea_spec_has_no_children() {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("textarea").unwrap();
        let child = tree.create_node("#text").unwrap();
        tree.append_child(id, child).unwrap();
        assert_eq!(
            build_spec(&tree, &StyleCache::new(), id).unwrap().children,
            []
        );
    }

    #[test]
    fn an_input_spec_has_no_children() {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("input").unwrap();
        let child = tree.create_node("div").unwrap();
        tree.append_child(id, child).unwrap();
        assert_eq!(
            build_spec(&tree, &StyleCache::new(), id).unwrap().children,
            []
        );
    }

    #[test]
    fn the_hidden_attribute_makes_the_spec_display_none_unless_display_is_set() {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("div").unwrap();
        let display = |tree: &VirtualTree| {
            build_spec(tree, &StyleCache::new(), id)
                .unwrap()
                .style
                .display
        };
        assert_eq!(display(&tree), None);
        for (value, want) in [
            ("", Some(DisplaySpec::None)),
            ("hidden", Some(DisplaySpec::None)),
            ("until-found", None),
            ("UNTIL-FOUND", None),
        ] {
            tree.set_attribute(id, "hidden", value).unwrap();
            assert_eq!(display(&tree), want, "{value:?}");
        }
        tree.set_attribute(id, "hidden", true).unwrap();
        assert_eq!(display(&tree), Some(DisplaySpec::None));
        set_style(&mut tree, id, "display", "flex").unwrap();
        assert_eq!(display(&tree), Some(DisplaySpec::Flex));
        remove_style(&mut tree, id, "display").unwrap();
        tree.remove_attribute(id, "hidden").unwrap();
        assert_eq!(display(&tree), None);
    }

    #[test]
    fn an_inert_node_and_its_subtree_are_inert() {
        let mut tree = VirtualTree::new();
        let [outer, inert, child, sibling] = ["div"; 4].map(|tag| tree.create_node(tag).unwrap());
        tree.append_child(outer, inert).unwrap();
        tree.append_child(inert, child).unwrap();
        tree.append_child(outer, sibling).unwrap();
        tree.set_attribute(inert, "inert", true).unwrap();
        let inerts = |root| {
            let spec = build_spec(&tree, &StyleCache::new(), root).unwrap();
            let mut seen = vec![(spec.id, spec.inert)];
            let mut stack = spec.children;
            while let Some(spec) = stack.pop() {
                seen.push((spec.id, spec.inert));
                stack.extend(spec.children);
            }
            seen.sort_unstable();
            seen
        };
        assert_eq!(
            inerts(outer),
            [
                (outer, false),
                (inert, true),
                (child, true),
                (sibling, false)
            ]
        );
        // A subtree built from the child alone still sees the inert ancestor.
        assert_eq!(inerts(child), [(child, true)]);
    }

    #[test]
    fn the_hidden_attribute_hides_a_node_with_an_empty_display_and_no_sheet() {
        let mut tree = VirtualTree::new();
        let node = tree.create_node("div").unwrap();
        set_style(&mut tree, node, "display", "").unwrap();
        tree.set_attribute(node, "hidden", true).unwrap();

        assert!(is_display_none(&tree, &StyleCache::new(), node));
    }

    #[test]
    fn the_hidden_attribute_hides_a_node_with_an_empty_display_and_no_matching_rule() {
        let mut f = Fixture::new();
        f.sheet(".b { width: 1px }");
        let node = classed(&mut f, "a");
        set_style(&mut f.tree, node, "display", "").unwrap();
        f.attr(node, "hidden", true);

        assert!(is_display_none(&f.tree, &f.cache, node));
    }

    #[test]
    fn a_style_element_builds_no_element() {
        let mut f = Fixture::new();
        let (style, _) = f.sheet(".a { width: 1px }");
        let other = classed(&mut f, "a");

        let spec = build_spec(&f.tree, &f.cache, f.root).unwrap();

        assert!(build_spec(&f.tree, &f.cache, style).is_none());
        assert_eq!(
            spec.children
                .iter()
                .map(|child| child.id)
                .collect::<Vec<_>>(),
            [other]
        );
    }

    #[test]
    fn a_comment_builds_no_element() {
        let mut f = Fixture::new();
        let comment = f.tree.create_node("#comment").unwrap();
        f.tree.append_child(f.root, comment).unwrap();

        assert!(build_spec(&f.tree, &f.cache, comment).is_none());
    }

    #[test]
    fn a_comment_leaves_no_child_in_its_parent() {
        let mut f = Fixture::new();
        let comment = f.tree.create_node("#comment").unwrap();
        f.tree.append_child(f.root, comment).unwrap();
        let other = classed(&mut f, "a");

        let spec = build_spec(&f.tree, &f.cache, f.root).unwrap();

        assert_eq!(
            spec.children
                .iter()
                .map(|child| child.id)
                .collect::<Vec<_>>(),
            [other]
        );
    }

    #[test]
    fn a_text_named_tag_is_a_generic_box() {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("text").unwrap();
        tree.set_attribute(id, "value", "hello").unwrap();

        let spec = build_spec(&tree, &StyleCache::new(), id).unwrap();
        assert_eq!(spec.tag, ElementTag::Container);
    }

    #[test]
    fn a_text_node_renders_its_data() {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("#text").unwrap();
        tree.set_data(id, "hello").unwrap();

        let spec = build_spec(&tree, &StyleCache::new(), id).unwrap();
        assert_eq!(spec.tag, ElementTag::Text("hello".into()));
    }

    #[test]
    fn a_text_node_without_data_renders_empty() {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("#text").unwrap();

        let spec = build_spec(&tree, &StyleCache::new(), id).unwrap();
        assert_eq!(spec.tag, ElementTag::Text("".into()));
    }

    #[test]
    fn children_are_built_in_append_order() {
        let mut tree = VirtualTree::new();
        let parent = tree.create_node("div").unwrap();
        let a = tree.create_node("div").unwrap();
        let b = tree.create_node("div").unwrap();
        tree.append_child(parent, a).unwrap();
        tree.append_child(parent, b).unwrap();

        let spec = build_spec(&tree, &StyleCache::new(), parent).unwrap();
        let child_ids: Vec<NodeId> = spec.children.iter().map(|c| c.id).collect();
        assert_eq!(child_ids, &[a, b]);
    }

    #[test]
    fn a_template_without_children_has_no_spec() {
        let mut tree = VirtualTree::new();
        let template = tree.create_node("template").unwrap();

        assert!(build_spec(&tree, &StyleCache::new(), template).is_none());
    }

    #[test]
    fn a_template_with_a_child_has_no_spec() {
        let mut tree = VirtualTree::new();
        let template = tree.create_node("template").unwrap();
        let child = tree.create_node("div").unwrap();
        tree.append_child(template, child).unwrap();

        assert!(build_spec(&tree, &StyleCache::new(), template).is_none());
    }

    #[test]
    fn an_svg_template_is_laid_out() {
        let mut tree = VirtualTree::new();
        let template = tree.create_element_ns(Some(SVG), None, "template").unwrap();

        assert!(build_spec(&tree, &StyleCache::new(), template).is_some());
    }

    #[test]
    fn an_svg_input_is_a_container() {
        let mut tree = VirtualTree::new();
        let input = tree.create_element_ns(Some(SVG), None, "input").unwrap();
        let child = tree.create_node("div").unwrap();
        tree.append_child(input, child).unwrap();

        let spec = build_spec(&tree, &StyleCache::new(), input).unwrap();
        assert!(matches!(spec.tag, ElementTag::Container));
        assert_eq!(spec.children.len(), 1);
    }

    #[test]
    fn an_html_head_with_display_block_has_no_spec() {
        let mut tree = VirtualTree::new();
        let [html, head, body] = ["html", "head", "body"].map(|tag| tree.create_node(tag).unwrap());
        tree.append_child(html, head).unwrap();
        tree.append_child(html, body).unwrap();
        set_style(&mut tree, head, "display", "block").unwrap();
        let cache = StyleCache::new();

        let spec = build_spec(&tree, &cache, html).unwrap();

        assert!(build_spec(&tree, &cache, head).is_none());
        assert_eq!(
            spec.children
                .iter()
                .map(|child| child.id)
                .collect::<Vec<_>>(),
            [body]
        );
    }

    #[test]
    fn an_svg_head_is_drawn_as_a_container() {
        let mut tree = VirtualTree::new();
        let head = tree.create_element_ns(Some(SVG), None, "head").unwrap();

        let spec = build_spec(&tree, &StyleCache::new(), head).unwrap();
        assert_eq!(spec.tag, ElementTag::Container);
    }

    #[rstest]
    #[case::html(HTML)]
    #[case::svg(SVG)]
    fn a_style_element_has_no_spec(#[case] namespace: &str) {
        let mut tree = VirtualTree::new();
        let style = tree
            .create_element_ns(Some(namespace), None, "style")
            .unwrap();

        assert!(build_spec(&tree, &StyleCache::new(), style).is_none());
    }

    #[test]
    fn the_declared_size_of_a_drawn_html_goes_to_the_window_alone() {
        let (mut tree, [html, _]) = html_and_body();
        set_style(&mut tree, html, "width", 300.0).unwrap();
        set_style(&mut tree, html, "height", 150.0).unwrap();
        let cache = StyleCache::new();

        let style = build_spec(&tree, &cache, html).unwrap().style;
        assert_eq!((style.width, style.height), (None, None));
        assert_eq!(
            crate::declared_window_size(&tree, &cache, html),
            (Some(300.0), Some(150.0))
        );
    }

    #[rstest]
    #[case::min_width("min_width")]
    #[case::min_height("min_height")]
    #[case::max_width("max_width")]
    #[case::max_height("max_height")]
    fn a_drawn_html_drops_its_min_and_max_size(#[case] key: &str) {
        let (mut tree, [html, _]) = html_and_body();
        set_style(&mut tree, html, key, 50.0).unwrap();

        let style = build_spec(&tree, &StyleCache::new(), html).unwrap().style;
        assert_eq!(
            [
                style.min_width,
                style.min_height,
                style.max_width,
                style.max_height
            ],
            [None; 4]
        );
    }
}
