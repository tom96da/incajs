// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The properties of an element for assistive technology: the native value of an HTML element,
//! else the ARIA property of its role.

use inca_node::form::input_kind;
use inca_node::tree::{AttributeValue, NodeId, VirtualNode, parse_integer};

use super::roles::{AriaAttribute, Role};
use super::states::{is_true, token};
use crate::DocumentState;

/// The kind of popup an element opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HasPopup {
    /// A menu.
    Menu,
    /// A listbox.
    Listbox,
    /// A tree.
    Tree,
    /// A grid.
    Grid,
    /// A dialog.
    Dialog,
}

/// The direction an element lays out its items in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    /// Left to right.
    Horizontal,
    /// Top to bottom.
    Vertical,
}

/// The properties of an element. A field that is off or `None` is not set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Properties {
    /// The level of a heading, a tree item, a row or a comment.
    pub level: Option<u32>,
    /// The popup the element opens.
    pub has_popup: Option<HasPopup>,
    /// The direction the element lays out its items in.
    pub orientation: Option<Orientation>,
    /// Whether the element allows more than one selected item.
    pub multiselectable: bool,
    /// Whether the element is modal.
    pub modal: bool,
    /// The hint that describes the expected value of the element.
    pub placeholder: Option<String>,
}

impl DocumentState {
    /// The properties of `node` whose role is `role`. They are the native values of an HTML
    /// element, else the ARIA properties that the role supports.
    /// `Properties::default()` for a node that is not an element and an unknown id.
    pub(super) fn properties_of(&self, node: NodeId, role: Option<Role>) -> Properties {
        let Some(element) = self.tree.get(node).filter(|node| node.is_element()) else {
            return Properties::default();
        };
        let supports = |attribute| role.is_some_and(|role| role.supports(attribute));
        let aria_true = |attribute, name| supports(attribute) && is_true(element, name);
        Properties {
            level: level(element, role),
            has_popup: if supports(AriaAttribute::Haspopup) {
                has_popup(element, role)
            } else {
                None
            },
            orientation: if supports(AriaAttribute::Orientation) {
                match token(element, "aria-orientation").as_deref() {
                    Some("horizontal") => Some(Orientation::Horizontal),
                    Some("vertical") => Some(Orientation::Vertical),
                    _ => role.and_then(Role::implicit_orientation),
                }
            } else {
                None
            },
            multiselectable: if element.is_html("select") {
                element.attributes().contains_key("multiple")
                    && self.keeps_native(node, element, role, AriaAttribute::Multiselectable)
            } else {
                aria_true(AriaAttribute::Multiselectable, "aria-multiselectable")
            },
            modal: aria_true(AriaAttribute::Modal, "aria-modal"),
            placeholder: placeholder(element)
                .filter(|_| self.keeps_native(node, element, role, AriaAttribute::Placeholder))
                .or_else(|| {
                    supports(AriaAttribute::Placeholder)
                        .then(|| element.attributes().get("aria-placeholder"))
                        .flatten()
                        .map(AttributeValue::text)
                }),
        }
    }
}

/// The number of an `h1` to `h6` whose role is `heading`, else a valid `aria-level`.
fn level(element: &VirtualNode, role: Option<Role>) -> Option<u32> {
    if role == Some(Role::Heading)
        && let Some(number) = heading_number(element)
    {
        return Some(number);
    }
    if !role.is_some_and(|role| role.supports(AriaAttribute::Level)) {
        return None;
    }
    let level = parse_integer(&element.attributes().get("aria-level")?.text())?;
    u32::try_from(level).ok().filter(|&level| level >= 1)
}

/// The number of the tag of an `h1` to `h6`.
fn heading_number(element: &VirtualNode) -> Option<u32> {
    let name = element.local_name().strip_prefix('h')?;
    (element.in_html_namespace() && name.len() == 1)
        .then(|| name.parse().ok())
        .flatten()
        .filter(|number| (1..=6).contains(number))
}

fn has_popup(element: &VirtualNode, role: Option<Role>) -> Option<HasPopup> {
    match token(element, "aria-haspopup").as_deref() {
        Some("menu" | "true") => Some(HasPopup::Menu),
        Some("listbox") => Some(HasPopup::Listbox),
        Some("tree") => Some(HasPopup::Tree),
        Some("grid") => Some(HasPopup::Grid),
        Some("dialog") => Some(HasPopup::Dialog),
        Some("false") => None,
        _ => (role == Some(Role::Combobox)).then_some(HasPopup::Listbox),
    }
}

