// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The form owner of a control, its radio button group, the submit and reset buttons and the
//! default button of a form.

use std::rc::Rc;

use super::kind::{InputKind, input_kind};
use super::options::{is_checked, nearest_ancestor_select};
use crate::tree::{AttributeValue, NodeId, VirtualNode, VirtualTree};

/// The form owner of `id`: the first element of the same tree with the id the `form` attribute
/// names when that is a `form`, else none, and without the attribute the nearest `form` ancestor.
#[must_use]
pub fn form_owner(tree: &VirtualTree, id: NodeId) -> Option<NodeId> {
    {
        let mut memo = tree.validity.borrow_mut();
        memo.sync(tree.generation());
        if let Some(&owner) = memo.owners.get(&id) {
            return owner;
        }
    }
    let owner = owner_of(tree, id);
    tree.validity.borrow_mut().owners.insert(id, owner);
    owner
}

/// The form owner of `id`, looked up in the tree.
fn owner_of(tree: &VirtualTree, id: NodeId) -> Option<NodeId> {
    let node = tree.get(id)?;
    if let Some(name) = node.attributes().get("form") {
        #[cfg(test)]
        tree.form_searches.set(tree.form_searches.get() + 1);
        let name = name.text();
        let root = tree.root_of(id).ok()?;
        return tree
            .elements_with_ids(root, &[name.as_str()])
            .first()
            .copied()
            .filter(|&first| {
                tree.get(first)
                    .is_some_and(|element| element.is_html("form"))
            });
    }
    tree.ancestors(id)
        .skip(1)
        .find(|&ancestor| tree.get(ancestor).is_some_and(|node| node.is_html("form")))
}

/// The form owner of the `select` of the `option` `id`, none without one.
#[must_use]
pub fn option_form_owner(tree: &VirtualTree, id: NodeId) -> Option<NodeId> {
    nearest_ancestor_select(tree, id).and_then(|select| form_owner(tree, select))
}

/// Whether `node` is a Radio `input`.
pub(super) fn is_radio(node: &VirtualNode) -> bool {
    node.is_html("input") && input_kind(node) == InputKind::Radio
}

/// The radio button group of the Radio `id` in tree order: the Radio `input`s of the same tree and
/// form owner with the same non-empty `name`. A Radio without a name is alone.
#[must_use]
pub fn radio_group(tree: &VirtualTree, id: NodeId) -> Vec<NodeId> {
    radio_group_shared(tree, id).to_vec()
}

/// The radio button group of `id` as [`radio_group`] lists it, shared by every member until the
/// tree changes.
pub(super) fn radio_group_shared(tree: &VirtualTree, id: NodeId) -> Rc<Vec<NodeId>> {
    let name = tree
        .get(id)
        .and_then(|node| node.attributes().get("name"))
        .map(AttributeValue::text)
        .filter(|name| !name.is_empty());
    let (Some(name), Ok(root)) = (name, tree.root_of(id)) else {
        return Rc::new(vec![id]);
    };
    let owner = form_owner(tree, id);
    let key = (root, owner, name);
    {
        let mut memo = tree.validity.borrow_mut();
        memo.sync(tree.generation());
        if let Some(group) = memo.radio_groups.get(&key) {
            return Rc::clone(group);
        }
    }
    let group: Rc<Vec<NodeId>> = Rc::new(
        tree.subtree(root)
            .into_iter()
            .filter(|&member| {
                tree.get(member).is_some_and(|node| {
                    is_radio(node)
                        && node
                            .attributes()
                            .get("name")
                            .is_some_and(|value| value.text() == key.2)
                }) && form_owner(tree, member) == owner
            })
            .collect(),
    );
    tree.validity
        .borrow_mut()
        .radio_groups
        .insert(key, Rc::clone(&group));
    group
}

/// The group of a connected Radio with a name: its form owner and its `name`.
pub type RadioKey = (Option<NodeId>, String);

