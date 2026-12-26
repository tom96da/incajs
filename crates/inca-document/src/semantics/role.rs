// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The role of an element: the explicit role, the `none` it inherits, the implicit role and the
//! minimum role.

use std::collections::HashMap;
use std::iter::successors;

use inca_node::form::is_actually_disabled;
use inca_node::tree::{AttributeValue, NodeId, VirtualNode, VirtualTree};
use inca_style::MatchFocus;

use super::TabIndex;
use super::hidden_from_rendering;
use super::implicit_role::{Named, implicit_role};
use super::roles::{GLOBAL_ARIA, Role};
use super::tab_index::takes_focus_by_default;
use crate::DocumentState;

/// The role of an element with the roles it was decided from.
#[derive(Clone, Copy)]
pub(crate) struct Resolved {
    pub(crate) role: Role,
    /// The explicit role that holds. `None` without one and for a `none` that is ignored.
    explicit: Option<Role>,
    implicit: Option<Role>,
}

impl Resolved {
    /// Whether the `role` attribute gave the element another role than its own.
    pub(super) fn is_overridden(self) -> bool {
        self.explicit.is_some() && self.explicit != self.implicit
    }

    /// Whether the role of the element is `none`, other than the implicit `none` of an `img` with
    /// an empty `alt`.
    pub(crate) fn is_presentational(self) -> bool {
        self.role == Role::None && !(self.explicit.is_none() && self.implicit == Some(Role::None))
    }
}

impl DocumentState {
    /// The role of `node`. It is its explicit role, else the `none` it inherits from a
    /// presentational ancestor, else its implicit role of HTML-AAM, raised to `group` when it is
    /// `generic` or `none` and the element has `autofocus` or is draggable, or when it is
    /// `generic` and the element has `popover`. An element of another namespace has its explicit
    /// role only. `None` for a node that is not an element, an unknown id and an element of another
    /// namespace without an explicit role.
    #[must_use]
    pub fn role(&self, node: NodeId) -> Option<Role> {
        self.role_with(node, Named::Compute)
    }

    pub(crate) fn role_with(&self, node: NodeId, named: Named) -> Option<Role> {
        self.resolve(node, named).map(|resolved| resolved.role)
    }

    pub(crate) fn resolve(&self, node: NodeId, named: Named) -> Option<Resolved> {
        self.resolve_in(node, named, &mut HashMap::new())
    }

    /// The resolved role of `node`, remembered in `known` for the rest of one read. `known` holds
    /// the roles of one `named` only.
    pub(super) fn resolve_in(
        &self,
        node: NodeId,
        named: Named,
        known: &mut HashMap<NodeId, Option<Resolved>>,
    ) -> Option<Resolved> {
        if let Some(&resolved) = known.get(&node) {
            return resolved;
        }
        let resolved = self.decide(node, named, known);
        known.insert(node, resolved);
        resolved
    }

    /// The role of `node`, with the roles of its ancestors taken from `known`.
    fn decide(
        &self,
        node: NodeId,
        named: Named,
        known: &mut HashMap<NodeId, Option<Resolved>>,
    ) -> Option<Resolved> {
        let element = self.tree.get(node).filter(|node| node.is_element())?;
        let implicit = implicit_role(self, node, named);
        let mut explicit = self.explicit_role(node, element, named);
        let role = match explicit {
            Some(Role::None) if keeps_role(self, node, element) => {
                explicit = None;
                implicit?
            }
            Some(role) => role,
            None if self.inherits_none(node, element, implicit?, named, known)
                && !keeps_role(self, node, element) =>
            {
                Role::None
            }
            None => implicit?,
        };
        let attributes = element.attributes();
        let minimum = matches!(explicit, None | Some(Role::None | Role::Generic))
            && (matches!(implicit, Some(Role::Generic | Role::None))
                && (attributes.contains_key("autofocus")
                    || attributes
                        .get("draggable")
                        .is_some_and(|value| value.text().eq_ignore_ascii_case("true")))
                || (implicit == Some(Role::Generic) && attributes.contains_key("popover")));
        Some(Resolved {
            role: if minimum { Role::Group } else { role },
            explicit,
            implicit,
        })
    }

