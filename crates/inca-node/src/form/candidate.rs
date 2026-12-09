// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The controls that take part in constraint validation and the values they lack.

use super::kind::{InputKind, input_kind};
use super::options::{display_size, displayed_alone, is_checked, options, selected_options};
use super::owner::{is_submit_button, radio_group_shared};
use crate::tree::{AttributeValue, ControlState, NodeId, NodeKind, VirtualNode, VirtualTree};

/// The value of the control `id`, the state it is in and the node itself.
pub(super) struct Control<'a> {
    pub(super) node: &'a VirtualNode,
    pub(super) kind: Option<InputKind>,
    pub(super) value: &'a str,
    pub(super) user_edit: bool,
}

impl<'a> Control<'a> {
    pub(super) fn new(tree: &'a VirtualTree, id: NodeId) -> Option<Self> {
        let node = tree.get(id)?;
        let state = tree.control_state(id);
        Some(Self {
            node,
            kind: node.is_html("input").then(|| input_kind(node)),
            value: state.map_or("", ControlState::value),
            user_edit: state.is_some_and(ControlState::is_user_edit),
        })
    }

    pub(super) fn has(&self, name: &str) -> bool {
        self.node.attributes().contains_key(name)
    }

    pub(super) fn attribute(&self, name: &str) -> Option<String> {
        self.node.attributes().get(name).map(AttributeValue::text)
    }

    pub(super) fn is_textarea(&self) -> bool {
        self.node.is_html("textarea")
    }
}

/// Whether the control is disabled by its own `disabled`, or by a `fieldset` with `disabled` that
/// holds it outside its first `legend` child.
fn is_disabled(tree: &VirtualTree, id: NodeId, node: &VirtualNode) -> bool {
    if node.attributes().contains_key("disabled") {
        return true;
    }
    let mut child = id;
    for ancestor in tree.ancestors(id).skip(1) {
        let Some(parent) = tree.get(ancestor) else {
            break;
        };
        if parent.is_html("fieldset") && parent.attributes().contains_key("disabled") {
            let first_legend = parent
                .children()
                .iter()
                .copied()
                .find(|&sibling| tree.get(sibling).is_some_and(|node| node.is_html("legend")));
            if first_legend != Some(child) {
                return true;
            }
        }
        child = ancestor;
    }
    false
}

/// Whether the control `id` is a candidate for constraint validation: of a kind that has
/// constraints, and not barred.
pub(super) fn is_candidate(tree: &VirtualTree, id: NodeId, control: &Control) -> bool {
    let node = control.node;
    let is_kind = match control.kind {
        Some(kind) => !matches!(
            kind,
            InputKind::Hidden | InputKind::Reset | InputKind::Button
        ),
        None => {
            node.is_html("select")
                || control.is_textarea()
                || (node.is_html("button") && is_submit_button(node))
        }
    };
    let read_only = control.has("readonly")
        && (control.is_textarea() || control.kind.is_some_and(InputKind::readonly_applies));
    is_kind
        && !read_only
        && !is_disabled(tree, id, node)
        && !tree.ancestors(id).skip(1).any(|ancestor| {
            tree.get(ancestor)
                .is_some_and(|node| node.is_html("datalist"))
        })
}

/// Whether the control `id` has no value. A Radio has none when its group has a `required` member
/// and no checked one.
pub(super) fn value_missing(tree: &VirtualTree, id: NodeId, control: &Control) -> bool {
    if control.kind == Some(InputKind::Radio) {
        let group = radio_group_shared(tree, id);
        let required = |member: &NodeId| {
            tree.get(*member)
                .is_some_and(|node| node.attributes().contains_key("required"))
        };
        return group.iter().any(required) && !group.iter().any(|&member| is_checked(tree, member));
    }
    if !control.has("required") {
        return false;
    }
    match control.kind {
        Some(InputKind::Checkbox) => !is_checked(tree, id),
        Some(kind) => kind.required_applies() && control.value.is_empty(),
        None if control.node.is_html("select") => select_value_missing(tree, id, control.node),
        None => control.is_textarea() && control.value.is_empty(),
    }
}

/// Whether the `required` `select` `id` has no selected option, or only its placeholder label
/// option.
fn select_value_missing(tree: &VirtualTree, id: NodeId, select: &VirtualNode) -> bool {
    let selected = selected_options(tree, id, displayed_alone(select));
    let placeholder = options(tree, id).first().copied().filter(|&first| {
        display_size(select) == 1
            && tree.get(first).is_some_and(|option| {
                option_value(tree, first, option).is_empty()
                    && !tree
                        .ancestors(first)
                        .skip(1)
                        .take_while(|&ancestor| ancestor != id)
                        .any(|ancestor| {
                            tree.get(ancestor)
                                .is_some_and(|node| node.is_html("optgroup"))
                        })
            })
    });
    selected.is_empty() || (selected.len() == 1 && selected.first().copied() == placeholder)
}

/// The value of an `option`: its `value` attribute, else its text with the white space stripped and
/// collapsed.
fn option_value(tree: &VirtualTree, id: NodeId, option: &VirtualNode) -> String {
    option.attributes().get("value").map_or_else(
        || {
            let text = option_text(tree, id);
            text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
        },
        AttributeValue::text,
    )
}

