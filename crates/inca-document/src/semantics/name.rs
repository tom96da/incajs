// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The accessible name of an element: the text alternative computation of accname, with the
//! element rules of HTML-AAM in `host_label`.

use std::collections::HashSet;
use std::iter::successors;

use inca_node::tree::{DisplaySpec, NodeId, NodeKind, VirtualNode};
use inca_style::computed_display;

use super::AriaReferences;
use super::hidden::Exclusion;
use super::implicit_role::Named;
use super::roles::{NameFrom, Role};
use crate::DocumentState;

impl DocumentState {
    /// The accessible name of `node`, computed as its [`role`](Self::role) by accname with the
    /// element rules of HTML-AAM. `""` for no name, a [hidden](Self::is_hidden) node, a node that
    /// is not an element and an unknown id.
    #[must_use]
    pub fn accessible_name(&self, node: NodeId) -> String {
        // The check stays out of `name_as`, so an invisible element keeps a role that needs a name.
        if !self.tree.get(node).is_some_and(VirtualNode::is_element) || self.is_hidden(node) {
            return String::new();
        }
        self.name_and_source(node, self.role(node)).0
    }

    /// The accessible name of `node` when its role is `role`.
    pub(crate) fn name_as(&self, node: NodeId, role: Role) -> String {
        self.name_and_source(node, Some(role)).0
    }

    /// The accessible name of `node` with the role `role` or none, with the step that gave it.
    /// `Source::Other` for a name that is `""` because the role prohibits one or the node is
    /// skipped.
    pub(super) fn name_and_source(&self, node: NodeId, role: Option<Role>) -> (String, Source) {
        if role.is_some_and(|role| role.name_from() == NameFrom::Prohibited) {
            return (String::new(), Source::Other);
        }
        let mut walk = Walk::new(self, node);
        if walk.skips(node, Context::default()) {
            return (String::new(), Source::Other);
        }
        let part = walk.compute(node, Context::default(), role);
        let text = flatten(&part.text);
        if matches!(part.source, Source::Content | Source::Alternative) {
            (text.trim_matches(' ').to_owned(), part.source)
        } else {
            (text, part.source)
        }
    }

    /// Whether `node` has a name from `aria-labelledby` or `aria-label`.
    pub(crate) fn has_author_name(&self, node: NodeId) -> bool {
        Walk::new(self, node)
            .referenced(node, "aria-labelledby", Context::default())
            .is_some()
            || self.tree.get(node).and_then(aria_label).is_some()
    }
}

/// One computation of a name, with its root and the nodes consulted so far.
pub(super) struct Walk<'a> {
    pub(super) state: &'a DocumentState,
    pub(super) root: NodeId,
    pub(super) focused: Option<NodeId>,
    consulted: HashSet<NodeId>,
    /// The nodes below the root that give nothing, with all below them, however the walk reaches
    /// them.
    pub(super) omitted: Option<&'a HashSet<NodeId>>,
}

/// Where the current node was reached from.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Context {
    /// Inside an `aria-labelledby` traversal, whether its directly referenced node is hidden.
    pub(super) labelledby: Option<bool>,
    /// Inside a `label` traversal, whether its `label` is hidden.
    pub(super) label: Option<bool>,
    /// The labeled control of the `label` traversal, which gives `""` when reached.
    pub(super) control: Option<NodeId>,
    /// Whether the current node is referenced by `aria-labelledby`.
    pub(super) referenced: bool,
    /// Whether the current node was reached by name from content.
    pub(super) in_content: bool,
    /// Whether the current node is a descendant of a native text alternative element.
    pub(super) in_alternative: bool,
}

/// The step that gave a result, as far as the join and the trim of the result read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    /// An embedded control.
    Control,
    /// The labeled control that its own `label` traversal leaves out.
    LeftOut,
    /// The `legend`, `caption` or `summary` that names its element.
    Alternative,
    /// The content of the node.
    Content,
    /// The `title` attribute.
    Title,
    /// The `value` attribute of a button-like `input`.
    Value,
    /// Any other step.
    Other,
}