    /// The first token of `role` that names a concrete role. `form` and `region` count only when
    /// the element has a name as that role.
    fn explicit_role(&self, node: NodeId, element: &VirtualNode, named: Named) -> Option<Role> {
        role_tokens(element).find(|&role| {
            !matches!(role, Role::Form | Role::Region)
                || (named == Named::Compute && !self.name_as(node, role).is_empty())
        })
    }

    /// Whether `node`, of the implicit role `implicit`, takes `none` from a presentational
    /// ancestor. The search passes ancestors whose role is `generic` or `none`.
    fn inherits_none(
        &self,
        node: NodeId,
        element: &VirtualNode,
        implicit: Role,
        named: Named,
        known: &mut HashMap<NodeId, Option<Resolved>>,
    ) -> bool {
        let tree = &self.tree;
        let above = self.accessibility_parent(node);
        let parent = above.and_then(|parent| tree.get(parent));
        let by_host = parent.is_some_and(|parent| host_allowed_child(tree, parent, element));
        let labeling = parent.is_some_and(|parent| is_labeling(tree, parent, element));
        if !(implicit.is_allowed_child() || by_host || labeling) {
            return false;
        }
        for ancestor in successors(above, |&id| self.accessibility_parent(id)) {
            let Some(resolved) = self.resolve_in(ancestor, named, known) else {
                return false;
            };
            let passes = resolved.role == Role::None
                || resolved.explicit.is_some_and(|explicit| {
                    resolved
                        .implicit
                        .is_none_or(|own| !explicit.keeps_children_of(own))
                });
            let is_parent = Some(ancestor) == above;
            if passes
                && (resolved
                    .implicit
                    .is_some_and(|own| own.allowed_children().contains(&implicit))
                    || (is_parent && resolved.role == Role::None && (by_host || labeling)))
            {
                return true;
            }
            if !matches!(resolved.role, Role::Generic | Role::None) {
                return false;
            }
        }
        false
    }
}

/// The concrete roles that the tokens of the `role` attribute of `element` name, in order.
pub(crate) fn role_tokens(element: &VirtualNode) -> impl Iterator<Item = Role> {
    let value = element
        .attributes()
        .get("role")
        .map_or_default(AttributeValue::text);
    value
        .split_ascii_whitespace()
        .filter_map(Role::from_token)
        .collect::<Vec<_>>()
        .into_iter()
}

/// Whether `child` is one of the children that the content model of `parent` names.
fn host_allowed_child(tree: &VirtualTree, parent: &VirtualNode, child: &VirtualNode) -> bool {
    if !parent.in_html_namespace() || !child.in_html_namespace() {
        return false;
    }
    let allowed: &[&str] = match parent.local_name() {
        "dl" => &["dt", "dd", "div"],
        "div"
            if parent
                .parent()
                .and_then(|grand| tree.get(grand))
                .is_some_and(|grand| grand.is_html("dl")) =>
        {
            &["dt", "dd"]
        }
        "optgroup" => &["option"],
        "ruby" => &["rt", "rp"],
        "select" => &["option", "optgroup", "hr"],
        "picture" => &["source", "img"],
        "colgroup" => &["col"],
        "audio" | "video" => &["source", "track"],
        _ => &[],
    };
    allowed.contains(&child.local_name())
}

/// Whether `child` is the first `legend` child of the `fieldset` `parent`.
fn is_labeling(tree: &VirtualTree, parent: &VirtualNode, child: &VirtualNode) -> bool {
    parent.is_html("fieldset") && first_child_named(tree, parent, "legend") == Some(child.id())
}

/// The first child of `parent` that is the HTML element `name`.
pub(crate) fn first_child_named(
    tree: &VirtualTree,
    parent: &VirtualNode,
    name: &str,
) -> Option<NodeId> {
    parent
        .children()
        .iter()
        .copied()
        .find(|&child| tree.get(child).is_some_and(|child| child.is_html(name)))
}

/// Whether `element` is a focusable area of HTML. It is when it has a `tabindex` that parses or is
/// of a kind that takes focus, nothing hides it from rendering, and it is not actually disabled.
pub(super) fn is_focusable(state: &DocumentState, id: NodeId, element: &VirtualNode) -> bool {
    let tree = state.tree();
    let kind = tree.explicit_tab_index(id).is_some() || takes_focus_by_default(tree, id, element);
    kind && !hidden_from_rendering(tree, state.style(), id, MatchFocus::Drawn)
        && !is_actually_disabled(tree, id)
}

