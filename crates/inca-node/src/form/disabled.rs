// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The disabled concepts of HTML: a form control is disabled, an element is actually disabled, an
//! option is disabled, and a control is read-only for the user.

use super::options::nearest_ancestor_select;
use crate::tree::{NodeId, VirtualNode, VirtualTree};

/// The elements that `:disabled` and `:enabled` can match.
const DISABLEABLE: [&str; 7] = [
    "button", "input", "select", "textarea", "optgroup", "option", "fieldset",
];

fn has(node: &VirtualNode, name: &str) -> bool {
    node.attributes().contains_key(name)
}

/// Whether `id` is a descendant of a `fieldset` with `disabled` and not of that `fieldset`'s first
/// `legend` child.
fn in_disabled_fieldset(tree: &VirtualTree, id: NodeId) -> bool {
    let is_legend =
        |&sibling: &NodeId| tree.get(sibling).is_some_and(|node| node.is_html("legend"));
    tree.ancestors(id)
        .zip(tree.ancestors(id).skip(1))
        .any(|(child, ancestor)| {
            tree.get(ancestor).is_some_and(|parent| {
                parent.is_html("fieldset")
                    && has(parent, "disabled")
                    && parent.children().iter().copied().find(is_legend) != Some(child)
            })
        })
}

/// Whether `id` is a disabled form control: a `button`, `input`, `select` or `textarea` with
/// `disabled`, or inside a `fieldset` with `disabled` outside its first `legend` child.
#[must_use]
pub fn is_disabled(tree: &VirtualTree, id: NodeId) -> bool {
    let Some(node) = tree.get(id) else {
        return false;
    };
    ["button", "input", "select", "textarea"]
        .into_iter()
        .any(|name| node.is_html(name))
        && (has(node, "disabled") || in_disabled_fieldset(tree, id))
}

/// Whether the `option` `id` is disabled: it has `disabled`, or its nearest `optgroup` above it
/// has, with no `select`, `hr`, `datalist` or `option` between them.
pub(crate) fn is_option_disabled(tree: &VirtualTree, id: NodeId) -> bool {
    tree.get(id).is_some_and(|option| has(option, "disabled"))
        || tree
            .ancestors(id)
            .skip(1)
            .find_map(|ancestor| {
                let node = tree.get(ancestor)?;
                if node.is_html("optgroup") {
                    return Some(has(node, "disabled"));
                }
                ["select", "hr", "datalist", "option"]
                    .into_iter()
                    .any(|name| node.is_html(name))
                    .then_some(false)
            })
            .unwrap_or(false)
}

/// Whether the `select` that holds `id` as an option or option group is disabled.
fn in_disabled_select(tree: &VirtualTree, id: NodeId) -> bool {
    nearest_ancestor_select(tree, id).is_some_and(|select| is_disabled(tree, select))
}

/// Whether `id` is actually disabled, which makes it match `:disabled`: a disabled form control, an
/// `optgroup` or `option` that is disabled or sits in a disabled `select`, or a disabled
/// `fieldset`.
#[must_use]
pub fn is_actually_disabled(tree: &VirtualTree, id: NodeId) -> bool {
    let Some(node) = tree.get(id) else {
        return false;
    };
    let Some(tag) = DISABLEABLE.into_iter().find(|name| node.is_html(name)) else {
        return false;
    };
    match tag {
        "optgroup" => has(node, "disabled") || in_disabled_select(tree, id),
        "option" => is_option_disabled(tree, id) || in_disabled_select(tree, id),
        "fieldset" => has(node, "disabled") || in_disabled_fieldset(tree, id),
        _ => is_disabled(tree, id),
    }
}

/// Whether `id` is enabled, which makes it match `:enabled`: an element that `:disabled` can match
/// and is not actually disabled.
#[must_use]
pub fn is_enabled(tree: &VirtualTree, id: NodeId) -> bool {
    tree.get(id)
        .is_some_and(|node| DISABLEABLE.into_iter().any(|name| node.is_html(name)))
        && !is_actually_disabled(tree, id)
}

