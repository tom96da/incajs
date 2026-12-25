// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The kind of a node and the tag of each kind, the name, namespace and prefix of an element, and
//! creating nodes and elements with the ids they take. The tests of these sit in the same file.
use std::borrow::Cow;

use html5ever::{Namespace, ns};

use super::{NodeId, TreeError, VirtualNode, VirtualTree, parse_non_negative_saturating};
use crate::form::{InputKind, input_kind};
use crate::input_text::LineBreaks;

/// The tag of a comment.
pub(crate) const COMMENT_TAG: &str = "#comment";

/// The tag of a text content node.
pub const TEXT_TAG: &str = "#text";

/// The tag of the document: the top of the tree, which holds at most one element and any number of
/// comments.
pub(crate) const DOCUMENT_TAG: &str = "#document";

/// The tag of a fragment: a node that holds children, has no parent and is never connected.
pub const FRAGMENT_TAG: &str = "#fragment";

/// The width in characters of a `textarea` with no usable `cols`.
pub const TEXTAREA_DEFAULT_COLS: u32 = 20;

/// The height in lines of a `textarea` with no usable `rows`.
pub const TEXTAREA_DEFAULT_ROWS: u32 = 2;

/// The kind of a node, set when the node is allocated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// An element, whose tag does not start with `#`.
    Element,
    /// A text node, tagged `#text`.
    Text,
    /// A comment, tagged `#comment`.
    Comment,
    /// A document, tagged `#document`.
    Document,
    /// A fragment, tagged `#fragment`.
    Fragment,
}

impl NodeKind {
    /// The kind a node with the tag `tag` has. `None` for a tag that starts with `#` and names no
    /// kind.
    #[must_use]
    pub fn of_tag(tag: &str) -> Option<Self> {
        match tag {
            TEXT_TAG => Some(Self::Text),
            COMMENT_TAG => Some(Self::Comment),
            DOCUMENT_TAG => Some(Self::Document),
            FRAGMENT_TAG => Some(Self::Fragment),
            _ if tag.starts_with('#') => None,
            _ => Some(Self::Element),
        }
    }
}

impl VirtualNode {
    /// The kind of the node.
    #[must_use]
    pub fn kind(&self) -> NodeKind {
        self.kind
    }

    /// Whether the node is an element.
    #[must_use]
    pub fn is_element(&self) -> bool {
        self.kind == NodeKind::Element
    }

    /// Whether the node is a text node or a comment.
    #[must_use]
    pub fn is_character_data(&self) -> bool {
        matches!(self.kind, NodeKind::Text | NodeKind::Comment)
    }

    /// Whether the node is a document: the declared one or a copy of it.
    #[must_use]
    pub fn is_document(&self) -> bool {
        self.kind == NodeKind::Document
    }

    /// Whether the node is an HTML `template` element.
    #[must_use]
    pub fn is_template(&self) -> bool {
        self.is_html("template")
    }

    /// Whether the node is a `style` element of the HTML or the SVG namespace.
    #[must_use]
    pub fn is_style(&self) -> bool {
        self.is_html("style") || self.is_svg("style")
    }

    /// What the node does with line breaks when it is a text control: `Strip` for an HTML `input`,
    /// `Keep` for an HTML `textarea`, `None` for any other node.
    #[must_use]
    pub fn text_control(&self) -> Option<LineBreaks> {
        if self.is_html("input") {
            Some(LineBreaks::Strip)
        } else if self.is_html("textarea") {
            Some(LineBreaks::Keep)
        } else {
            None
        }
    }

    /// Whether a user types into the node: an HTML `textarea`, or an HTML `input` of a state that
    /// takes keyboard input.
    #[must_use]
    pub fn takes_text(&self) -> bool {
        self.is_html("textarea")
            || (self.is_html("input") && input_kind(self).takes_keyboard_input())
    }

    /// Whether a value is set into the node as a whole: [`Self::takes_text`], or a Range `input`.
    #[must_use]
    pub fn takes_value(&self) -> bool {
        self.takes_text() || (self.is_html("input") && input_kind(self) == InputKind::Range)
    }

