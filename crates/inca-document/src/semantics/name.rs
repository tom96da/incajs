// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The accessible name of an element: the text alternative computation of accname, with the
//! element rules of HTML-AAM in `host_label`.

use std::collections::HashSet;

use inca_node::tree::{DisplaySpec, NodeId, NodeKind, VirtualNode};
use inca_style::computed_display;

use super::AriaReferences;
use super::implicit_role::Named;
use super::roles::{NameFrom, Role};
use crate::DocumentState;

impl DocumentState {
    /// The accessible name of `node`, computed as its [`role`](Self::role) by accname with the
    /// element rules of HTML-AAM. `""` for no name, a node that is not an element and an unknown
    /// id.
    #[must_use]
    pub fn accessible_name(&self, node: NodeId) -> String {
        self.role(node)
            .map_or_else(String::new, |role| self.name_as(node, role))
    }

    /// The accessible name of `node` when its role is `role`.
    pub(crate) fn name_as(&self, node: NodeId, role: Role) -> String {
        if role.name_from() == NameFrom::Prohibited {
            return String::new();
        }
        let mut walk = Walk::new(self, node);
        if walk.skips(node, Context::default()) {
            return String::new();
        }
        let part = walk.compute(node, Context::default(), Some(role));
        let text = flatten(&part.text);
        if matches!(part.source, Source::Content | Source::Alternative) {
            text.trim_matches(' ').to_owned()
        } else {
            text
        }
    }