/// Whether `element` keeps a role that a presentational role or ancestor would take away. It does
/// when it is focusable or has a global ARIA attribute.
pub(super) fn keeps_role(state: &DocumentState, id: NodeId, element: &VirtualNode) -> bool {
    GLOBAL_ARIA
        .iter()
        .any(|name| element.attributes().contains_key(*name))
        || is_focusable(state, id, element)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::DocumentState;
    use crate::tests::{RecordingView, page, role_of};
    use inca_node::tree::NodeId;
    use rstest::rstest;

    #[rstest]
    #[case::text_node(|document: &DocumentState, t| document.tree().first_child(t).unwrap())]
    #[case::unknown_id(|_: &DocumentState, _| 9999)]
    fn a_text_node_or_an_unknown_id_has_no_role(
        #[case] node: fn(&DocumentState, NodeId) -> NodeId,
    ) {
        let (document, ids) = page(r#"<div id="t">x</div>"#);

        assert_eq!(document.role(node(&document, ids["t"])), None);
    }

    #[rstest]
    #[case::on_a_div(r#"<div id="t" role="button"></div>"#, "button")]
    #[case::generic_on_a_button(r#"<button id="t" role="generic"></button>"#, "generic")]
    #[case::unknown_token_first(r#"<div id="t" role="foo link"></div>"#, "link")]
    #[case::abstract_role(r#"<div id="t" role="widget"></div>"#, "generic")]
    #[case::html_string(r#"<div id="t" role="html-video"></div>"#, "generic")]
    #[case::upper_case(r#"<div id="t" role="BUTTON"></div>"#, "button")]
    #[case::mixed_case(r#"<div id="t" role="Link"></div>"#, "link")]
    #[case::spaces(r#"<div id="t" role="  button  link "></div>"#, "button")]
    #[case::form_feed(r#"<div id="t" role="foo&#x0C;button"></div>"#, "button")]
    #[case::img_synonym(r#"<div id="t" role="img"></div>"#, "image")]
    #[case::presentation_synonym(r#"<div id="t" role="presentation"></div>"#, "none")]
    fn the_explicit_role_is_the_first_token_that_names_a_concrete_role(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(markup), Some(want));
    }

    #[rstest]
    #[case::region_without_a_name(r#"<div id="t" role="region"></div>"#, "generic")]
    #[case::region_with_a_name(r#"<div id="t" role="region" aria-label="r"></div>"#, "region")]
    #[case::form_without_a_name(r#"<div id="t" role="form button"></div>"#, "button")]
    fn form_and_region_need_a_name(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(role_of(markup), Some(want));
    }

    #[rstest]
    #[case::button(r#"<button id="t" role="none"></button>"#, "button")]
    #[case::tabindex(r#"<h1 id="t" role="none" tabindex="-1"></h1>"#, "heading")]
    #[case::disabled_button(r#"<button id="t" role="none" disabled></button>"#, "none")]
    #[case::select(r#"<select id="t" role="none"></select>"#, "combobox")]
    #[case::textarea(r#"<textarea id="t" role="none"></textarea>"#, "textbox")]
    #[case::iframe(r#"<iframe id="t" role="none"></iframe>"#, "html-iframe")]
    #[case::area_href(r#"<area id="t" role="none" href="/">"#, "link")]
    #[case::summary(
        r#"<details><summary id="t" role="none">s</summary></details>"#,
        "html-summary"
    )]
    #[case::a_without_href(r#"<a id="t" role="none"></a>"#, "none")]
    #[case::disabled_select(r#"<select id="t" role="none" disabled></select>"#, "none")]
    #[case::inert_select(r#"<div inert><select id="t" role="none"></select></div>"#, "none")]
    #[case::fieldset_disabled(
        r#"<fieldset disabled><select id="t" role="none"></select></fieldset>"#,
        "none"
    )]
    #[case::first_legend_of_fieldset_disabled(
        r#"<fieldset disabled><legend><select id="t" role="none"></select></legend></fieldset>"#,
        "combobox"
    )]
    #[case::fieldset_with_a_tabindex(
        r#"<fieldset id="t" role="none" tabindex="0"></fieldset>"#,
        "group"
    )]
    #[case::disabled_fieldset_with_a_tabindex(
        r#"<fieldset id="t" role="none" tabindex="0" disabled></fieldset>"#,
        "none"
    )]
    #[case::option_with_a_tabindex(
        r#"<select><option id="t" role="none" tabindex="0"></option></select>"#,
        "option"
    )]
    #[case::option_of_a_disabled_select(
        r#"<select disabled><option id="t" role="none" tabindex="0"></option></select>"#,
        "none"
    )]
    fn role_none_on_a_focusable_element_gives_the_implicit_role(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(markup), Some(want));
    }

    #[rstest]
    #[case::describedby("aria-describedby", "heading")]
    #[case::level("aria-level", "none")]
    #[case::disabled("aria-disabled", "none")]
    #[case::errormessage("aria-errormessage", "none")]
    #[case::haspopup("aria-haspopup", "none")]
    #[case::invalid("aria-invalid", "none")]
    fn role_none_gives_way_to_a_global_aria_attribute_only(
        #[case] attribute: &str,
        #[case] want: &str,
    ) {
        assert_eq!(
            role_of(&format!(r#"<h1 id="t" role="none" {attribute}="x"></h1>"#)),
            Some(want)
        );
    }

    #[rstest]
    #[case::li(r#"<ul role="none"><li id="t"></li></ul>"#, "none")]
    #[case::li_listitem(r#"<ul role="none"><li id="t" role="listitem"></li></ul>"#, "listitem")]
    #[case::li_tabindex(r#"<ul role="none"><li id="t" tabindex="0"></li></ul>"#, "listitem")]
    #[case::li_global(
        r#"<ul role="none"><li id="t" aria-describedby="x"></li></ul>"#,
        "listitem"
    )]
    #[case::directory(r#"<ul role="directory"><li id="t"></li></ul>"#, "listitem")]
    #[case::tbody(r#"<table role="none"><tbody id="t"></tbody></table>"#, "none")]
    #[case::tr(r#"<table role="none"><tr id="t"></tr></table>"#, "none")]
    #[case::td(r#"<table role="none"><tr><td id="t"></td></tr></table>"#, "none")]
    #[case::caption(r#"<table role="none"><caption id="t"></caption></table>"#, "none")]
    #[case::nested_table(
        r#"<table role="none"><tr><td><table id="t"></table></td></tr></table>"#,
        "table"
    )]
    #[case::navigation(r#"<ul role="navigation"><li id="t"></li></ul>"#, "none")]
    #[case::grid(r#"<table role="grid"><tr><td id="t"></td></tr></table>"#, "gridcell")]
    #[case::past_generic(r#"<ul role="none"><div><li id="t"></li></div></ul>"#, "none")]
    #[case::past_none(
        r#"<ul role="none"><span role="none"><li id="t"></li></span></ul>"#,
        "none"
    )]
    #[case::none_over_a_div(r#"<div><span role="none"><li id="t"></li></span></div>"#, "listitem")]
    #[case::past_a_named_section(
        r#"<ul role="none"><section aria-label="s"><li id="t"></li></section></ul>"#,
        "listitem"
    )]
    fn an_allowed_child_of_a_presentational_element_is_none(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(markup), Some(want));
    }

    #[rstest]
    #[case::inherits_none_through_its_owner(
        r#"<ul role="none"><div aria-owns="t"></div></ul><div><li id="t"></li></div>"#,
        "none"
    )]
    #[case::does_not_read_the_dom_parent(
        r#"<ul aria-owns="t"></ul><ul role="none"><li id="t"></li></ul>"#,
        "listitem"
    )]
    #[case::keeps_the_dom_table(
        r#"<div role="grid" aria-owns="t"></div><table><tr><td id="t"></td></tr></table>"#,
        "cell"
    )]
    #[case::keeps_the_dom_scope(
        r#"<article aria-owns="t"></article><footer id="t"></footer>"#,
        "contentinfo"
    )]
    #[case::keeps_the_dom_grandparent(
        r#"<dl aria-owns="d"></dl><div><div id="d" role="none"><dt id="t"></dt></div></div>"#,
        "term"
    )]
    fn an_owned_element_reads_up_through_its_owner_except_for_host_rules(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(markup), Some(want));
    }

    #[rstest]
    #[case::dt(r#"<dl role="none"><dt id="t"></dt></dl>"#, "none")]
    #[case::dd(r#"<dl role="none"><dd id="t"></dd></dl>"#, "none")]
    #[case::dt_in_a_div(r#"<dl role="none"><div><dt id="t"></dt></div></dl>"#, "none")]
    #[case::legend(r#"<fieldset role="none"><legend id="t"></legend></fieldset>"#, "none")]
    #[case::rt(r#"<ruby role="none">a<rt id="t">b</rt></ruby>"#, "none")]
    #[case::img_in_picture(r#"<picture role="none"><img id="t" alt="cat"></picture>"#, "none")]
    #[case::p_in_dl(r#"<dl role="none"><p id="t"></p></dl>"#, "paragraph")]
    #[case::legend_of_a_radiogroup(
        r#"<fieldset role="radiogroup"><legend id="t"></legend></fieldset>"#,
        "html-legend"
    )]
    #[case::option_of_a_listbox(
        r#"<select role="listbox"><option id="t"></option></select>"#,
        "option"
    )]
    fn a_child_that_html_allows_in_a_presentational_element_is_none(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(markup), Some(want));
    }

    #[test]
    fn an_img_that_inherits_none_has_no_name() {
        let (document, ids) = page(r#"<picture role="none"><img id="t" alt="cat"></picture>"#);

        assert_eq!(document.accessible_name(ids["t"]), "");
    }

    #[rstest]
    #[case::autofocus(r#"<div id="t" autofocus></div>"#, "group")]
    #[case::draggable(r#"<div id="t" draggable="true"></div>"#, "group")]
    #[case::not_draggable(r#"<div id="t" draggable="false"></div>"#, "generic")]
    #[case::explicit_none(r#"<span id="t" role="none" autofocus></span>"#, "group")]
    #[case::paragraph(r#"<p id="t" autofocus></p>"#, "paragraph")]
    #[case::explicit_generic(r#"<button id="t" role="generic" autofocus></button>"#, "generic")]
    #[case::inherited_none(r#"<ul role="none"><li id="t" autofocus></li></ul>"#, "none")]
    #[case::popover(r#"<div id="t" popover></div>"#, "group")]
    #[case::paragraph_popover(r#"<p id="t" popover></p>"#, "paragraph")]
    #[case::implicit_none_popover(r#"<img id="t" alt="" popover>"#, "none")]
    fn a_generic_element_with_autofocus_draggable_or_popover_is_a_group(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(markup), Some(want));
    }

    #[test]
    fn an_li_nested_40_deep_in_a_presentational_list_is_none() {
        let (mut document, ids) = page(&format!(
            r#"<ul id="u" role="none">{}</ul>"#,
            "<li></li>".repeat(40)
        ));
        let items = document.tree().get(ids["u"]).unwrap().children().to_vec();
        let view = RecordingView::default();
        for pair in items.windows(2) {
            document.append_child(&view, pair[0], pair[1]).unwrap();
        }

        assert_eq!(
            document.role(items[39]).map(crate::Role::as_str),
            Some("none")
        );
    }

    #[test]
    fn an_invisible_element_keeps_its_role() {
        assert_eq!(
            role_of(r#"<section id="t" style="visibility: hidden" aria-label="x"></section>"#),
            Some("region")
        );
    }

    #[test]
    fn an_excluded_element_gets_no_name_for_its_role() {
        assert_eq!(
            role_of(r#"<section id="t" hidden aria-label="x"></section>"#),
            Some("generic")
        );
    }

    #[rstest]
    #[case::svg(r#"<svg><circle id="t"></circle></svg>"#, None)]
    #[case::mathml(r#"<math><mi id="t"></mi></math>"#, None)]
    #[case::svg_role(r#"<svg><circle id="t" role="img"></circle></svg>"#, Some("image"))]
    #[case::mathml_role(r#"<math><mi id="t" role="img"></mi></math>"#, Some("image"))]
    fn an_svg_or_mathml_element_has_its_explicit_role_only(
        #[case] markup: &str,
        #[case] want: Option<&str>,
    ) {
        assert_eq!(role_of(markup), want);
    }
}