/// The result of a node.
#[derive(Debug)]
pub(super) struct Part {
    pub(super) text: String,
    pub(super) source: Source,
}

impl Part {
    pub(super) fn new(text: impl Into<String>, source: Source) -> Self {
        Self {
            text: text.into(),
            source,
        }
    }

    fn empty() -> Self {
        Self::new("", Source::Other)
    }

    /// `None` for an empty result, so the next step runs.
    pub(super) fn non_empty(self) -> Option<Self> {
        (!self.text.is_empty()).then_some(self)
    }
}

impl<'a> Walk<'a> {
    pub(super) fn new(state: &'a DocumentState, root: NodeId) -> Self {
        Self {
            state,
            root,
            focused: state.focus.active_node(&state.tree, &state.style),
            consulted: HashSet::new(),
            omitted: None,
        }
    }

    /// The result of `id` reached by a reference or by content. An excluded node, a node consulted
    /// before and the labeled control of the `label` traversal give `""`. An invisible node gives
    /// the results of its children alone.
    pub(super) fn reach(&mut self, id: NodeId, cx: Context) -> Part {
        if cx.control == Some(id) {
            return Part::new("", Source::LeftOut);
        }
        if self.omits(id) {
            return Part::empty();
        }
        // A skipped node stays unconsulted, and so does an invisible one that only its children
        // are read for, so a later reference can still read the node itself.
        let exclusion = self.exclusion(id, cx);
        if exclusion == Exclusion::Excluded {
            return Part::empty();
        }
        if exclusion == Exclusion::Invisible {
            if self.consulted.contains(&id) {
                return Part::empty();
            }
            return self.content(id, cx, false);
        }
        if !self.consulted.insert(id) {
            return Part::empty();
        }
        self.compute(id, cx, None)
    }

    /// Whether `id` is omitted, or an element between it and the root is. A node outside the root
    /// is not.
    pub(super) fn omits(&self, id: NodeId) -> bool {
        let Some(omitted) = self.omitted else {
            return false;
        };
        let mut found = false;
        for id in successors(Some(id), |&id| self.state.accessibility_parent(id)) {
            if id == self.root {
                return found;
            }
            found |= omitted.contains(&id);
        }
        false
    }

    /// How the walk treats `id`. A hidden node is kept inside the traversal of a hidden
    /// `aria-labelledby` reference or a hidden `label`.
    fn exclusion(&self, id: NodeId, cx: Context) -> Exclusion {
        if cx.labelledby == Some(true) || cx.label == Some(true) {
            Exclusion::Included
        } else {
            self.state.exclusion_for(id, self.focused)
        }
    }

    /// Whether the walk leaves out `id` with its subtree.
    fn skips(&self, id: NodeId, cx: Context) -> bool {
        self.exclusion(id, cx) == Exclusion::Excluded
    }

    /// Whether the walk leaves out what `id` itself adds to a name.
    fn left_out(&self, id: NodeId, cx: Context) -> bool {
        self.exclusion(id, cx) != Exclusion::Included
    }