/// Whether `id` has `readonly` or is a disabled form control, so a user cannot change its text.
#[must_use]
pub fn is_read_only_control(tree: &VirtualTree, id: NodeId) -> bool {
    tree.get(id).is_some_and(|node| has(node, "readonly")) || is_disabled(tree, id)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{is_actually_disabled, is_disabled, is_enabled, is_read_only_control};
    use crate::tests::{Fixture, HTML, SVG};
    use crate::tree::{NodeId, VirtualTree};
    use rstest::rstest;

    /// A `fieldset` with `disabled` in a tree.
    struct Sheet {
        fixture: Fixture,
        fieldset: NodeId,
    }

    impl Sheet {
        fn new() -> Self {
            let mut fixture = Fixture::new();
            let fieldset = fixture.add(fixture.root, "fieldset", "f");
            fixture
                .tree
                .set_attribute(fieldset, "disabled", true)
                .unwrap();
            Self { fixture, fieldset }
        }

        fn button_in(&mut self, parent: NodeId) -> NodeId {
            self.fixture.add(parent, "button", "b")
        }
    }

    #[rstest]
    #[case::button("button")]
    #[case::input("input")]
    #[case::select("select")]
    #[case::textarea("textarea")]
    fn a_form_control_with_disabled_is_disabled(#[case] tag: &str) {
        let mut fixture = Fixture::new();
        let id = fixture.add(fixture.root, tag, "x");
        assert!(!is_disabled(&fixture.tree, id));
        fixture.tree.set_attribute(id, "disabled", true).unwrap();

        assert!(is_disabled(&fixture.tree, id));
    }

    #[test]
    fn a_control_in_a_disabled_fieldset_is_disabled() {
        let mut sheet = Sheet::new();
        let button = sheet.button_in(sheet.fieldset);

        assert!(is_disabled(&sheet.fixture.tree, button));
    }

    #[test]
    fn a_control_in_the_first_legend_of_a_disabled_fieldset_is_not_disabled() {
        let mut sheet = Sheet::new();
        let legend = sheet.fixture.add(sheet.fieldset, "legend", "l");
        let button = sheet.button_in(legend);

        assert!(!is_disabled(&sheet.fixture.tree, button));
    }

    #[test]
    fn a_control_in_a_second_legend_of_a_disabled_fieldset_is_disabled() {
        let mut sheet = Sheet::new();
        sheet.fixture.add(sheet.fieldset, "legend", "l");
        let second = sheet.fixture.add(sheet.fieldset, "legend", "m");
        let button = sheet.button_in(second);

        assert!(is_disabled(&sheet.fixture.tree, button));
    }

    #[test]
    fn a_div_with_disabled_is_not_disabled() {
        let mut fixture = Fixture::new();
        let div = fixture.add(fixture.root, "div", "d");
        fixture.tree.set_attribute(div, "disabled", true).unwrap();

        assert!(!is_disabled(&fixture.tree, div));
    }

    #[rstest]
    #[case::is_disabled(is_disabled)]
    #[case::is_actually_disabled(is_actually_disabled)]
    #[case::is_enabled(is_enabled)]
    fn an_unknown_id_fails_every_disabled_check(#[case] check: fn(&VirtualTree, NodeId) -> bool) {
        let fixture = Fixture::new();

        assert!(!check(&fixture.tree, 999));
    }

    /// Whether the node that `build` adds to a fresh tree is actually disabled.
    fn actually_disabled(build: impl FnOnce(&mut Fixture) -> NodeId) -> bool {
        let mut fixture = Fixture::new();
        let id = build(&mut fixture);
        is_actually_disabled(&fixture.tree, id)
    }

    fn disabled(fixture: &mut Fixture, tag: &str, parent: NodeId) -> NodeId {
        let id = fixture.add(parent, tag, "d");
        fixture.tree.set_attribute(id, "disabled", true).unwrap();
        id
    }

    #[test]
    fn an_optgroup_with_disabled_is_actually_disabled() {
        assert!(actually_disabled(|fixture| {
            let select = fixture.add(fixture.root, "select", "s");
            disabled(fixture, "optgroup", select)
        }));
    }

    #[rstest]
    #[case::optgroup("optgroup")]
    #[case::option("option")]
    fn an_optgroup_and_an_option_in_a_disabled_select_are_actually_disabled(#[case] tag: &str) {
        assert!(actually_disabled(|fixture| {
            let select = disabled(fixture, "select", fixture.root);
            fixture.add(select, tag, "x")
        }));
    }

    #[test]
    fn an_option_with_disabled_is_actually_disabled() {
        assert!(actually_disabled(|fixture| {
            let select = fixture.add(fixture.root, "select", "s");
            disabled(fixture, "option", select)
        }));
    }

    #[test]
    fn an_option_in_a_disabled_optgroup_is_actually_disabled() {
        assert!(actually_disabled(|fixture| {
            let select = fixture.add(fixture.root, "select", "s");
            let group = disabled(fixture, "optgroup", select);
            fixture.add(group, "option", "x")
        }));
    }

    #[test]
    fn an_option_in_a_datalist_of_a_disabled_optgroup_is_not_actually_disabled() {
        assert!(!actually_disabled(|fixture| {
            let select = fixture.add(fixture.root, "select", "s");
            let group = disabled(fixture, "optgroup", select);
            let list = fixture.add(group, "datalist", "l");
            fixture.add(list, "option", "x")
        }));
    }

    #[test]
    fn an_option_in_a_datalist_of_a_disabled_select_is_not_actually_disabled() {
        assert!(!actually_disabled(|fixture| {
            let select = disabled(fixture, "select", fixture.root);
            let list = fixture.add(select, "datalist", "l");
            fixture.add(list, "option", "x")
        }));
    }

    #[test]
    fn an_option_in_a_second_optgroup_of_a_disabled_select_is_not_actually_disabled() {
        assert!(!actually_disabled(|fixture| {
            let select = disabled(fixture, "select", fixture.root);
            let outer = fixture.add(select, "optgroup", "o");
            let inner = fixture.add(outer, "optgroup", "i");
            fixture.add(inner, "option", "x")
        }));
    }

    #[test]
    fn a_fieldset_with_disabled_is_actually_disabled() {
        assert!(actually_disabled(|fixture| disabled(
            fixture,
            "fieldset",
            fixture.root
        )));
    }

    #[test]
    fn a_fieldset_in_a_disabled_fieldset_is_actually_disabled_outside_its_first_legend() {
        let mut sheet = Sheet::new();
        let legend = sheet.fixture.add(sheet.fieldset, "legend", "l");
        let in_legend = sheet.fixture.add(legend, "fieldset", "i");
        let outside = sheet.fixture.add(sheet.fieldset, "fieldset", "o");

        assert!(!is_actually_disabled(&sheet.fixture.tree, in_legend));
        assert!(is_actually_disabled(&sheet.fixture.tree, outside));
    }

    #[rstest]
    #[case::button("button")]
    #[case::input("input")]
    #[case::select("select")]
    #[case::textarea("textarea")]
    #[case::optgroup("optgroup")]
    #[case::option("option")]
    #[case::fieldset("fieldset")]
    fn an_element_matches_enabled_until_it_has_disabled(#[case] tag: &str) {
        let mut fixture = Fixture::new();
        let id = fixture.add(fixture.root, tag, "x");
        assert!(is_enabled(&fixture.tree, id));
        fixture.tree.set_attribute(id, "disabled", true).unwrap();

        assert!(!is_enabled(&fixture.tree, id));
    }

    #[rstest]
    #[case::svg_button(Some(SVG), "button")]
    #[case::svg_input(Some(SVG), "input")]
    #[case::html_div(Some(HTML), "div")]
    fn an_element_outside_the_enabled_list_does_not_match_enabled(
        #[case] namespace: Option<&str>,
        #[case] tag: &str,
    ) {
        let mut fixture = Fixture::new();
        let id = fixture
            .tree
            .create_element_ns(namespace, None, tag)
            .unwrap();

        assert!(!is_enabled(&fixture.tree, id));
    }

    #[rstest]
    #[case::readonly("readonly", true)]
    #[case::plain("class", false)]
    fn a_control_is_read_only_by_its_readonly_attribute(
        #[case] attribute: &str,
        #[case] want: bool,
    ) {
        let mut fixture = Fixture::new();
        let id = fixture.add(fixture.root, "input", "x");
        fixture.tree.set_attribute(id, attribute, true).unwrap();

        assert_eq!(is_read_only_control(&fixture.tree, id), want);
    }

    #[test]
    fn a_control_in_a_disabled_fieldset_is_read_only() {
        let mut sheet = Sheet::new();
        let button = sheet.button_in(sheet.fieldset);

        assert!(is_read_only_control(&sheet.fixture.tree, button));
    }
}