    /// Whether `node` has a name from `aria-labelledby` or `aria-label`.
    pub(crate) fn has_author_name(&self, node: NodeId) -> bool {
        Walk::new(self, node)
            .labelled_by(node, Context::default())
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
    fn new(state: &'a DocumentState, root: NodeId) -> Self {
        Self {
            state,
            root,
            focused: state.focus.active_node(&state.tree, &state.style),
            consulted: HashSet::new(),
        }
    }

    /// The result of `id` reached by a reference or by content. A hidden node, a node consulted
    /// before and the labeled control of the `label` traversal give `""`.
    pub(super) fn reach(&mut self, id: NodeId, cx: Context) -> Part {
        if cx.control == Some(id) {
            return Part::new("", Source::LeftOut);
        }
        // A skipped node stays unconsulted, so a later reference can still read it.
        if self.skips(id, cx) || !self.consulted.insert(id) {
            return Part::empty();
        }
        self.compute(id, cx, None)
    }

    /// Whether the walk leaves out `id` as hidden. A hidden node is kept inside the traversal of a
    /// hidden `aria-labelledby` reference or a hidden `label`.
    fn skips(&self, id: NodeId, cx: Context) -> bool {
        let referenced_hidden = cx.labelledby == Some(true) || cx.label == Some(true);
        !referenced_hidden && self.state.hidden_for(id, self.focused)
    }

    /// The text alternative of `id` that the walk does not skip, with `role` given for the root.
    fn compute(&mut self, id: NodeId, cx: Context, role: Option<Role>) -> Part {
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
        self.labelled_by(id, cx)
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
                let recursive = cx.in_content && !node.children().is_empty();
                (by_role || cx.referenced || alternative || cx.in_alternative || recursive)
                    .then(|| self.content(id, cx, alternative))
                    .and_then(Part::non_empty)
            })
            .or_else(|| self.tooltip(id, node, cx))
            .unwrap_or_else(Part::empty)
    }

    /// The names of the elements `aria-labelledby` of `id` refers to, joined with a space, outside
    /// an `aria-labelledby` traversal. `None` when they give nothing.
    pub(super) fn labelled_by(&mut self, id: NodeId, cx: Context) -> Option<String> {
        if cx.labelledby.is_some() {
            return None;
        }
        let references = self.state.tree.aria_elements(id, "aria-labelledby")?;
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

    /// The results of the child nodes of `id`, in order. A child that is set apart, by its
    /// `display`, as an `img` that the walk includes or as an embedded control, puts a space
    /// between the results on either side of it.
    pub(super) fn content(&mut self, id: NodeId, cx: Context, alternative: bool) -> Part {
        let state = self.state;
        let cx = Context {
            referenced: false,
            in_content: true,
            in_alternative: cx.in_alternative || alternative,
            ..cx
        };
        let children = state
            .tree
            .get(id)
            .map(|node| node.children().to_vec())
            .unwrap_or_default();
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
                    && !self.skips(child, cx)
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
fn flatten(text: &str) -> String {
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

    use crate::tests::{name_of, page};
    use crate::{DocumentState, Role};
    use inca_node::tree::NodeId;
    use rstest::rstest;

    #[rstest]
    #[case::text_node(|document: &DocumentState, t| document.tree().first_child(t).unwrap())]
    #[case::unknown_id(|_: &DocumentState, _| 9999)]
    fn a_text_node_or_an_unknown_id_has_no_name(
        #[case] node: fn(&DocumentState, NodeId) -> NodeId,
    ) {
        let (document, ids) = page(r#"<button id="t">x</button>"#);

        assert_eq!(document.accessible_name(node(&document, ids["t"])), "");
    }

    #[rstest]
    #[case::div_aria_label(r#"<div id="t" aria-label="x"></div>"#)]
    #[case::span_labelledby(r#"<span id="t" aria-labelledby="l"></span><b id="l">x</b>"#)]
    #[case::p_aria_label(r#"<p id="t" aria-label="x"></p>"#)]
    #[case::div_title(r#"<div id="t" title="x"></div>"#)]
    #[case::span_title(r#"<span id="t" title="x"></span>"#)]
    #[case::b_title(r#"<b id="t" title="x"></b>"#)]
    #[case::p_title(r#"<p id="t" title="x"></p>"#)]
    #[case::code_title(r#"<code id="t" title="x"></code>"#)]
    fn a_root_whose_role_prohibits_naming_has_no_name(#[case] markup: &str) {
        assert_eq!(name_of(markup), "");
    }

    #[rstest]
    #[case::td(r#"<table><tr><td id="t">x</td></tr></table>"#)]
    #[case::th(r#"<table><tr><th id="t">x</th></tr></table>"#)]
    #[case::heading(r#"<h1 id="t">x</h1>"#)]
    #[case::link(r#"<a id="t" href="/">x</a>"#)]
    #[case::div_row(r#"<div id="t" role="row">x</div>"#)]
    fn a_root_whose_role_allows_it_takes_its_content(#[case] markup: &str) {
        assert_eq!(name_of(markup), "x");
    }

    #[rstest]
    #[case::list(r#"<ul id="t"><li>x</li></ul>"#, "")]
    #[case::tr(r#"<table><tr id="t"><td>x</td></tr></table>"#, "")]
    #[case::tr_of_a_table_role(r#"<table role="table"><tr id="t"><td>x</td></tr></table>"#, "")]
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
    #[case::cycle(
        concat!(
            r#"<div role="button" id="t" aria-labelledby="b">A</div>"#,
            r#"<div role="button" id="b" aria-labelledby="t">B</div>"#,
        ),
        "B"
    )]
    #[case::same_token_twice(
        r#"<button id="t" aria-labelledby="a a"></button><i id="a">x</i>"#,
        "x"
    )]
    #[case::token_inside_another(
        r#"<button id="t" aria-labelledby="a b"></button><div id="a">x<i id="b">y</i></div>"#,
        "xy"
    )]
    #[case::generic_target(
        r#"<button id="t" aria-labelledby="d"></button><div id="d">text</div>"#,
        "text"
    )]
    fn aria_labelledby_joins_the_names_of_its_elements(#[case] markup: &str, #[case] want: &str) {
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
    #[case::text("a", "a")]
    #[case::nested("<span>a<b>b</b></span>", "ab")]
    #[case::two_spans("<span>a</span><span>b</span>", "ab")]
    #[case::block(
        r#"<span style="display: block">a</span><span style="display: block">b</span>"#,
        "a b"
    )]
    #[case::flex_then_plain(r#"<span style="display: flex">a</span><span>b</span>"#, "a b")]
    #[case::grid(
        r#"<span style="display: grid">a</span><span style="display: grid">b</span>"#,
        "a b"
    )]
    #[case::inline("a<span>b</span>c", "abc")]
    #[case::divs("<div>a</div><div>b</div>", "ab")]
    #[case::empty_block(r#"a<span style="display: block"></span>b"#, "a b")]
    #[case::hidden_block(r#"a<span aria-hidden="true" style="display: block">x</span>b"#, "a b")]
    #[case::text_space("<span>a</span> <span>b</span>", "a b")]
    #[case::input("a<input value=\"x\">b", "a x b")]
    #[case::select("a<select><option>x</option></select>b", "a x b")]
    #[case::textbox_role(r#"a<span role="textbox">x</span>b"#, "a x b")]
    #[case::empty_value(r#"a<input value="">b"#, "a b")]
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
    #[case::inert(r#"<img inert alt="x">"#, "ab")]
    #[case::empty_alt_block(r#"<img alt="" style="display: block">"#, "a b")]
    #[case::aria_hidden_block(r#"<img aria-hidden="true" alt="x" style="display: block">"#, "a b")]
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
    #[case::link(
        r#"<div id="t" role="link">a<input type="range" value="3">b</div>"#,
        "a 3 b"
    )]
    #[case::in_label(
        r#"<label><input id="t" type="checkbox">a<input value="x">b</label>"#,
        "a x b"
    )]
    #[case::input_in_its_label(r#"<label>a<input id="t" value="x">b</label>"#, "a b")]
    #[case::button_in_its_label(r#"<label>a<button id="t">x</button>b</label>"#, "a b")]
    #[case::output_in_its_label(r#"<label>a<output id="t">x</output>b</label>"#, "a b")]
    fn a_control_left_out_or_embedded_in_a_label_gets_spaces(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::label(r#"<label id="t"> a </label>"#, "a")]
    #[case::legend(r#"<legend id="t"> a </legend>"#, "a")]
    #[case::caption(r#"<table><caption id="t">a</caption></table>"#, "")]
    fn a_text_alternative_root_takes_its_content(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::span_title(r#"<button id="t"><span title="x"></span></button>"#, "x")]
    #[case::button_title(r#"<button id="t" title="x"></button>"#, "x")]
    #[case::abbr_title(r#"<abbr id="t" title="x"></abbr>"#, "x")]
    #[case::iframe_title(r#"<iframe id="t" title="x"></iframe>"#, "x")]
    #[case::abbr_aria_label(r#"<abbr id="t" aria-label="y"></abbr>"#, "y")]
    fn a_title_names_an_element_that_nothing_else_names(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(name_of(markup), want);
    }

    #[rstest]
    #[case::flatten("<button id=\"t\">a\r\nb\tc\u{c}d   e</button>", "a b c d e")]
    #[case::content_trimmed(r#"<button id="t">  x  </button>"#, "x")]
    #[case::aria_label(r#"<button id="t" aria-label="  x   y "></button>"#, " x y ")]
    #[case::label(r#"<label for="t"> L</label><input id="t">"#, " L")]
    #[case::no_break_space(r#"<button id="t">&nbsp;a&nbsp;</button>"#, "\u{a0}a\u{a0}")]
    #[case::labelledby(
        r#"<button id="t" aria-labelledby="l"></button><span id="l">  a  </span>"#,
        " a "
    )]
    #[case::title(r#"<button id="t" title="  a  "></button>"#, " a ")]
    #[case::alt(r#"<img id="t" alt="  a  ">"#, " a ")]
    #[case::placeholder(r#"<input id="t" placeholder="  a  ">"#, " a ")]
    #[case::value(r#"<input id="t" type="submit" value="  a  ">"#, " a ")]
    #[case::labelledby_no_break_space(
        r#"<button id="t" aria-labelledby="l"></button><span id="l">&nbsp;a&nbsp;</span>"#,
        "\u{a0}a\u{a0}"
    )]
    #[case::legend(r#"<fieldset id="t"><legend>  a  </legend></fieldset>"#, "a")]
    #[case::caption(r#"<table id="t"><caption>  b  </caption></table>"#, "b")]
    #[case::summary(r#"<details><summary id="t">  c  </summary></details>"#, "c")]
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