/// The key of the radio button group of `id`, `None` for any node but a connected Radio `input`
/// with a non-empty `name`.
#[must_use]
pub fn radio_key(tree: &VirtualTree, id: NodeId) -> Option<RadioKey> {
    let node = tree.get(id).filter(|node| is_radio(node))?;
    let name = node.attributes().get("name").map(AttributeValue::text)?;
    (!name.is_empty() && tree.is_connected(id)).then(|| (form_owner(tree, id), name))
}

/// Whether the `type` of the `button` `node` is the keyword `keyword`, in any ASCII case.
fn button_type_is(node: &VirtualNode, keyword: &str) -> bool {
    node.attributes()
        .get("type")
        .is_some_and(|kind| kind.text().eq_ignore_ascii_case(keyword))
}

/// Whether `id` is a submit button: an `input` in the Submit or Image state, or a `button` of the
/// submit type. A `button` with no usable `type` is one when it has neither `command` nor
/// `commandfor` and its parent is no `select`.
#[must_use]
pub fn is_submit_button(tree: &VirtualTree, id: NodeId) -> bool {
    let Some(node) = tree.get(id) else {
        return false;
    };
    if !node.is_html("button") {
        return node.is_html("input")
            && matches!(input_kind(node), InputKind::Submit | InputKind::Image);
    }
    if button_type_is(node, "submit") {
        return true;
    }
    let has = |name| node.attributes().contains_key(name);
    !button_type_is(node, "reset")
        && !button_type_is(node, "button")
        && !has("command")
        && !has("commandfor")
        && !node
            .parent()
            .and_then(|parent| tree.get(parent))
            .is_some_and(|parent| parent.is_html("select"))
}

/// Whether `node` is a reset button: a `button` of the reset type, or an `input` in the Reset
/// state.
#[must_use]
pub fn is_reset_button(node: &VirtualNode) -> bool {
    if node.is_html("button") {
        return button_type_is(node, "reset");
    }
    node.is_html("input") && input_kind(node) == InputKind::Reset
}

/// The default button of the `form`: the first submit button in tree order whose form owner it is.
#[must_use]
pub fn default_button(tree: &VirtualTree, form: NodeId) -> Option<NodeId> {
    {
        let mut memo = tree.validity.borrow_mut();
        memo.sync(tree.generation());
        if let Some(&button) = memo.default_buttons.get(&form) {
            return button;
        }
    }
    let button = tree.root_of(form).ok().and_then(|root| {
        tree.subtree(root).into_iter().find(|&button| {
            is_submit_button(tree, button) && form_owner(tree, button) == Some(form)
        })
    });
    tree.validity
        .borrow_mut()
        .default_buttons
        .insert(form, button);
    button
}

/// Whether `id` is indeterminate: a Checkbox `input` with the indeterminateness, a Radio `input`
/// whose group has no checked member, or a `progress` without a `value`.
#[must_use]
pub fn is_indeterminate(tree: &VirtualTree, id: NodeId) -> bool {
    let Some(node) = tree.get(id) else {
        return false;
    };
    if node.is_html("progress") {
        return !node.attributes().contains_key("value");
    }
    if !is_radio(node) {
        return node.is_html("input")
            && input_kind(node) == InputKind::Checkbox
            && tree.indeterminate(id);
    }
    let group = radio_group_shared(tree, id);
    let first = group[0];
    {
        let mut memo = tree.validity.borrow_mut();
        memo.sync(tree.generation());
        if let Some(&known) = memo.indeterminate_groups.get(&first) {
            return known;
        }
    }
    let none_checked = !group.iter().any(|&member| is_checked(tree, member));
    tree.validity
        .borrow_mut()
        .indeterminate_groups
        .insert(first, none_checked);
    none_checked
}