    /// Whether the node is interactive content.
    #[must_use]
    pub fn is_interactive_content(&self) -> bool {
        let has = |name| self.attributes().contains_key(name);
        [
            "button", "details", "embed", "iframe", "label", "select", "textarea",
        ]
        .into_iter()
        .any(|name| self.is_html(name))
            || (self.is_html("a") && has("href"))
            || ((self.is_html("audio") || self.is_html("video")) && has("controls"))
            || (self.is_html("img") && has("usemap"))
            || (self.is_html("input") && input_kind(self) != InputKind::Hidden)
    }

    /// The `(cols, rows)` of an HTML `textarea`, where a missing, unparsable or zero attribute
    /// gives 20 and 2. `None` for any other node.
    #[must_use]
    pub fn character_size(&self) -> Option<(u32, u32)> {
        if !self.is_html("textarea") {
            return None;
        }
        let count = |name, fallback| {
            self.attributes()
                .get(name)
                .and_then(|value| parse_non_negative_saturating(&value.text()))
                .filter(|&count| count > 0)
                .unwrap_or(fallback)
        };
        Some((
            count("cols", TEXTAREA_DEFAULT_COLS),
            count("rows", TEXTAREA_DEFAULT_ROWS),
        ))
    }

    /// Whether the node is a link: an HTML `a` with `href`, or an SVG `a` with `href` or
    /// `xlink:href`.
    #[must_use]
    pub fn is_link(&self) -> bool {
        let has = |name| self.attributes().contains_key(name);
        (self.is_html("a") && has("href"))
            || (self.is_svg("a") && (has("href") || has("xlink:href")))
    }

    /// The namespace of the element, `None` for a node that has none.
    #[must_use]
    pub fn namespace_uri(&self) -> Option<&str> {
        self.namespace.as_deref()
    }

    /// The prefix of the element name, `None` for a name without one.
    #[must_use]
    pub fn prefix(&self) -> Option<&str> {
        self.prefix.as_deref()
    }

    /// Whether the node is an element of the HTML namespace.
    #[must_use]
    pub fn in_html_namespace(&self) -> bool {
        self.namespace == Some(ns!(html))
    }

    /// Whether the node is an element of the HTML namespace named `local_name`.
    #[must_use]
    pub fn is_html(&self, local_name: &str) -> bool {
        self.in_html_namespace() && self.local_name == local_name
    }

    /// Whether the node is an element of the SVG namespace named `local_name`.
    #[must_use]
    pub fn is_svg(&self, local_name: &str) -> bool {
        self.namespace == Some(ns!(svg)) && self.local_name == local_name
    }

    /// Whether the node is an element of the `MathML` namespace named `local_name`.
    #[must_use]
    pub fn is_mathml(&self, local_name: &str) -> bool {
        self.namespace == Some(ns!(mathml)) && self.local_name == local_name
    }

    /// The name with its prefix: `prefix:local`, or the local name alone.
    #[must_use]
    pub fn qualified_name(&self) -> Cow<'_, str> {
        match &self.prefix {
            Some(prefix) => Cow::Owned(format!("{prefix}:{}", self.local_name)),
            None => Cow::Borrowed(&self.local_name),
        }
    }

    /// The qualified name, in ASCII upper case for an element of the HTML namespace.
    #[must_use]
    pub fn tag_name(&self) -> Cow<'_, str> {
        let name = self.qualified_name();
        if self.in_html_namespace() {
            Cow::Owned(name.to_ascii_uppercase())
        } else {
            name
        }
    }

    /// The key an attribute called `name` has on this node: ASCII lower case for an element of
    /// the HTML namespace, `name` as given for any other node.
    #[must_use]
    pub fn attribute_key<'a>(&self, name: &'a str) -> Cow<'a, str> {
        if self.in_html_namespace() && name.bytes().any(|b| b.is_ascii_uppercase()) {
            Cow::Owned(name.to_ascii_lowercase())
        } else {
            Cow::Borrowed(name)
        }
    }
}

