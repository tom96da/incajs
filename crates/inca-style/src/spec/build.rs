// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The element spec of a node and its subtree: the kind of each element, its style, its
//! inertness and the hiding by the `hidden` attribute.

use std::sync::Arc;

use super::inherited::Inherited;
use super::parse::{AutoColorSpec, style_spec_from_props};
use super::range;
use super::scroll::apply_used_overflow;
use super::select::{self, SelectSpec};
use super::toggle::{self, CONTROL_PX, ToggleSpec};
use super::{
    AppearanceSpec, DisplaySpec, RANGE_HEIGHT_PX, RANGE_WIDTH_PX, RangeSpec, StyleSpec,
    VisibilitySpec,
};
use crate::MatchFocus;
use crate::StyleCache;
use inca_node::form::{InputKind, input_kind, is_read_only_control};
use inca_node::tree::{AttributeValue, NodeId, NodeKind, StyleMap, VirtualNode, VirtualTree};

/// What kind of element a [`VirtualNode`] maps to.
///
/// Six kinds exist, chosen by the node kind, the `"input"`, `"textarea"` and `"select"` tag names,
/// the `type` of an `input` and, for a checkbox or radio button `input`, its `appearance`.
///
/// Text is always its own node with a stable id, never a bare string child
/// of a container. Every rendered text run is addressable by [`NodeId`].
#[derive(Debug, Clone, PartialEq)]
pub enum ElementTag {
    /// Any element tag name other than `"input"`, `"textarea"` and `"select"`, and a checkbox or
    /// radio button `input` with `appearance: none`: a generic styled box.
    Container,
    /// A `"#text"` tag: its data. Its children are not rendered.
    Text(Arc<str>),
    /// A `"textarea"` tag, or an `"input"` of a `type` other than `checkbox`, `radio` and
    /// `range`: the text held per node, drawn over the box.
    /// `placeholder` is its `placeholder` attribute under the line-break rule of the control
    /// (missing or non-string → empty). `text` is whether the control takes typed text: a
    /// `textarea` or an `input` edited as text. `editable` is false when `text` is false or with a
    /// `readonly` or `disabled` attribute. `size` is `None` for an `input` and the `(cols, rows)`
    /// of a `textarea`. Its children are not rendered.
    TextControl {
        placeholder: String,
        editable: bool,
        text: bool,
        /// Whether the value is drawn as its mask.
        password: bool,
        size: Option<(u32, u32)>,
    },
    /// A checkbox or radio button `input` that draws its control. Its children are not rendered.
    Toggle(ToggleSpec),
    /// A `"select"` tag. Its children are not rendered.
    Select(SelectSpec),
    /// A range `input`. Its children are not rendered.
    Range(RangeSpec),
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
    build_spec_inner(tree, cache, root, Inherited::above(tree, cache, root)?)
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
    is_display_none_with(tree, cache, id, MatchFocus::Drawn)
}

/// [`is_display_none`] with `focus` for the focus pseudo-classes.
#[must_use]
pub fn is_display_none_with(
    tree: &VirtualTree,
    cache: &StyleCache,
    id: NodeId,
    focus: MatchFocus,
) -> bool {
    tree.get(id).is_some_and(|node| {
        let computed = cache.computed_style_with(tree, id, focus);
        style_spec_from_props(&computed).display == Some(DisplaySpec::None)
            || hidden_with(node, &computed)
    })
}

