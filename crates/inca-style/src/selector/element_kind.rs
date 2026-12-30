// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a `Node` answers by the kind of element it is: the attribute lookup and the local-name
//! and same-type checks by namespace, and the form states `:disabled`, `:enabled`, `:read-write`
//! and `:read-only`. It also answers the state names that the tree evaluates, such as
//! `:checked`, `:valid` and `:open`. The tests of these sit in the same file.

use std::borrow::Cow;

use super::{Node, PseudoClass};
use inca_node::form::{self, is_actually_disabled, is_enabled, is_read_only_control};

impl<'t> Node<'t> {
    /// An HTML `input` or `textarea` that is neither `readonly` nor a disabled form control.
    fn is_editable(&self) -> bool {
        self.node.text_control().is_some() && !is_read_only_control(self.tree, self.node.id())
    }

    /// The value of the attribute `name`. An element outside the HTML namespace finds the key
    /// without ASCII case.
    pub(super) fn attribute(&self, name: &str) -> Option<Cow<'t, str>> {
        let attributes = self.node.attributes();
        let value = if self.node.in_html_namespace() {
            attributes.get(name)
        } else {
            attributes
                .iter()
                .find_map(|(key, value)| key.eq_ignore_ascii_case(name).then_some(value))
        };
        value.map(|value| match value.as_str() {
            Some(text) => Cow::Borrowed(text),
            None => Cow::Owned(value.text()),
        })
    }

    /// Whether the local name of the element is `name`. An element outside the HTML namespace
    /// compares without ASCII case.
    pub(super) fn has_name(&self, name: &str) -> bool {
        if self.node.in_html_namespace() {
            self.node.local_name() == name
        } else {
            self.node.local_name().eq_ignore_ascii_case(name)
        }
    }

    /// Whether `other` has the same namespace and local name.
    pub(super) fn is_same_type_as(&self, other: &Self) -> bool {
        self.node.namespace_uri() == other.node.namespace_uri()
            && self.node.local_name() == other.node.local_name()
    }

    /// Whether the element is in the state `class` of the tree. Any other pseudo-class is false.
    pub(super) fn is_in_state(&self, class: &PseudoClass) -> bool {
        let id = self.node.id();
        match class {
            PseudoClass::Disabled => is_actually_disabled(self.tree, id),
            PseudoClass::Enabled => is_enabled(self.tree, id),
            PseudoClass::ReadWrite => self.is_editable(),
            PseudoClass::ReadOnly => self.node.in_html_namespace() && !self.is_editable(),
            PseudoClass::Checked => form::is_checked(self.tree, id),
            PseudoClass::Indeterminate => form::is_indeterminate(self.tree, id),
            PseudoClass::Default => form::is_default(self.tree, id),
            PseudoClass::Required => form::is_required(self.tree, id),
            PseudoClass::Optional => form::is_optional(self.tree, id),
            PseudoClass::PlaceholderShown => form::is_placeholder_shown(self.tree, id),
            PseudoClass::Valid => form::is_valid(self.tree, id),
            PseudoClass::Invalid => form::is_invalid(self.tree, id),
            PseudoClass::UserValid => form::is_user_valid(self.tree, id),
            PseudoClass::UserInvalid => form::is_user_invalid(self.tree, id),
            PseudoClass::InRange => form::is_in_range(self.tree, id),
            PseudoClass::OutOfRange => form::is_out_of_range(self.tree, id),
            PseudoClass::Open => self.tree.is_open(id),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::*;
    use inca_node::tree::{NodeId, SelectPopup};
    use rstest::rstest;

    #[rstest]
    #[case::with_its_popup(true, true)]
    #[case::without_its_popup(false, false)]
    fn open_matches_a_select_by_its_popup(#[case] popup: bool, #[case] expected: bool) {
        let mut f = Fixture::new();
        let node = f.add(f.root, "select", "n");
        f.attr(node, "open", "");
        f.tree.set_popup(popup.then_some(SelectPopup {
            select: node,
            highlighted: None,
            pending: None,
        }));

        assert_eq!(f.matches(node, ":open"), expected);
    }

    #[rstest]
    #[case::defined("div", ":defined", true)]
    #[case::read_only_for_a_div("div", ":read-only", true)]
    #[case::read_write_for_an_input("input", ":read-write", true)]
    #[case::read_only_misses_an_editable_input("input", ":read-only", false)]
    #[case::read_write_for_a_textarea("textarea", ":read-write", true)]
    #[case::read_only_misses_an_editable_textarea("textarea", ":read-only", false)]
    fn an_evaluated_state_matches_by_the_element(
        #[case] tag: &str,
        #[case] selector: &str,
        #[case] expected: bool,
    ) {
        let mut f = Fixture::new();
        let node = f.add(f.root, tag, "n");

        assert_eq!(f.matches(node, selector), expected);
    }

    #[rstest]
    #[case::readonly_input("input", "readonly")]
    #[case::disabled_input("input", "disabled")]
    #[case::readonly_textarea("textarea", "readonly")]
    #[case::disabled_textarea("textarea", "disabled")]
    fn a_text_control_with_a_blocking_attribute_is_read_only(
        #[case] tag: &str,
        #[case] attribute: &str,
    ) {
        let mut f = Fixture::new();
        let control = f.add(f.root, tag, "i");
        f.attr(control, attribute, "");

        assert!(f.matches(control, ":read-only"));
        assert!(!f.matches(control, ":read-write"));
    }

    #[rstest]
    #[case::disabled_button("button", true, ":disabled", true)]
    #[case::disabled_input("input", true, ":disabled", true)]
    #[case::enabled_button("button", false, ":enabled", true)]
    #[case::enabled_input("input", false, ":enabled", true)]
    #[case::disabled_textarea("textarea", true, ":disabled", true)]
    #[case::enabled_textarea("textarea", false, ":enabled", true)]
    #[case::disabled_is_not_enabled("button", true, ":enabled", false)]
    #[case::div_is_not_disabled("div", true, ":disabled", false)]
    #[case::div_is_not_enabled("div", false, ":enabled", false)]
    fn disabled_and_enabled_match_form_controls_only(
        #[case] tag: &str,
        #[case] disabled: bool,
        #[case] selector: &str,
        #[case] expected: bool,
    ) {
        let mut f = Fixture::new();
        let node = f.add(f.root, tag, "n");
        if disabled {
            f.attr(node, "disabled", "");
        }

        assert_eq!(f.matches(node, selector), expected);
    }

    #[test]
    fn an_input_in_a_disabled_fieldset_matches_disabled() {
        let mut f = Fixture::new();
        let fieldset = f.add(f.root, "fieldset", "f");
        f.attr(fieldset, "disabled", "");
        let input = f.add(fieldset, "input", "i");

        assert!(f.matches(input, ":disabled"));
    }

    #[test]
    fn an_option_of_a_disabled_select_matches_disabled() {
        let mut f = Fixture::new();
        let select = f.add(f.root, "select", "s");
        f.attr(select, "disabled", "");
        let node = f.add(select, "option", "n");

        assert!(f.matches(node, ":disabled"));
    }

    #[test]
    fn a_fieldset_without_disabled_matches_enabled() {
        let mut f = Fixture::new();
        let fieldset = f.add(f.root, "fieldset", "f");

        assert!(f.matches(fieldset, ":enabled"));
    }

    #[rstest]
    #[case::disabled(":disabled")]
    #[case::enabled(":enabled")]
    fn a_link_matches_neither_disabled_nor_enabled(#[case] selector: &str) {
        let mut f = Fixture::new();
        let node = f.add(f.root, "a", "n");
        f.attr(node, "href", "u");
        f.attr(node, "disabled", "");

        assert!(!f.matches(node, selector));
    }

    #[rstest]
    #[case::checked("input", &[("type", "checkbox"), ("checked", "")], ":checked")]
    #[case::indeterminate("input", &[("type", "radio")], ":indeterminate")]
    #[case::default("input", &[("type", "checkbox"), ("checked", "")], ":default")]
    #[case::required("input", &[("required", "")], ":required")]
    #[case::optional("input", &[], ":optional")]
    #[case::placeholder_shown("input", &[("placeholder", "x")], ":placeholder-shown")]
    #[case::valid("input", &[], ":valid")]
    #[case::invalid("input", &[("required", "")], ":invalid")]
    #[case::in_range("input", &[("type", "number"), ("min", "1")], ":in-range")]
    fn a_form_state_name_matches_by_the_tree_state(
        #[case] tag: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] selector: &str,
    ) {
        let mut f = Fixture::new();
        let node = f.add(f.root, tag, "n");
        for &(key, value) in attributes {
            f.attr(node, key, value);
        }

        assert!(f.matches(node, selector));
    }

    #[test]
    fn default_matches_the_first_submit_button_and_not_checked() {
        let mut f = Fixture::new();
        let form = f.add(f.root, "form", "f");
        let button = f.add(form, "button", "b");

        assert!(f.matches(button, ":default"));
        assert!(!f.matches(button, ":checked"));
    }

    #[test]
    fn out_of_range_matches_a_value_past_the_limit() {
        let mut f = Fixture::new();
        let node = f.add(f.root, "input", "n");
        f.attr(node, "type", "number");
        f.attr(node, "max", "5");
        f.tree.set_control_value(node, "9", false);

        assert!(f.matches(node, ":out-of-range"));
        assert!(!f.matches(node, ":in-range"));
    }

    #[rstest]
    #[case::user_valid(":user-valid", false)]
    #[case::user_invalid(":user-invalid", true)]
    fn user_validity_names_match_once_the_user_validity_is_set(
        #[case] selector: &str,
        #[case] required: bool,
    ) {
        let mut f = Fixture::new();
        let node = f.add(f.root, "input", "n");
        if required {
            f.attr(node, "required", "");
        }
        assert!(!f.matches(node, selector));

        f.tree.set_user_validity(node, true);

        assert!(f.matches(node, selector));
    }

    #[rstest]
    #[case::required(":required")]
    #[case::optional(":optional")]
    fn an_svg_input_matches_neither_required_nor_optional(#[case] selector: &str) {
        let mut f = Fixture::new();
        let node = add_ns(&mut f, SVG, "input");
        f.tree.set_attribute(node, "required", "").unwrap();

        assert!(!f.matches(node, selector));
    }

    /// An element of `namespace` named `local_name` under the root.
    fn add_ns(f: &mut Fixture, namespace: &str, local_name: &str) -> NodeId {
        let id = f
            .tree
            .create_element_ns(Some(namespace), None, local_name)
            .unwrap();
        f.tree.append_child(f.root, id).unwrap();
        id
    }

    #[rstest]
    #[case::type_name("foreignobject", "foreignObject")]
    #[case::attribute_name("[viewbox]", "svg")]
    fn a_name_in_another_namespace_ignores_case(#[case] selector: &str, #[case] local: &str) {
        let mut f = Fixture::new();
        let node = add_ns(&mut f, SVG, local);
        f.tree.set_attribute(node, "viewBox", "0 0 1 1").unwrap();

        assert!(f.matches(node, selector));
    }

    #[test]
    fn an_html_name_with_another_case_matches_no_type_selector() {
        let mut f = Fixture::new();
        let node = add_ns(&mut f, HTML, "DIV");

        assert!(!f.matches(node, "div"));
    }

    #[test]
    fn an_html_attribute_name_is_compared_exactly() {
        let mut f = Fixture::new();
        let node = add_ns(&mut f, HTML, "div");
        f.tree.set_attribute(node, "viewBox", "1").unwrap();

        assert!(!f.matches(node, "[viewbox]"));
    }

    #[test]
    fn an_html_a_and_an_svg_a_are_of_different_types() {
        let mut f = Fixture::new();
        let html = add_ns(&mut f, HTML, "a");
        let svg = add_ns(&mut f, SVG, "a");

        assert!(!f.matches(html, "a:nth-of-type(2)"));
        assert!(!f.matches(svg, "a:nth-of-type(2)"));
    }

    #[rstest]
    #[case::enabled("button", ":enabled")]
    #[case::read_write("input", ":read-write")]
    #[case::read_only_input("input", ":read-only")]
    #[case::read_only_a("a", ":read-only")]
    fn an_svg_element_matches_no_form_state(#[case] local: &str, #[case] selector: &str) {
        let mut f = Fixture::new();
        let node = add_ns(&mut f, SVG, local);

        assert!(!f.matches(node, selector));
    }

    #[test]
    fn an_svg_input_with_a_disabled_attribute_is_not_disabled() {
        let mut f = Fixture::new();
        let node = add_ns(&mut f, SVG, "input");
        f.tree.set_attribute(node, "disabled", "").unwrap();

        assert!(!f.matches(node, ":disabled"));
    }
}