/// The text below the `option` `id`, without the text of a `script`.
fn option_text(tree: &VirtualTree, id: NodeId) -> String {
    let mut text = String::new();
    let mut pending: Vec<NodeId> = tree.get(id).map_or_else(Vec::new, |node| {
        node.children().iter().rev().copied().collect()
    });
    while let Some(next) = pending.pop() {
        let Some(node) = tree.get(next) else {
            continue;
        };
        if node.kind() == NodeKind::Text {
            text.push_str(node.data());
        } else if !(node.is_element() && node.local_name() == "script") {
            pending.extend(node.children().iter().rev());
        }
    }
    text
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::{page, typed};
    use rstest::rstest;

    #[rstest]
    #[case::unconstrained("<input id=x>", "a", Some(true))]
    #[case::required_and_empty("<input id=x required>", "", Some(false))]
    #[case::required_and_filled("<input id=x required>", "a", Some(true))]
    #[case::disabled("<input id=x disabled required>", "", None)]
    #[case::inside_a_disabled_fieldset(
        "<fieldset disabled><input id=x required></fieldset>",
        "",
        None
    )]
    #[case::inside_the_first_legend_of_a_disabled_fieldset(
        "<fieldset disabled><legend><input id=x required></legend></fieldset>",
        "",
        Some(false)
    )]
    #[case::inside_the_second_legend_of_a_disabled_fieldset(
        "<fieldset disabled><legend></legend><legend><input id=x required></legend></fieldset>",
        "",
        None
    )]
    #[case::readonly("<input id=x readonly required>", "", None)]
    #[case::readonly_does_not_apply(
        "<input id=x type=checkbox readonly required>",
        "",
        Some(false)
    )]
    #[case::hidden("<input id=x type=hidden required>", "", None)]
    #[case::reset("<input id=x type=reset>", "", None)]
    #[case::under_a_datalist("<datalist><input id=x required></datalist>", "", None)]
    #[case::readonly_textarea("<textarea id=x readonly required></textarea>", "", None)]
    #[case::textarea_required("<textarea id=x required></textarea>", "", Some(false))]
    #[case::submit_button("<button id=x></button>", "", Some(true))]
    #[case::plain_button("<button id=x type=button></button>", "", None)]
    #[case::a_div("<div id=x></div>", "", None)]
    fn a_control_is_valid_invalid_or_no_candidate(
        #[case] markup: &str,
        #[case] value: &str,
        #[case] want: Option<bool>,
    ) {
        assert_eq!(typed(markup, value), want);
    }

    #[test]
    fn the_text_of_a_script_in_the_first_option_is_no_part_of_its_value() {
        let markup = r#"<select id=x required><option><script type="application/json">{}</script></option><option value=a>a</select>"#;

        assert_eq!(page(markup).valid("x"), Some(false));
    }

    #[test]
    fn a_wrapper_around_the_first_option_keeps_it_the_placeholder_label() {
        let mut page = page("<select id=x required><option value=a></select>");
        let select = page.id("x");
        let [wrapper, option] = ["div", "option"].map(|name| page.tree.create_node(name).unwrap());
        page.tree.set_attribute(option, "value", "").unwrap();
        page.tree.append_child(wrapper, option).unwrap();
        let first = page.tree.get(select).unwrap().children()[0];
        page.tree
            .insert_before(select, wrapper, Some(first))
            .unwrap();

        assert_eq!(page.valid("x"), Some(false));
    }

    #[rstest]
    #[case::required_checkbox_unchecked("<input id=x type=checkbox required>", Some(false))]
    #[case::required_checkbox_checked("<input id=x type=checkbox required checked>", Some(true))]
    #[case::required_radio_without_a_checked_member(
        "<input id=x type=radio name=g required><input type=radio name=g>",
        Some(false)
    )]
    #[case::required_radio_with_a_checked_member(
        "<input id=x type=radio name=g required><input type=radio name=g checked>",
        Some(true)
    )]
    #[case::radio_beside_a_required_member(
        "<input type=radio name=g required><input id=x type=radio name=g>",
        Some(false)
    )]
    #[case::radio_group_without_a_required_member(
        "<input id=x type=radio name=g><input type=radio name=g>",
        Some(true)
    )]
    #[case::required_select_on_a_placeholder_label_in_an_optgroup(
        "<select id=x required><optgroup><option value=''></optgroup><option value=a></select>",
        Some(true)
    )]
    #[case::required_one_row_multiple_select_on_the_placeholder_label(
        "<select id=x required multiple size=1><option value='' selected><option value=a></select>",
        Some(false)
    )]
    #[case::required_one_row_multiple_select_with_a_chosen_option(
        "<select id=x required multiple size=1><option value='' selected><option value=a selected></select>",
        Some(true)
    )]
    #[case::required_select_without_an_option("<select id=x required></select>", Some(false))]
    #[case::required_select_on_the_placeholder_label(
        "<select id=x required><option value=''><option value=a></select>",
        Some(false)
    )]
    #[case::required_select_with_a_chosen_option(
        "<select id=x required><option value=''><option value=a selected></select>",
        Some(true)
    )]
    #[case::required_select_on_a_first_option_with_text(
        "<select id=x required><option>a</select>",
        Some(true)
    )]
    #[case::required_multiple_select_with_the_empty_first_option(
        "<select id=x multiple required><option value='' selected></select>",
        Some(true)
    )]
    #[case::select_not_required("<select id=x></select>", Some(true))]
    fn a_missing_choice_makes_a_required_control_invalid(
        #[case] markup: &str,
        #[case] want: Option<bool>,
    ) {
        assert_eq!(page(markup).valid("x"), want);
    }
}