impl VirtualTree {
    /// Allocates a new node and returns its id. Ids are assigned
    /// sequentially starting at 0 and are never reused, even after the node
    /// they named is destroyed, so a stale id never names another node.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::UnknownTag`] for a tag that starts with `#` and names no kind of node,
    /// and [`TreeError::IdsExhausted`] once `u32::MAX` nodes have been
    /// created over the tree's lifetime. A template takes two ids, its own and its content's,
    /// and fails without creating either when fewer are left.
    pub fn create_node(&mut self, local_name: impl Into<String>) -> Result<NodeId, TreeError> {
        let local_name = local_name.into();
        match NodeKind::of_tag(&local_name).ok_or(TreeError::UnknownTag)? {
            NodeKind::Element => self.create_element(Some(ns!(html)), None, local_name),
            kind => self.allocate(kind, local_name, None, None),
        }
    }

    /// Makes the next id `next`, so a test reaches the end of the id space.
    #[cfg(test)]
    pub(crate) fn set_next_id(&mut self, next: NodeId) {
        self.next_id = next;
    }

    /// The id the next node gets, so a test compares two trees by their id space.
    #[cfg(test)]
    pub(crate) fn peek_next_id(&self) -> NodeId {
        self.next_id
    }

    pub(super) fn allocate(
        &mut self,
        kind: NodeKind,
        local_name: String,
        namespace: Option<Namespace>,
        prefix: Option<String>,
    ) -> Result<NodeId, TreeError> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(TreeError::IdsExhausted)?;
        self.nodes.insert(
            id,
            VirtualNode::new(id, kind, local_name, namespace, prefix),
        );
        self.orphans.insert(id);
        Ok(id)
    }

    /// Allocates an element of `namespace` named `local_name` under `prefix`. An empty or absent
    /// namespace leaves the element without one. Only an element of the HTML namespace named
    /// `template` owns a content fragment.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::IdsExhausted`] as [`create_node`](Self::create_node) does.
    pub fn create_element_ns(
        &mut self,
        namespace: Option<&str>,
        prefix: Option<&str>,
        local_name: impl Into<String>,
    ) -> Result<NodeId, TreeError> {
        let namespace = namespace
            .filter(|text| !text.is_empty())
            .map(Namespace::from);
        self.create_element(namespace, prefix.map(str::to_owned), local_name.into())
    }

    pub(super) fn create_element(
        &mut self,
        namespace: Option<Namespace>,
        prefix: Option<String>,
        local_name: String,
    ) -> Result<NodeId, TreeError> {
        if namespace == Some(ns!(html)) && local_name == "template" {
            return self.create_template(local_name, prefix);
        }
        self.allocate(NodeKind::Element, local_name, namespace, prefix)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::{HTML, MATHML, SVG, node};
    use rstest::rstest;

    #[rstest]
    #[case::html(Some(HTML), None, "div", "div", "DIV")]
    #[case::svg(Some(SVG), None, "foreignObject", "foreignObject", "foreignObject")]
    #[case::prefixed_html(Some(HTML), Some("x"), "Y", "x:Y", "X:Y")]
    fn names_of_an_element_follow_its_namespace_and_prefix(
        #[case] namespace: Option<&str>,
        #[case] prefix: Option<&str>,
        #[case] local_name: &str,
        #[case] qualified: &str,
        #[case] dom: &str,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree
            .create_element_ns(namespace, prefix, local_name)
            .unwrap();

        let created = tree.get(id).unwrap();
        assert_eq!(created.qualified_name(), qualified);
        assert_eq!(created.tag_name(), dom);
    }

    #[rstest]
    #[case::html(Some(HTML), true)]
    #[case::svg(Some(SVG), false)]
    fn in_html_namespace_is_true_for_the_html_namespace_only(
        #[case] namespace: Option<&str>,
        #[case] expected: bool,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_element_ns(namespace, None, "a").unwrap();

        assert_eq!(tree.get(id).unwrap().in_html_namespace(), expected);
    }

    #[rstest]
    #[case::element("div", true)]
    #[case::text("#text", false)]
    fn is_element_is_true_for_an_element_only(#[case] tag: &str, #[case] expected: bool) {
        let mut tree = VirtualTree::new();
        let id = node(&mut tree, tag);

        assert_eq!(tree.get(id).unwrap().is_element(), expected);
    }

    #[rstest]
    #[case::element("div", Some(NodeKind::Element))]
    #[case::text("#text", Some(NodeKind::Text))]
    #[case::comment("#comment", Some(NodeKind::Comment))]
    #[case::document("#document", Some(NodeKind::Document))]
    #[case::fragment("#fragment", Some(NodeKind::Fragment))]
    #[case::unknown("#other", None)]
    fn a_tag_maps_to_its_kind(#[case] tag: &str, #[case] expected: Option<NodeKind>) {
        assert_eq!(NodeKind::of_tag(tag), expected);
    }

    #[rstest]
    #[case::element("div", NodeKind::Element)]
    #[case::text("#text", NodeKind::Text)]
    fn create_node_gives_the_node_the_kind_of_its_tag(
        #[case] tag: &str,
        #[case] expected: NodeKind,
    ) {
        let mut tree = VirtualTree::new();
        let id = node(&mut tree, tag);

        assert_eq!(tree.get(id).unwrap().kind(), expected);
    }

    #[rstest]
    #[case::element("div", false)]
    #[case::text("#text", true)]
    #[case::comment("#comment", true)]
    fn is_character_data_is_true_for_text_and_comment(#[case] tag: &str, #[case] expected: bool) {
        let mut tree = VirtualTree::new();
        let id = node(&mut tree, tag);

        assert_eq!(tree.get(id).unwrap().is_character_data(), expected);
    }

    #[rstest]
    #[case::document("#document", true)]
    #[case::element("div", false)]
    fn is_document_is_true_for_a_document_tag_only(#[case] tag: &str, #[case] expected: bool) {
        let mut tree = VirtualTree::new();
        let id = node(&mut tree, tag);

        assert_eq!(tree.get(id).unwrap().is_document(), expected);
    }

    #[rstest]
    #[case::html_exact(Some(HTML), "div", "div", true)]
    #[case::html_other_name(Some(HTML), "div", "span", false)]
    #[case::html_other_case(Some(HTML), "DIV", "div", false)]
    #[case::svg(Some(SVG), "input", "input", false)]
    fn is_html_needs_the_html_namespace_and_the_exact_name(
        #[case] namespace: Option<&str>,
        #[case] local_name: &str,
        #[case] asked: &str,
        #[case] expected: bool,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_element_ns(namespace, None, local_name).unwrap();

        assert_eq!(tree.get(id).unwrap().is_html(asked), expected);
    }

    #[rstest]
    #[case::html(Some(HTML), "style", true)]
    #[case::html_other_case(Some(HTML), "STYLE", false)]
    #[case::svg(Some(SVG), "style", true)]
    #[case::other_namespace(Some("urn:x"), "style", false)]
    #[case::html_other_name(Some(HTML), "div", false)]
    fn is_style_needs_the_exact_name_in_the_html_or_svg_namespace(
        #[case] namespace: Option<&str>,
        #[case] local_name: &str,
        #[case] expected: bool,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_element_ns(namespace, None, local_name).unwrap();

        assert_eq!(tree.get(id).unwrap().is_style(), expected);
    }

    #[rstest]
    #[case::html_a_href(Some(HTML), "a", &["href"], true)]
    #[case::html_a_bare(Some(HTML), "a", &[], false)]
    #[case::svg_a_href(Some(SVG), "a", &["href"], true)]
    #[case::svg_a_xlink_href(Some(SVG), "a", &["xlink:href"], true)]
    #[case::svg_a_bare(Some(SVG), "a", &[], false)]
    #[case::mathml_a_href(Some(MATHML), "a", &["href"], false)]
    #[case::html_div(Some(HTML), "div", &[], false)]
    fn a_link_follows_the_kind_and_href(
        #[case] namespace: Option<&str>,
        #[case] local_name: &str,
        #[case] attributes: &[&str],
        #[case] link: bool,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_element_ns(namespace, None, local_name).unwrap();
        for attribute in attributes {
            tree.set_attribute(id, *attribute, "u").unwrap();
        }

        assert_eq!(tree.get(id).unwrap().is_link(), link);
    }

    #[rstest]
    #[case::html(Some(HTML), "viewBox", "viewbox")]
    #[case::svg(Some(SVG), "viewBox", "viewBox")]
    fn attribute_key_lowers_the_name_for_an_html_element_only(
        #[case] namespace: Option<&str>,
        #[case] name: &str,
        #[case] expected: &str,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_element_ns(namespace, None, "e").unwrap();

        assert_eq!(tree.get(id).unwrap().attribute_key(name), expected);
    }

    #[rstest]
    #[case::style("STYLE")]
    #[case::template("TEMPLATE")]
    fn an_html_style_or_template_in_capitals_is_an_ordinary_element(#[case] name: &str) {
        let mut tree = VirtualTree::new();
        let id = tree.create_element_ns(Some(HTML), None, name).unwrap();

        let element = tree.get(id).unwrap();
        assert!(!element.is_style());
        assert!(!element.is_template());
        assert_eq!(tree.template_content(id), None);
        let parsed = tree.parse_html(Some(id), "<b>x</b>").unwrap();
        let tags: Vec<&str> = parsed.nodes.iter().map(|node| node.tag.as_str()).collect();
        assert_eq!(tags, ["b", "#text"]);
    }

    #[rstest]
    #[case::unknown("#other")]
    fn create_node_refuses_a_hash_tag_that_names_no_kind(#[case] tag: &str) {
        let mut tree = VirtualTree::new();

        assert_eq!(tree.create_node(tag), Err(TreeError::UnknownTag));
        assert_eq!(tree.nodes.len(), 0);
        assert_eq!(tree.create_node("div"), Ok(0));
    }

    #[test]
    fn create_node_fails_once_the_id_space_is_used_up() {
        let mut tree = VirtualTree::new();
        tree.next_id = NodeId::MAX - 1;

        let last = tree.create_node("div").unwrap();
        assert_eq!(last, NodeId::MAX - 1);
        assert_eq!(tree.create_node("div"), Err(TreeError::IdsExhausted));
        assert_eq!(tree.create_node("div"), Err(TreeError::IdsExhausted));
        assert_eq!(tree.nodes.len(), 1);
        assert!(tree.get(last).is_some());
    }

    #[test]
    fn a_fresh_node_has_no_parent() {
        let mut tree = VirtualTree::new();
        let node = tree.create_node("div").unwrap();

        assert_eq!(tree.get(node).unwrap().parent(), None);
    }

    #[test]
    fn destroyed_ids_are_not_handed_out_again() {
        let mut tree = VirtualTree::new();
        let first = tree.create_node("div").unwrap();
        tree.destroy_node(first);

        assert_ne!(
            tree.create_node("div").unwrap(),
            first,
            "a stale id never names another node"
        );
    }

    #[rstest]
    #[case::element("div", Some(HTML))]
    #[case::text("#text", None)]
    fn create_node_sets_the_namespace_of_an_element_only(
        #[case] tag: &str,
        #[case] namespace: Option<&str>,
    ) {
        let mut tree = VirtualTree::new();
        let id = node(&mut tree, tag);

        let created = tree.get(id).unwrap();
        assert_eq!(created.namespace_uri(), namespace);
        assert_eq!(created.prefix(), None);
    }

    #[test]
    fn create_element_ns_stores_the_namespace() {
        let mut tree = VirtualTree::new();

        let id = tree.create_element_ns(Some(SVG), None, "svg").unwrap();

        let created = tree.get(id).unwrap();
        assert_eq!(created.namespace_uri(), Some(SVG));
    }

    #[rstest]
    #[case::none(None)]
    #[case::empty(Some(""))]
    fn create_element_ns_without_a_namespace_has_none(#[case] namespace: Option<&str>) {
        let mut tree = VirtualTree::new();

        let id = tree.create_element_ns(namespace, None, "a").unwrap();

        assert_eq!(tree.get(id).unwrap().namespace_uri(), None);
    }

    #[rstest]
    #[case::html_input(Some(HTML), "input", Some(LineBreaks::Strip))]
    #[case::html_textarea(Some(HTML), "textarea", Some(LineBreaks::Keep))]
    #[case::html_div(Some(HTML), "div", None)]
    fn text_control_names_the_line_break_rule_of_an_input_or_textarea(
        #[case] namespace: Option<&str>,
        #[case] local_name: &str,
        #[case] expected: Option<LineBreaks>,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_element_ns(namespace, None, local_name).unwrap();

        assert_eq!(tree.get(id).unwrap().text_control(), expected);
    }

    #[rstest]
    #[case::textarea("textarea", &[], true)]
    #[case::text_input("input", &[], true)]
    #[case::number_input("input", &[("type", "number")], true)]
    #[case::date_input("input", &[("type", "date")], true)]
    #[case::submit_input("input", &[("type", "submit")], false)]
    #[case::checkbox("input", &[("type", "checkbox")], false)]
    #[case::range_input("input", &[("type", "range")], false)]
    #[case::color_input("input", &[("type", "color")], false)]
    #[case::hidden_input("input", &[("type", "hidden")], false)]
    #[case::div("div", &[], false)]
    fn takes_text_holds_for_a_textarea_and_a_keyboard_input(
        #[case] local_name: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] expected: bool,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_node(local_name).unwrap();
        for (name, value) in attributes {
            tree.set_attribute(id, *name, *value).unwrap();
        }

        assert_eq!(tree.get(id).unwrap().takes_text(), expected);
    }

    #[rstest]
    #[case::number_input("input", &[("type", "number")], true)]
    #[case::range_input("input", &[("type", "range")], true)]
    #[case::checkbox_input("input", &[("type", "checkbox")], false)]
    fn takes_value_adds_the_range_state_to_takes_text(
        #[case] local_name: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] expected: bool,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_node(local_name).unwrap();
        for (name, value) in attributes {
            tree.set_attribute(id, *name, *value).unwrap();
        }

        assert_eq!(tree.get(id).unwrap().takes_value(), expected);
    }

    #[rstest]
    #[case::a_with_href("a", &["href"], true)]
    #[case::a_bare("a", &[], false)]
    #[case::audio_with_controls("audio", &["controls"], true)]
    #[case::audio_bare("audio", &[], false)]
    #[case::video_with_controls("video", &["controls"], true)]
    #[case::video_bare("video", &[], false)]
    #[case::button("button", &[], true)]
    #[case::details("details", &[], true)]
    #[case::embed("embed", &[], true)]
    #[case::iframe("iframe", &[], true)]
    #[case::img_with_usemap("img", &["usemap"], true)]
    #[case::img_bare("img", &[], false)]
    #[case::input("input", &[], true)]
    #[case::label("label", &[], true)]
    #[case::select("select", &[], true)]
    #[case::textarea("textarea", &[], true)]
    #[case::div("div", &[], false)]
    fn interactive_content_follows_the_element_and_its_attributes(
        #[case] local_name: &str,
        #[case] attributes: &[&str],
        #[case] expected: bool,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_node(local_name).unwrap();
        for name in attributes {
            tree.set_attribute(id, *name, "u").unwrap();
        }

        assert_eq!(tree.get(id).unwrap().is_interactive_content(), expected);
    }

    #[test]
    fn a_hidden_input_is_not_interactive_content() {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("input").unwrap();
        tree.set_attribute(id, "type", "hidden").unwrap();

        assert!(!tree.get(id).unwrap().is_interactive_content());
    }

    #[rstest]
    #[case::missing("textarea", &[], Some((20, 2)))]
    #[case::valid("textarea", &[("cols", "40"), ("rows", "5")], Some((40, 5)))]
    #[case::zero("textarea", &[("cols", "0"), ("rows", "0")], Some((20, 2)))]
    #[case::not_a_number("textarea", &[("cols", "abc"), ("rows", "abc")], Some((20, 2)))]
    #[case::div("div", &[("cols", "40"), ("rows", "5")], None)]
    fn character_size_reads_cols_and_rows_of_a_textarea(
        #[case] local_name: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] expected: Option<(u32, u32)>,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_node(local_name).unwrap();
        for (name, value) in attributes {
            tree.set_attribute(id, *name, *value).unwrap();
        }

        assert_eq!(tree.get(id).unwrap().character_size(), expected);
    }
}