    /// The text alternative of `id` that the walk does not skip, with `role` given for the root.
    pub(super) fn compute(&mut self, id: NodeId, cx: Context, role: Option<Role>) -> Part {
        let state = self.state;
        let node = match state.tree.get(id) {
            Some(node) if node.kind() == NodeKind::Text => {
                return Part::new(node.data(), Source::Other);
            }
            Some(node) if node.kind() == NodeKind::Element => node,
            _ => return Part::empty(),
        };
        let (role, presentational) = match role {
            Some(role) => (Some(role), false),
            None => state
                .resolve(id, Named::Without)
                .map_or((None, false), |resolved| {
                    (Some(resolved.role), resolved.is_presentational())
                }),
        };
        self.referenced(id, "aria-labelledby", cx)
            .map(|text| Part::new(text, Source::Other))
            .or_else(|| self.embedded_control(id, node, role, cx))
            .or_else(|| aria_label(node).map(|text| Part::new(text, Source::Other)))
            .or_else(|| {
                if presentational {
                    None
                } else {
                    self.host_label(id, node, cx)
                }
            })
            .or_else(|| {
                let alternative = is_text_alternative(state, id, node);
                let by_role = role.is_some_and(|role| role.name_from() == NameFrom::Contents)
                    && !node.is_html("tr");
                let recursive = cx.in_content && !state.accessibility_children(id).is_empty();
                (by_role || cx.referenced || alternative || cx.in_alternative || recursive)
                    .then(|| self.content(id, cx, alternative))
                    .and_then(Part::non_empty)
            })
            .or_else(|| self.tooltip(id, node, cx))
            .unwrap_or_else(Part::empty)
    }

    /// The text alternatives of the elements the id-reference `attribute` of `id` refers to,
    /// joined with a space, outside an `aria-labelledby` traversal. `None` when they give nothing.
    pub(super) fn referenced(
        &mut self,
        id: NodeId,
        attribute: &str,
        cx: Context,
    ) -> Option<String> {
        if cx.labelledby.is_some() {
            return None;
        }
        let references = self.state.tree.aria_elements(id, attribute)?;
        let names: Vec<String> = references
            .into_iter()
            .map(|reference| {
                let hidden = self.state.hidden_for(reference, self.focused);
                let cx = Context {
                    labelledby: Some(hidden),
                    referenced: true,
                    in_content: false,
                    in_alternative: false,
                    ..cx
                };
                self.reach(reference, cx).text
            })
            .filter(|name| !name.is_empty())
            .collect();
        (!names.is_empty()).then(|| names.join(" "))
    }

    /// The results of the accessibility children of `id`, in order. A child that is set apart,
    /// by its `display`, as an `img` that the walk includes or as an embedded control, puts a
    /// space between the results on either side of it.
    pub(super) fn content(&mut self, id: NodeId, cx: Context, alternative: bool) -> Part {
        let state = self.state;
        let cx = Context {
            referenced: false,
            in_content: true,
            in_alternative: cx.in_alternative || alternative,
            ..cx
        };
        let children = state.accessibility_children(id);
        let mut text = String::new();
        let mut gap = false;
        for child in children {
            let part = self.reach(child, cx);
            // Named::Compute would start a walk inside this one, so the part stands for the name.
            let included_img = || {
                state
                    .tree
                    .get(child)
                    .is_some_and(|node| node.is_html("img"))
                    && !self.left_out(child, cx)
                    && state
                        .resolve(child, Named::Without)
                        .is_some_and(|resolved| {
                            resolved.role != Role::None
                                || !(resolved.is_presentational() || part.text.is_empty())
                        })
            };
            let spaced = matches!(part.source, Source::Control | Source::LeftOut)
                || matches!(
                    computed_display(&state.tree, &state.style, child),
                    Some(DisplaySpec::Block | DisplaySpec::Flex | DisplaySpec::Grid)
                )
                || included_img();
            gap |= spaced;
            if !part.text.is_empty() {
                if gap && !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(&part.text);
                gap = spaced;
            }
        }
        Part::new(text, Source::Content)
    }
}

/// The `aria-label` of `node` when it is not blank, outside a `slot`.
fn aria_label(node: &VirtualNode) -> Option<String> {
    if node.is_html("slot") {
        return None;
    }
    let label = node.attributes().get("aria-label")?.text();
    (!label.trim_ascii().is_empty()).then_some(label)
}

/// Whether `node` is a native text alternative element: a `label`, a `legend`, a `caption` or the
/// `summary` of a `details`.
fn is_text_alternative(state: &DocumentState, id: NodeId, node: &VirtualNode) -> bool {
    ["label", "legend", "caption"]
        .iter()
        .any(|&name| node.is_html(name))
        || (node.is_html("summary")
            && super::tab_index::is_summary_of_details(&state.tree, id, node))
}

