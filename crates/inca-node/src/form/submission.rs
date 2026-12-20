// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The rules of form submission, reset and activation over the tree.

use super::disabled::is_disabled;
use super::kind::{Trigger, input_kind};
use super::owner::{default_button, form_owner, is_submit_button};
use crate::tree::{NodeId, VirtualNode, VirtualTree};

/// What Enter in a field does to its form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Implicit {
    /// Click the default button.
    Click(NodeId),
    /// Submit the form from itself.
    Submit(NodeId),
}

/// The elements named in `names` whose form owner is `form`, in tree order.
fn owned(tree: &VirtualTree, form: NodeId, names: &[&str]) -> Vec<NodeId> {
    let Ok(root) = tree.root_of(form) else {
        return Vec::new();
    };
    tree.subtree(root)
        .into_iter()
        .filter(|&id| {
            tree.get(id)
                .is_some_and(|node| names.iter().any(|&name| node.is_html(name)))
                && form_owner(tree, id) == Some(form)
        })
        .collect()
}

/// The submittable elements of `form` in tree order.
#[must_use]
pub fn submittable_elements(tree: &VirtualTree, form: NodeId) -> Vec<NodeId> {
    owned(tree, form, &["button", "input", "select", "textarea"])
}

/// The resettable elements of `form` in tree order.
#[must_use]
pub fn resettable_elements(tree: &VirtualTree, form: NodeId) -> Vec<NodeId> {
    owned(tree, form, &["input", "output", "select", "textarea"])
}

/// Whether a submission of `form` by `submitter`, a submit button or `form` itself, skips
/// constraint validation.
#[must_use]
pub fn no_validate(tree: &VirtualTree, form: NodeId, submitter: NodeId) -> bool {
    let has = |id, name| {
        tree.get(id)
            .is_some_and(|node| node.attributes().contains_key(name))
    };
    (is_submit_button(tree, submitter) && has(submitter, "formnovalidate"))
        || has(form, "novalidate")
}

/// What Enter in the `input` `field` does to its form owner, `None` when it does nothing.
#[must_use]
pub fn implicit_submission(tree: &VirtualTree, field: NodeId) -> Option<Implicit> {
    let node = tree.get(field).filter(|node| node.is_html("input"))?;
    let trigger = input_kind(node).implicit_trigger();
    if trigger == Trigger::None {
        return None;
    }
    let form = form_owner(tree, field)?;
    if let Some(button) = default_button(tree, form) {
        return (!is_disabled(tree, button)).then_some(Implicit::Click(button));
    }
    let blocking = || {
        owned(tree, form, &["input"])
            .into_iter()
            .filter(|&id| {
                tree.get(id)
                    .is_some_and(|node| input_kind(node).blocks_implicit_submission())
            })
            .count()
    };
    (trigger == Trigger::Full && blocking() <= 1).then_some(Implicit::Submit(form))
}