/// Whether `id` is a default: the default button of its form owner, a Checkbox or Radio `input`
/// with `checked`, or an `option` with `selected`.
#[must_use]
pub fn is_default(tree: &VirtualTree, id: NodeId) -> bool {
    let Some(node) = tree.get(id) else {
        return false;
    };
    let has = |name| node.attributes().contains_key(name);
    if node.is_html("option") {
        return has("selected");
    }
    if node.is_html("input") && input_kind(node).checkedness_applies() {
        return has("checked");
    }
    is_submit_button(tree, id)
        && form_owner(tree, id).is_some_and(|form| default_button(tree, form) == Some(id))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::page;
    use rstest::rstest;

    #[rstest]
    #[case::alone("<input id=a type=radio>", "a", true)]
    #[case::named_group_with_none_checked(
        "<input id=a type=radio name=g><input type=radio name=g>",
        "a",
        true
    )]
    #[case::group_with_a_checked_member(
        "<input id=a type=radio name=g><input type=radio name=g checked>",
        "a",
        false
    )]
    #[case::group_with_a_checked_member_beside_a_disabled_one(
        "<input id=a type=radio name=g disabled><input type=radio name=g checked>",
        "a",
        false
    )]
    #[case::checked_in_another_group(
        "<input id=a type=radio name=g><input type=radio name=h checked>",
        "a",
        true
    )]
    #[case::names_are_case_sensitive(
        "<input id=a type=radio name=a><input type=radio name=A checked>",
        "a",
        true
    )]
    #[case::checked_under_another_form(
        "<form><input id=a type=radio name=g></form><form><input type=radio name=g checked></form>",
        "a",
        true
    )]
    #[case::checked_in_a_template(
        "<input id=a type=radio name=g><template><input type=radio name=g checked></template>",
        "a",
        true
    )]
    #[case::progress_without_a_value("<progress id=a>", "a", true)]
    #[case::progress_with_a_value("<progress id=a value=0>", "a", false)]
    #[case::checkbox("<input id=a type=checkbox>", "a", false)]
    fn is_indeterminate_reads_the_radio_group_and_the_progress_value(
        #[case] markup: &str,
        #[case] id: &str,
        #[case] want: bool,
    ) {
        let page = page(markup);

        assert_eq!(is_indeterminate(&page.tree, page.id(id)), want);
    }

    #[rstest]
    #[case::first_submit("<form><button id=a></button><button id=b></button></form>", "a", true)]
    #[case::second_submit(
        "<form><button id=a></button><button id=b></button></form>",
        "b",
        false
    )]
    #[case::image_input("<form><input id=a type=image></form>", "a", true)]
    #[case::submit_input_after_a_button(
        "<form><button type=button></button><input id=a type=submit></form>",
        "a",
        true
    )]
    #[case::plain_button("<form><button id=a type=button></button></form>", "a", false)]
    #[case::reset_button("<form><button id=a type=reset></button></form>", "a", false)]
    #[case::without_a_form("<button id=a></button>", "a", false)]
    #[case::checked_checkbox("<input id=a type=checkbox checked>", "a", true)]
    #[case::unchecked_checkbox("<input id=a type=checkbox>", "a", false)]
    #[case::option_with_selected("<option id=a selected>", "a", true)]
    #[case::option_without_selected("<option id=a>", "a", false)]
    fn is_default_matches_the_default_button_and_the_initial_choices(
        #[case] markup: &str,
        #[case] id: &str,
        #[case] want: bool,
    ) {
        let page = page(markup);

        assert_eq!(is_default(&page.tree, page.id(id)), want);
    }

    #[rstest]
    #[case::checkbox("<input id=a type=checkbox>", true)]
    #[case::radio_with_a_checked_member(
        "<input id=a type=radio name=g><input type=radio name=g checked>",
        false
    )]
    #[case::text("<input id=a>", false)]
    fn the_indeterminate_flag_counts_for_a_checkbox_only(#[case] markup: &str, #[case] want: bool) {
        let mut page = page(markup);
        let a = page.id("a");

        page.tree.set_indeterminate(a, true);

        assert_eq!(is_indeterminate(&page.tree, a), want);
    }

    #[rstest]
    #[case::no_type("<button id=a></button>", true)]
    #[case::unknown_type("<button id=a type=bogus></button>", true)]
    #[case::submit_in_capitals("<button id=a type=SUBMIT></button>", true)]
    #[case::submit_with_command("<button id=a type=submit command=x></button>", true)]
    #[case::reset("<button id=a type=reset></button>", false)]
    #[case::button("<button id=a type=Button></button>", false)]
    #[case::command("<button id=a command=x></button>", false)]
    #[case::commandfor("<button id=a commandfor=x></button>", false)]
    #[case::input_submit("<input id=a type=submit>", true)]
    #[case::input_image("<input id=a type=image>", true)]
    #[case::input_reset("<input id=a type=reset>", false)]
    #[case::other_element("<div id=a></div>", false)]
    fn is_submit_button_follows_the_type_and_the_command_attributes(
        #[case] markup: &str,
        #[case] want: bool,
    ) {
        let page = page(markup);

        assert_eq!(is_submit_button(&page.tree, page.id("a")), want);
    }

    /// The parser drops a `button` out of a `select`, so the tree is built by hand.
    #[test]
    fn a_button_with_no_type_in_a_select_is_no_submit_button() {
        let mut f = crate::tests::Fixture::new();
        let select = f.add(f.root, "select", "s");
        let button = f.add(select, "button", "a");

        assert!(!is_submit_button(&f.tree, button));
    }

    #[rstest]
    #[case::button("<button id=a type=RESET></button>", true)]
    #[case::input("<input id=a type=reset>", true)]
    #[case::submit_button("<button id=a></button>", false)]
    #[case::input_submit("<input id=a type=submit>", false)]
    fn is_reset_button_holds_for_the_reset_type(#[case] markup: &str, #[case] want: bool) {
        let page = page(markup);

        assert_eq!(is_reset_button(page.tree.get(page.id("a")).unwrap()), want);
    }

    #[rstest]
    #[case::owned(
        "<form id=f><input id=a type=radio name=g></form>",
        Some((Some("f"), "g"))
    )]
    #[case::without_a_form("<input id=a type=radio name=g>", Some((None, "g")))]
    #[case::no_name("<input id=a type=radio>", None)]
    #[case::empty_name("<input id=a type=radio name=''>", None)]
    #[case::checkbox("<input id=a type=checkbox name=g>", None)]
    fn radio_key_names_the_owner_and_the_name_of_a_radio(
        #[case] markup: &str,
        #[case] want: Option<(Option<&str>, &str)>,
    ) {
        let page = page(markup);
        let want = want.map(|(owner, name)| (owner.map(|id| page.id(id)), name.to_owned()));

        assert_eq!(radio_key(&page.tree, page.id("a")), want);
    }

    #[test]
    fn radio_key_of_a_radio_outside_the_document_is_none() {
        let mut f = crate::tests::Fixture::new();
        let radio = crate::tests::node(&mut f.tree, "input");
        f.tree.set_attribute(radio, "type", "radio").unwrap();
        f.tree.set_attribute(radio, "name", "g").unwrap();

        assert_eq!(radio_key(&f.tree, radio), None);
    }

    #[test]
    fn the_form_attribute_makes_a_button_outside_the_form_its_default_button() {
        let page = page("<form id=f></form><button id=a form=f></button>");

        assert!(is_default(&page.tree, page.id("a")));
        assert_eq!(form_owner(&page.tree, page.id("a")), Some(page.id("f")));
    }

    #[test]
    fn a_form_attribute_that_names_no_form_leaves_no_owner() {
        let page = page("<form><button id=a form=none></button></form>");

        assert_eq!(form_owner(&page.tree, page.id("a")), None);
    }

    /// The `name` of the form that owns the control `id`.
    fn owner_name(page: &crate::tests::Page, id: &str) -> Option<String> {
        let owner = form_owner(&page.tree, page.id(id))?;
        let name = page.tree.get(owner)?.attributes().get("name")?;
        Some(name.text())
    }

    #[test]
    fn a_form_in_a_template_is_not_the_owner_named_by_the_form_attribute() {
        let page = page(
            "<template><form id=f name=inner></form></template><form id=f name=live></form><input id=a form=f>",
        );

        assert_eq!(owner_name(&page, "a").as_deref(), Some("live"));
    }

    #[test]
    fn the_first_element_with_the_id_must_be_the_form_that_the_form_attribute_names() {
        let page = page("<div id=f name=div></div><form id=f name=live></form><input id=a form=f>");

        assert_eq!(owner_name(&page, "a"), None);
    }

    /// The memo is the only trace of the shared read, so the test counts it.
    #[test]
    fn the_radios_of_a_group_read_one_group() {
        let page = page(
            "<input id=a type=radio name=g><input id=b type=radio name=g><input id=c type=radio name=g>",
        );

        for id in ["a", "b", "c"] {
            assert!(is_indeterminate(&page.tree, page.id(id)));
        }

        assert_eq!(page.tree.validity.borrow().radio_groups.len(), 1);
        assert_eq!(page.tree.validity.borrow().indeterminate_groups.len(), 1);
    }

    #[test]
    fn a_name_written_after_a_read_gives_the_new_group() {
        let mut page = page("<input id=a type=radio name=g><input id=b type=radio name=g>");
        let [a, b] = ["a", "b"].map(|id| page.id(id));
        assert_eq!(radio_group(&page.tree, a), [a, b]);

        page.tree.set_attribute(b, "name", "h").unwrap();

        assert_eq!(radio_group(&page.tree, a), [a]);
    }

    #[rstest]
    #[case::named("<input id=a type=radio name=g><input id=b type=radio name=g>")]
    #[case::unnamed("<input id=a type=radio><input id=b type=radio>")]
    fn a_radio_checked_after_a_read_ends_the_indeterminate_state_of_its_group(
        #[case] markup: &str,
    ) {
        let mut page = page(markup);
        let a = page.id("a");
        assert!(is_indeterminate(&page.tree, a));

        page.tree.set_attribute(a, "checked", "").unwrap();

        assert!(!is_indeterminate(&page.tree, a));
    }

    #[test]
    fn a_form_attribute_written_after_a_read_gives_the_new_owner() {
        let mut page = page("<form id=f name=live></form><input id=a>");
        let a = page.id("a");
        assert_eq!(owner_name(&page, "a"), None);

        page.tree.set_attribute(a, "form", "f").unwrap();

        assert_eq!(owner_name(&page, "a").as_deref(), Some("live"));
    }

    #[test]
    fn the_default_button_of_a_form_is_read_once_per_generation() {
        let mut page = page("<form id=f><button id=a></button><button id=b></button></form>");
        let [f, a, b] = ["f", "a", "b"].map(|id| page.id(id));
        assert_eq!(default_button(&page.tree, f), Some(a));
        assert_eq!(default_button(&page.tree, f), Some(a));
        assert_eq!(page.tree.validity.borrow().default_buttons.len(), 1);

        page.tree.set_attribute(a, "type", "button").unwrap();

        assert_eq!(default_button(&page.tree, f), Some(b));
    }

    #[test]
    fn the_radio_group_lists_the_members_in_tree_order() {
        let page = page(
            "<input id=a type=radio name=g><input id=b type=radio name=g><input id=c type=radio name=h>",
        );

        assert_eq!(
            radio_group(&page.tree, page.id("a")),
            [page.id("a"), page.id("b")]
        );
    }

    #[rstest]
    #[case::in_a_select(
        r#"<form id="f"><select><option id="o"></option></select></form>"#,
        Some("f")
    )]
    #[case::in_an_optgroup(
        r#"<form id="f"><select><optgroup><option id="o"></option></optgroup></select></form>"#,
        Some("f")
    )]
    #[case::form_attribute(
        r#"<form id="f"></form><select form="f"><option id="o"></option></select>"#,
        Some("f")
    )]
    #[case::outside_a_select(r#"<form id="f"><option id="o"></option></form>"#, None)]
    fn the_form_owner_of_an_option_is_that_of_its_select(
        #[case] markup: &str,
        #[case] owner: Option<&str>,
    ) {
        let page = page(markup);

        let got = option_form_owner(&page.tree, page.id("o"));

        assert_eq!(got, owner.map(|name| page.id(name)));
    }
}