/// `text` as a flat string, with CR, LF, tab and form feed read as a space and a run of spaces as
/// one.
pub(super) fn flatten(text: &str) -> String {
    let mut flat = String::with_capacity(text.len());
    for c in text.chars() {
        let c = if matches!(c, '\r' | '\n' | '\t' | '\x0c') {
            ' '
        } else {
            c
        };
        if !(c == ' ' && flat.ends_with(' ')) {
            flat.push(c);
        }
    }
    flat
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::Role;
    use crate::tests::{name_of, page};
    use rstest::rstest;

    #[test]
    fn a_text_node_has_no_name() {
        let (document, ids) = page(r#"<button id="t">x</button>"#);
        let text = document.tree().first_child(ids["t"]).unwrap();

        assert_eq!(document.accessible_name(text), "");
    }

    #[rstest]
    #[case::aria_label(r#"<svg id="t" tabindex="0" aria-label="x"></svg>"#)]
    #[case::labelledby(r#"<p id="l">x</p><svg id="t" tabindex="0" aria-labelledby="l"></svg>"#)]
    #[case::title(r#"<svg id="t" tabindex="0" title="x"></svg>"#)]
    fn an_element_without_a_role_takes_its_author_name(#[case] markup: &str) {
        let (document, ids) = page(markup);

        assert_eq!(document.role(ids["t"]), None);
        assert_eq!(document.accessible_name(ids["t"]), "x");
    }

    #[rstest]
    #[case::div_aria_label(r#"<div id="t" aria-label="x"></div>"#)]
    #[case::tooltip_content(r#"<div id="t" role="tooltip">hello</div>"#)]
    #[case::tooltip_aria_label(r#"<div id="t" role="tooltip" aria-label="x"></div>"#)]
    #[case::tooltip_labelledby(
        r#"<p id="l">x</p><div id="t" role="tooltip" aria-labelledby="l"></div>"#
    )]
    #[case::dt_content(r#"<dt id="t">hello</dt>"#)]
    #[case::dfn_content(r#"<dfn id="t">hello</dfn>"#)]
    #[case::term_content(r#"<div id="t" role="term">hello</div>"#)]
    #[case::term_aria_label(r#"<div id="t" role="term" aria-label="x"></div>"#)]
    #[case::term_labelledby(r#"<p id="l">x</p><div id="t" role="term" aria-labelledby="l"></div>"#)]
    #[case::dd_content(r#"<dd id="t">hello</dd>"#)]
    #[case::definition_content(r#"<div id="t" role="definition">hello</div>"#)]
    #[case::definition_aria_label(r#"<div id="t" role="definition" aria-label="x"></div>"#)]
    #[case::definition_labelledby(
        r#"<p id="l">x</p><div id="t" role="definition" aria-labelledby="l"></div>"#
    )]
    fn a_root_whose_role_prohibits_naming_has_no_name(#[case] markup: &str) {
        assert_eq!(name_of(markup), "");
    }

    #[rstest]
    #[case::heading(r#"<h1 id="t">x</h1>"#)]
    #[case::div_row(r#"<div id="t" role="row">x</div>"#)]
    fn a_root_whose_role_allows_it_takes_its_content(#[case] markup: &str) {
        assert_eq!(name_of(markup), "x");
    }

    #[rstest]
    #[case::list(r#"<ul id="t"><li>x</li></ul>"#, "")]
    #[case::tr(r#"<table><tr id="t"><td>x</td></tr></table>"#, "")]
    #[case::tr_title(r#"<table><tr id="t" title="x"><td>y</td></tr></table>"#, "x")]
    fn a_root_whose_role_does_not_allow_it_takes_no_content(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::hidden_root(r#"<button id="t" hidden>x</button>"#, "")]
    #[case::hidden_child(r#"<button id="t">a<span hidden>b</span></button>"#, "a")]
    #[case::labelledby_hidden(
        r#"<button id="t" aria-labelledby="l"></button><div id="l" hidden>a <span>b</span></div>"#,
        "a b"
    )]
    #[case::labelledby_visible(
        r#"<button id="t" aria-labelledby="l"></button><div id="l">a<span hidden>b</span></div>"#,
        "a"
    )]
    fn a_hidden_node_gives_nothing_unless_its_reference_is_hidden(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(name_of(markup), want);
    }

    #[test]
    fn a_hidden_node_skipped_in_content_is_still_named_by_its_own_reference() {
        assert_eq!(
            name_of(
                r#"<button id="t" aria-labelledby="a b"></button><div id="a">A<span id="b" hidden>B</span></div>"#
            ),
            "A B"
        );
    }

    #[rstest]
    #[case::visible_below_invisible(
        concat!(
            r#"<button id="t">a<span style="visibility: hidden">b</span>"#,
            r#"<span style="visibility: hidden"><span style="visibility: visible">c</span></span>"#,
            "</button>",
        ),
        "ac"
    )]
    #[case::own_label_and_title(
        r#"<button id="t">a<span style="visibility: hidden" aria-label="x" title="y"></span></button>"#,
        "a"
    )]
    #[case::referenced(
        concat!(
            r#"<button id="t" aria-labelledby="l"></button>"#,
            r#"<div id="l" style="visibility: hidden">x</div>"#,
        ),
        "x"
    )]
    #[case::referenced_inside_a_reference(
        concat!(
            r#"<button id="t" aria-labelledby="a b"></button>"#,
            r#"<span id="a"><span id="b" style="visibility: hidden" aria-label="B"></span></span>"#,
        ),
        "B"
    )]
    #[case::label(
        r#"<label for="t" style="visibility: hidden">Name</label><input id="t">"#,
        "Name"
    )]
    #[case::own_root_label_and_title(
        r#"<button id="t" style="visibility: hidden" aria-label="x" title="y">b</button>"#,
        ""
    )]
    #[case::visible_child_of_an_invisible_root(
        concat!(
            r#"<button id="t" style="visibility: hidden">"#,
            r#"<span style="visibility: visible">c</span></button>"#,
        ),
        ""
    )]
    fn an_invisible_node_adds_no_text_unless_its_reference_is_hidden(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(name_of(markup), want);
    }

    #[test]
    fn a_comment_in_a_hidden_reference_gives_nothing() {
        assert_eq!(
            name_of(
                r#"<button id="t" aria-labelledby="l"></button><div id="l" hidden>a<!--x-->b</div>"#
            ),
            "ab"
        );
    }

    #[test]
    fn a_focused_button_under_aria_hidden_is_named_without_its_hidden_text() {
        let (mut document, ids) =
            page(r#"<div aria-hidden="true"><button id="t">x</button></div>"#);
        document.request_focus(ids["t"], false);

        assert_eq!(document.accessible_name(ids["t"]), "");
    }

    #[test]
    fn a_name_from_content_does_not_enter_an_excluded_node() {
        let (mut document, ids) = page(
            r#"<div role="button" id="n">a<div aria-hidden="true"><button id="f" aria-label="c"></button></div></div>"#,
        );
        document.request_focus(ids["f"], false);

        assert_eq!(document.accessible_name(ids["n"]), "a");
    }

    #[rstest]
    #[case::two(
        r#"<button id="t" aria-labelledby="a b"></button><i id="a">A</i><i id="b">B</i>"#,
        "A B"
    )]
    #[case::missing_token(
        r#"<button id="t" aria-labelledby="a x b"></button><i id="a">A</i><i id="b">B</i>"#,
        "A B"
    )]
    #[case::none_resolves(r#"<button id="t" aria-labelledby="x">c</button>"#, "c")]
    #[case::beats_aria_label(
        r#"<button id="t" aria-label="L" aria-labelledby="a"></button><i id="a">A</i>"#,
        "A"
    )]
    #[case::self_reference(
        concat!(
            r#"<a id="f" href="/">Documentation.pdf</a>"#,
            r#"<span role="button" id="t" aria-label="Delete" aria-labelledby="t f"></span>"#,
        ),
        "Delete Documentation.pdf"
    )]
    #[case::chain(
        concat!(
            r#"<span id="el1" aria-labelledby="el3"></span>"#,
            r#"<span role="button" id="t" aria-labelledby="el1"></span><span id="el3"> hello </span>"#,
        ),
        ""
    )]
    #[case::token_inside_another(
        r#"<button id="t" aria-labelledby="a b"></button><div id="a">x<i id="b">y</i></div>"#,
        "xy"
    )]
    fn aria_labelledby_joins_the_names_of_its_elements(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::the_owner(r#"<button id="t" aria-owns="x"></button><span id="x">x</span>"#, "x")]
    #[case::the_dom_parent(
        r#"<button id="t">a<span id="x">x</span></button><i aria-owns="x"></i>"#,
        "a"
    )]
    #[case::an_empty_element_that_owns(
        r#"<button id="t"><span aria-owns="x"></span></button><span id="x">x</span>"#,
        "x"
    )]
    fn a_name_from_content_reads_the_accessibility_children(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(name_of(markup), want);
    }

    #[test]
    fn labelled_by_elements_set_through_the_tree_name_the_element() {
        let (mut document, ids) = page(r#"<button id="t"></button><i id="l">L</i>"#);
        document
            .set_aria_elements(ids["t"], "aria-labelledby", Some(vec![ids["l"]]))
            .unwrap();

        assert_eq!(document.accessible_name(ids["t"]), "L");
    }

    #[rstest]
    #[case::blank_aria_label(r#"<button id="t" aria-label="  ">c</button>"#, "c")]
    #[case::slot(r#"<slot id="t" role="button" aria-label="x">c</slot>"#, "c")]
    #[case::over_content(r#"<button id="t" aria-label="L">c</button>"#, "L")]
    fn aria_label_names_an_element_unless_blank_or_a_slot(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::nested("<span>a<b>b</b></span>", "ab")]
    #[case::block(
        r#"<span style="display: block">a</span><span style="display: block">b</span>"#,
        "a b"
    )]
    #[case::flex_then_plain(r#"<span style="display: flex">a</span><span>b</span>"#, "a b")]
    #[case::grid(
        r#"<span style="display: grid">a</span><span style="display: grid">b</span>"#,
        "a b"
    )]
    #[case::divs("<div>a</div><div>b</div>", "ab")]
    #[case::empty_block(r#"a<span style="display: block"></span>b"#, "a b")]
    #[case::text_space("<span>a</span> <span>b</span>", "a b")]
    #[case::input("a<input value=\"x\">b", "a x b")]
    #[case::empty_value(r#"a<input value="">b"#, "a b")]
    #[case::invisible_block(r#"a<div style="display: block; visibility: hidden">x</div>b"#, "a b")]
    #[case::invisible_flex(r#"a<span style="visibility: hidden; display: flex">x</span>b"#, "a b")]
    #[case::invisible_inline(r#"a<span style="visibility: hidden">x</span>b"#, "ab")]
    #[case::visible_below_invisible_block(
        concat!(
            r#"a<div style="display: block; visibility: hidden">x"#,
            r#"<span style="visibility: visible">y</span></div>b"#
        ),
        "a y b"
    )]
    fn a_child_set_apart_by_its_display_or_as_a_control_gets_spaces(
        #[case] content: &str,
        #[case] want: &str,
    ) {
        assert_eq!(
            name_of(&format!(r#"<button id="t">{content}</button>"#)),
            want
        );
    }

    #[rstest]
    #[case::alt(r#"<img alt="x">"#, "a x b")]
    #[case::no_alt("<img>", "a b")]
    #[case::empty_alt(r#"<img alt="">"#, "ab")]
    #[case::empty_alt_aria_label(r#"<img alt="" aria-label="x">"#, "a x b")]
    #[case::role_none(r#"<img role="none" alt="x">"#, "ab")]
    #[case::role_none_title(r#"<img role="none" alt="x" title="t">"#, "atb")]
    #[case::aria_hidden(r#"<img aria-hidden="true" alt="x">"#, "ab")]
    #[case::invisible(r#"<img style="visibility: hidden" alt="x">"#, "ab")]
    fn an_img_gets_spaces_when_the_walk_includes_it_or_its_display_sets_it_apart(
        #[case] img: &str,
        #[case] want: &str,
    ) {
        assert_eq!(
            name_of(&format!(r#"<button id="t">a{img}b</button>"#)),
            want
        );
    }

    #[test]
    fn inline_block_set_through_the_style_joins_without_a_space() {
        let (mut document, ids) =
            page(r#"<button id="t"><span id="a">a</span><span id="b">b</span></button>"#);
        for span in ["a", "b"] {
            document
                .set_style_prop(ids[span], "display", "inline-block")
                .unwrap();
        }

        assert_eq!(document.accessible_name(ids["t"]), "ab");
    }

    #[rstest]
    #[case::in_label(
        r#"<label><input id="t" type="checkbox">a<input value="x">b</label>"#,
        "a x b"
    )]
    #[case::input_in_its_label(r#"<label>a<input id="t" value="x">b</label>"#, "a b")]
    fn a_control_left_out_or_embedded_in_a_label_gets_spaces(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::label(r#"<label id="t"> a </label>"#, "a")]
    #[case::legend(r#"<legend id="t"> a </legend>"#, "a")]
    fn a_text_alternative_root_takes_its_content(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::span_title(r#"<button id="t"><span title="x"></span></button>"#, "x")]
    #[case::button_title(r#"<button id="t" title="x"></button>"#, "x")]
    fn a_title_names_an_element_that_nothing_else_names(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::flatten("<button id=\"t\">a\r\nb\tc\u{c}d   e</button>", "a b c d e")]
    #[case::content_trimmed(r#"<button id="t">  x  </button>"#, "x")]
    #[case::aria_label(r#"<button id="t" aria-label="  x   y "></button>"#, " x y ")]
    #[case::no_break_space(r#"<button id="t">&nbsp;a&nbsp;</button>"#, "\u{a0}a\u{a0}")]
    #[case::legend(r#"<fieldset id="t"><legend>  a  </legend></fieldset>"#, "a")]
    #[case::title(r#"<button id="t" title="  x   y "></button>"#, " x y ")]
    #[case::value(r#"<input id="t" type="button" value="  x   y ">"#, " x y ")]
    fn a_name_is_a_flat_string_trimmed_only_from_content(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(name_of(markup), want);
    }

    #[test]
    fn a_named_section_is_a_region_named_as_one() {
        let (document, ids) =
            page(r#"<section id="t" aria-labelledby="h"></section><h2 id="h">S</h2>"#);

        assert_eq!(document.role(ids["t"]), Some(Role::Region));
        assert_eq!(
            document.accessible_name(ids["t"]),
            document.name_as(ids["t"], Role::Region)
        );
    }

    #[test]
    fn a_section_labelled_by_an_aside_labelled_by_the_section_ends() {
        let (document, ids) = page(concat!(
            r#"<section id="t" aria-labelledby="a">s</section>"#,
            r#"<aside id="a" aria-labelledby="t">a</aside>"#,
        ));

        assert_eq!(document.accessible_name(ids["t"]), "a");
    }

    #[rstest]
    #[case::img(r#"<button id="t">a<img role="none" alt="x"></button>"#)]
    #[case::picture(r#"<button id="t">a<picture role="none"><img alt="x"></picture></button>"#)]
    fn a_presentational_img_gives_no_alt(#[case] markup: &str) {
        assert_eq!(name_of(markup), "a");
    }
}