/// The `placeholder` of an `input` it applies to or of a `textarea`, when it is not empty.
fn placeholder(element: &VirtualNode) -> Option<String> {
    let applies = element.is_html("textarea")
        || (element.is_html("input") && input_kind(element).placeholder_applies());
    let text = element.attributes().get("placeholder")?.text();
    (applies && !text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{HasPopup, Orientation, Properties};
    use crate::tests::page;
    use rstest::rstest;

    fn properties(markup: &str) -> Properties {
        let (document, ids) = page(markup);
        document.properties_of(ids["t"], document.role(ids["t"]))
    }

    #[rstest]
    #[case::true_(
        r#"<div id="t" role="button" aria-haspopup="true"></div>"#,
        Some(HasPopup::Menu)
    )]
    #[case::dialog(
        r#"<div id="t" role="button" aria-haspopup="dialog"></div>"#,
        Some(HasPopup::Dialog)
    )]
    #[case::false_(r#"<div id="t" role="button" aria-haspopup="false"></div>"#, None)]
    #[case::unknown(r#"<div id="t" role="button" aria-haspopup="x"></div>"#, None)]
    #[case::combobox_default(r#"<div id="t" role="combobox"></div>"#, Some(HasPopup::Listbox))]
    #[case::combobox_unknown(
        r#"<div id="t" role="combobox" aria-haspopup="x"></div>"#,
        Some(HasPopup::Listbox)
    )]
    #[case::combobox_false(r#"<div id="t" role="combobox" aria-haspopup="false"></div>"#, None)]
    #[case::file_input(
        r#"<input id="t" type="file" aria-haspopup="menu">"#,
        Some(HasPopup::Menu)
    )]
    fn has_popup_reads_aria_haspopup(#[case] markup: &str, #[case] want: Option<HasPopup>) {
        assert_eq!(properties(markup).has_popup, want);
    }

    #[rstest]
    #[case::explicit(
        r#"<div id="t" role="slider" aria-orientation="vertical"></div>"#,
        Some(Orientation::Vertical)
    )]
    #[case::implicit_slider(r#"<div id="t" role="slider"></div>"#, Some(Orientation::Horizontal))]
    #[case::implicit_tree(r#"<div id="t" role="tree"></div>"#, Some(Orientation::Vertical))]
    #[case::radiogroup_has_none(r#"<div id="t" role="radiogroup"></div>"#, None)]
    #[case::unsupported_role(r#"<div id="t" aria-orientation="vertical"></div>"#, None)]
    fn orientation_is_explicit_or_the_implicit_one_of_the_role(
        #[case] markup: &str,
        #[case] want: Option<Orientation>,
    ) {
        assert_eq!(properties(markup).orientation, want);
    }

    #[rstest]
    #[case::select_multiple(r#"<select id="t" multiple></select>"#, true)]
    #[case::select_aria_is_ignored(
        r#"<select id="t" aria-multiselectable="true"></select>"#,
        false
    )]
    #[case::select_as_a_role_without_it(r#"<select id="t" multiple role="menu"></select>"#, false)]
    #[case::listbox(
        r#"<div id="t" role="listbox" aria-multiselectable="true"></div>"#,
        true
    )]
    fn multiselectable_follows_the_select_then_aria(#[case] markup: &str, #[case] want: bool) {
        assert_eq!(properties(markup).multiselectable, want);
    }

    #[rstest]
    #[case::dialog(r#"<div id="t" role="dialog" aria-modal="true"></div>"#, true)]
    #[case::unsupported_role(r#"<div id="t" aria-modal="true"></div>"#, false)]
    fn modal_reads_aria_modal_on_a_dialog(#[case] markup: &str, #[case] want: bool) {
        assert_eq!(properties(markup).modal, want);
    }

    #[rstest]
    #[case::native_wins(r#"<input id="t" placeholder="p" aria-placeholder="q">"#, Some("p"))]
    #[case::empty_native_falls_to_aria(
        r#"<input id="t" placeholder="" aria-placeholder="q">"#,
        Some("q")
    )]
    #[case::textbox(r#"<div id="t" role="textbox" aria-placeholder="q"></div>"#, Some("q"))]
    #[case::password_input(r#"<input id="t" type="password" aria-placeholder="q">"#, Some("q"))]
    #[case::number_input(r#"<input id="t" type="number" placeholder="p">"#, Some("p"))]
    #[case::native_wins_without_role_support(
        r#"<input id="t" type="number" placeholder="p" aria-placeholder="q">"#,
        Some("p")
    )]
    #[case::input_with_a_list(
        r#"<input id="t" list="l" placeholder="p"><datalist id="l"></datalist>"#,
        Some("p")
    )]
    #[case::input_as_a_button(r#"<input id="t" role="button" placeholder="p">"#, None)]
    fn placeholder_is_the_attribute_when_not_empty_else_aria(
        #[case] markup: &str,
        #[case] want: Option<&str>,
    ) {
        assert_eq!(properties(markup).placeholder.as_deref(), want);
    }

    #[test]
    fn a_text_node_and_an_unknown_id_have_no_properties() {
        let (document, ids) = page(r#"<button id="t">x</button>"#);
        let text = document.tree().first_child(ids["t"]).unwrap();

        assert_eq!(document.properties_of(text, None), Properties::default());
        assert_eq!(document.properties_of(9999, None), Properties::default());
    }
}