fn build_spec_inner(
    tree: &VirtualTree,
    cache: &StyleCache,
    root: NodeId,
    above: Inherited,
) -> Option<ElementSpec> {
    let node = tree.get(root)?;
    if !is_drawn_kind(node) {
        return None;
    }

    let computed = cache.computed_style(tree, root);
    let mut style = style_spec_from_props(&computed);
    apply_used_overflow(tree, cache, root, &mut style);
    if hidden_with(node, &computed) {
        style.display = Some(DisplaySpec::None);
    }
    let passed_down = Inherited {
        inert: above.inert || node.attributes().contains_key("inert"),
        visible: match style.visibility {
            Some(VisibilitySpec::Visible) => true,
            Some(VisibilitySpec::Hidden | VisibilitySpec::Collapse) => false,
            None => above.visible,
        },
        accent: match style.accent_color {
            Some(AutoColorSpec::Color(color)) => Some(color),
            Some(AutoColorSpec::Auto) => None,
            None => above.accent,
        },
    };

    let tag = match node.kind() {
        NodeKind::Text => ElementTag::Text(node.data().into()),
        _ => toggle::tag(tree, root, style.appearance, passed_down.accent)
            .or_else(|| {
                let native = style.appearance != Some(AppearanceSpec::None);
                range::tag(tree, root, native, passed_down.accent)
            })
            .or_else(|| select::tag(tree, cache, root, style.appearance))
            .unwrap_or_else(|| match node.text_control() {
                Some(line_breaks) => {
                    let attributes = node.attributes();
                    ElementTag::TextControl {
                        placeholder: attributes
                            .get("placeholder")
                            .and_then(AttributeValue::as_str)
                            .map_or_default(|text| line_breaks.value(text)),
                        editable: node.takes_text() && !is_read_only_control(tree, root),
                        text: node.takes_text(),
                        password: node.is_html("input") && input_kind(node) == InputKind::Password,
                        size: node.character_size(),
                    }
                }
                None => ElementTag::Container,
            }),
    };
    if let ElementTag::Select(select) = &tag
        && select.native
    {
        select::native_select_style(&mut style, select.disabled);
    }
    let native = match tag {
        ElementTag::Toggle(_) => Some((true, CONTROL_PX, CONTROL_PX)),
        ElementTag::Range(range) => Some((range.track, RANGE_WIDTH_PX, RANGE_HEIGHT_PX)),
        _ => None,
    };
    if let Some((decorated, width, height)) = native {
        let parent_display = node
            .parent()
            .and_then(|parent| computed_display(tree, cache, parent));
        if decorated {
            toggle::drop_decoration(&mut style);
        }
        toggle::native_size(&mut style, parent_display, width, height);
    }
    // A checkbox or radio button with `appearance: none` is a box that is still a text control.
    let children = if matches!(tag, ElementTag::Text(_) | ElementTag::Select(_))
        || node.text_control().is_some()
    {
        Vec::new()
    } else {
        node.children()
            .iter()
            .filter_map(|&child_id| build_spec_inner(tree, cache, child_id, passed_down))
            .collect()
    };

    Some(ElementSpec {
        id: root,
        tag,
        style,
        inert: passed_down.inert,
        visible: passed_down.visible,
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
    #[case::plain(vec![], "", true, true, false)]
    #[case::placeholder(vec![("placeholder", "hi".into())], "hi", true, true, false)]
    #[case::placeholder_with_newline(vec![("placeholder", "a\nb".into())], "ab", true, true, false)]
    #[case::number_placeholder(vec![("placeholder", 3.0.into())], "", true, true, false)]
    #[case::readonly(vec![("readonly", true.into())], "", false, true, false)]
    #[case::disabled(vec![("disabled", true.into())], "", false, true, false)]
    #[case::password(vec![("type", "password".into())], "", true, true, true)]
    #[case::password_in_capitals(vec![("type", "PASSWORD".into())], "", true, true, true)]
    #[case::text(vec![("type", "text".into())], "", true, true, false)]
    #[case::submit(vec![("type", "submit".into())], "", false, false, false)]
    #[case::readonly_submit(
        vec![("type", "submit".into()), ("readonly", true.into())],
        "",
        false,
        false,
        false
    )]
    fn an_input_spec_reads_its_attributes(
        #[case] attributes: Vec<(&str, AttributeValue)>,
        #[case] placeholder: &str,
        #[case] editable: bool,
        #[case] text: bool,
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
            text,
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
            text: true,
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