/// Whether a `click` on `node` has an activation behavior.
#[must_use]
pub fn has_activation_behavior(node: &VirtualNode) -> bool {
    node.is_link()
        || (node.is_html("area") && node.attributes().contains_key("href"))
        || ["input", "button", "label", "summary"]
            .into_iter()
            .any(|name| node.is_html(name))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::tests::{SVG, page};

    #[rstest]
    #[case::input("input", &[], true)]
    #[case::hidden_input("input", &["type"], true)]
    #[case::button("button", &[], true)]
    #[case::label("label", &[], true)]
    #[case::summary("summary", &[], true)]
    #[case::a_with_href("a", &["href"], true)]
    #[case::area_with_href("area", &["href"], true)]
    #[case::a_without_href("a", &[], false)]
    #[case::area_without_href("area", &[], false)]
    #[case::div("div", &[], false)]
    fn activation_behavior_follows_the_element(
        #[case] local_name: &str,
        #[case] attributes: &[&str],
        #[case] want: bool,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_node(local_name).unwrap();
        for name in attributes {
            tree.set_attribute(id, *name, "hidden").unwrap();
        }

        assert_eq!(has_activation_behavior(tree.get(id).unwrap()), want);
    }

    #[test]
    fn an_svg_a_with_xlink_href_has_activation_behavior() {
        let mut tree = VirtualTree::new();
        let id = tree.create_element_ns(Some(SVG), None, "a").unwrap();
        tree.set_attribute(id, "xlink:href", "u").unwrap();

        assert!(has_activation_behavior(tree.get(id).unwrap()));
    }

    #[rstest]
    #[case::default_button(
        "<form><input id=a><button id=b></button></form>",
        Some(("click", "b"))
    )]
    #[case::disabled_default_button(
        "<form><input id=a><button disabled></button><button></button></form>",
        None
    )]
    #[case::one_blocking_field("<form id=f><input id=a></form>", Some(("submit", "f")))]
    #[case::two_blocking_fields("<form><input id=a><input type=password></form>", None)]
    #[case::number_beside_date("<form><input id=a type=number><input type=date></form>", None)]
    #[case::date_beside_number("<form><input type=number><input id=a type=date></form>", None)]
    #[case::number_alone(
        "<form id=f><input id=a type=number></form>",
        Some(("submit", "f"))
    )]
    #[case::date_alone("<form><input id=a type=date></form>", None)]
    #[case::range_alone("<form><input id=a type=range></form>", None)]
    #[case::checkbox_alone("<form><input id=a type=checkbox></form>", None)]
    #[case::range_beside_a_text_field(
        "<form id=f><input id=a><input type=range></form>",
        Some(("submit", "f"))
    )]
    #[case::checkbox_beside_a_text_field(
        "<form id=f><input id=a><input type=checkbox></form>",
        Some(("submit", "f"))
    )]
    #[case::checkbox_with_a_default_button(
        "<form><input id=a type=checkbox><button id=b></button></form>",
        Some(("click", "b"))
    )]
    #[case::submit_input_with_a_default_button(
        "<form><button></button><input id=a type=submit></form>",
        None
    )]
    #[case::no_form_owner("<input id=a><button></button>", None)]
    #[case::not_an_input("<form><textarea id=a></textarea></form>", None)]
    fn implicit_submission_clicks_the_default_button_or_submits(
        #[case] markup: &str,
        #[case] want: Option<(&str, &str)>,
    ) {
        let page = page(markup);
        let want = want.map(|(action, id)| match action {
            "click" => Implicit::Click(page.id(id)),
            _ => Implicit::Submit(page.id(id)),
        });

        assert_eq!(implicit_submission(&page.tree, page.id("a")), want);
    }

    #[rstest]
    #[case::formnovalidate("<form id=f><button id=a formnovalidate></button></form>", "a", true)]
    #[case::novalidate_form("<form id=f novalidate><button id=a></button></form>", "a", true)]
    #[case::neither("<form id=f><button id=a></button></form>", "a", false)]
    #[case::from_a_novalidate_form("<form id=f novalidate></form>", "f", true)]
    #[case::from_a_plain_form("<form id=f></form>", "f", false)]
    #[case::formnovalidate_on_the_form("<form id=f formnovalidate></form>", "f", false)]
    fn no_validate_reads_the_submitter_and_the_form(
        #[case] markup: &str,
        #[case] submitter: &str,
        #[case] want: bool,
    ) {
        let page = page(markup);

        assert_eq!(
            no_validate(&page.tree, page.id("f"), page.id(submitter)),
            want
        );
    }

    #[rstest]
    #[case::submittable(submittable_elements, &["a", "b", "c", "d", "e"])]
    #[case::resettable(resettable_elements, &["a", "c", "d", "e", "o"])]
    fn the_elements_of_a_form_are_listed_in_tree_order(
        #[case] list: fn(&VirtualTree, NodeId) -> Vec<NodeId>,
        #[case] want: &[&str],
    ) {
        let page = page(
            "<input id=a form=f><form id=f><button id=b></button><input id=c type=hidden>\
             <select id=d></select><textarea id=e></textarea><output id=o></output>\
             <div></div><input form=other></form><form id=other></form>",
        );
        let want: Vec<NodeId> = want.iter().map(|id| page.id(id)).collect();

        assert_eq!(list(&page.tree, page.id("f")), want);
    }
}
