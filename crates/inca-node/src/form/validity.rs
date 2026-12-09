// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The constraints of a form control and the pseudo-class states that read them.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::grammar::{PatternCache, is_absolute_url, is_email, is_email_list, pattern_matches};
use super::kind::{InputKind, input_kind};
use super::options::{display_size, displayed_alone, options, selected_options};
use super::owner::{form_owner, is_submit_button, radio_group_shared};
use super::value_parse::{Limits, parse_number, step_mismatch};
use crate::tree::{
    AttributeValue, ControlState, NodeId, VirtualNode, VirtualTree, parse_non_negative_saturating,
};

/// A constraint that a control can suffer from. A custom error is left out, since no custom
/// message exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constraint {
    BadInput,
    ValueMissing,
    TooLong,
    TooShort,
    PatternMismatch,
    TypeMismatch,
    RangeUnderflow,
    RangeOverflow,
    StepMismatch,
}

/// The constraints a control suffers from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Validity(u16);

impl Validity {
    /// Whether the control suffers from `constraint`.
    #[must_use]
    pub fn has(self, constraint: Constraint) -> bool {
        self.0 & (1 << constraint as u16) != 0
    }

    fn set(&mut self, constraint: Constraint, suffers: bool) {
        if suffers {
            self.0 |= 1 << constraint as u16;
        }
    }

    /// Whether the control satisfies its constraints.
    #[must_use]
    pub fn is_valid(self) -> bool {
        self.0 == 0
    }

    /// Whether the control suffers from an underflow or an overflow.
    fn is_out_of_range(self) -> bool {
        self.has(Constraint::RangeUnderflow) || self.has(Constraint::RangeOverflow)
    }
}

/// The key of a radio button group: the top of its tree, its form owner and its name.
pub(super) type GroupKey = (NodeId, Option<NodeId>, String);

/// What the tree remembers of the validity of its nodes, and of the form owners, radio button
/// groups and selected options they read. All of it is valid for one generation of the tree. The
/// compiled patterns depend on their text alone, so they outlive a generation.
#[derive(Debug, Default)]
pub(crate) struct ValidityMemo {
    generation: u64,
    nodes: HashMap<NodeId, Option<Validity>>,
    groups: HashMap<NodeId, bool>,
    pub(super) owners: HashMap<NodeId, Option<NodeId>>,
    pub(super) radio_groups: HashMap<GroupKey, Rc<Vec<NodeId>>>,
    pub(super) selected: HashMap<NodeId, Rc<HashSet<NodeId>>>,
    pub(crate) patterns: PatternCache,
}

impl ValidityMemo {
    /// Forgets what the tree moved on from the generation it was computed in, and drops the
    /// patterns that no node used since the last time.
    pub(super) fn sync(&mut self, generation: u64) {
        if self.generation != generation {
            self.generation = generation;
            self.nodes.clear();
            self.groups.clear();
            self.owners.clear();
            self.radio_groups.clear();
            self.selected.clear();
            self.patterns.retire();
        }
    }
}

/// The value of the control `id`, the state it is in and the node itself.
struct Control<'a> {
    node: &'a VirtualNode,
    kind: Option<InputKind>,
    value: &'a str,
    user_edit: bool,
}

impl<'a> Control<'a> {
    fn new(tree: &'a VirtualTree, id: NodeId) -> Option<Self> {
        let node = tree.get(id)?;
        let state = tree.control_state(id);
        Some(Self {
            node,
            kind: node.is_html("input").then(|| input_kind(node)),
            value: state.map_or("", ControlState::value),
            user_edit: state.is_some_and(ControlState::is_user_edit),
        })
    }

    fn has(&self, name: &str) -> bool {
        self.node.attributes().contains_key(name)
    }

    fn attribute(&self, name: &str) -> Option<String> {
        self.node.attributes().get(name).map(AttributeValue::text)
    }

    fn is_textarea(&self) -> bool {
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
fn is_candidate(tree: &VirtualTree, id: NodeId, control: &Control) -> bool {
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
fn value_missing(tree: &VirtualTree, id: NodeId, control: &Control) -> bool {
    if control.kind == Some(InputKind::Radio) {
        let group = radio_group_shared(tree, id);
        let required = |member: &NodeId| {
            tree.get(*member)
                .is_some_and(|node| node.attributes().contains_key("required"))
        };
        return group.iter().any(required)
            && !group
                .iter()
                .any(|&member| super::options::is_checked(tree, member));
    }
    if !control.has("required") {
        return false;
    }
    match control.kind {
        Some(InputKind::Checkbox) => !super::options::is_checked(tree, id),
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
            let text = tree.text_content(id).unwrap_or_default();
            text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
        },
        AttributeValue::text,
    )
}

/// The constraints of the control `id` that is a candidate, with the pattern cache of the tree.
fn compute(tree: &VirtualTree, id: NodeId) -> Option<Validity> {
    let control = Control::new(tree, id)?;
    if !is_candidate(tree, id, &control) {
        return None;
    }
    let mut validity = Validity::default();
    validity.set(Constraint::ValueMissing, value_missing(tree, id, &control));
    let value = control.value;
    validity.set(
        Constraint::BadInput,
        control.kind.is_some_and(|kind| {
            kind.has_range_limits()
                && kind != InputKind::Range
                && !value.is_empty()
                && parse_number(kind, value).is_none()
        }),
    );
    if control.kind.is_some_and(InputKind::length_limits_apply) || control.is_textarea() {
        let length = i64::try_from(value.encode_utf16().count()).unwrap_or(i64::MAX);
        let limit = |name| {
            control
                .attribute(name)
                .and_then(|text| parse_non_negative_saturating(&text))
                .map(i64::from)
        };
        validity.set(
            Constraint::TooLong,
            control.user_edit && limit("maxlength").is_some_and(|max| length > max),
        );
        validity.set(
            Constraint::TooShort,
            control.user_edit && length > 0 && limit("minlength").is_some_and(|min| length < min),
        );
    }
    if let Some(kind) = control.kind
        && kind.length_limits_apply()
        && !value.is_empty()
    {
        let multiple = kind == InputKind::Email && control.has("multiple");
        let mut memo = tree.validity.borrow_mut();
        validity.set(
            Constraint::PatternMismatch,
            control.attribute("pattern").is_some_and(|pattern| {
                let parts: Vec<&str> = if multiple {
                    value.split(',').map(str::trim).collect()
                } else {
                    vec![value]
                };
                !parts
                    .into_iter()
                    .all(|part| pattern_matches(&mut memo.patterns, &pattern, part))
            }),
        );
        validity.set(
            Constraint::TypeMismatch,
            match kind {
                InputKind::Email if multiple => !is_email_list(value),
                InputKind::Email => !is_email(value),
                InputKind::Url => !is_absolute_url(value),
                _ => false,
            },
        );
    }
    if let Some(kind) = control.kind
        && kind.has_range_limits()
        && let Some(number) = parse_number(kind, value)
    {
        let (underflow, overflow) = Limits::of(control.node, kind).violations(kind, number);
        validity.set(Constraint::RangeUnderflow, underflow);
        validity.set(Constraint::RangeOverflow, overflow);
        validity.set(
            Constraint::StepMismatch,
            step_mismatch(control.node, kind, number),
        );
    }
    Some(validity)
}

/// The constraints `id` suffers from. `None` for a node that is no candidate for constraint
/// validation: a control of a kind without constraints, or one that is disabled, `readonly` or
/// inside a `datalist`.
#[must_use]
pub fn validity(tree: &VirtualTree, id: NodeId) -> Option<Validity> {
    tree.validity.borrow_mut().sync(tree.generation());
    if let Some(&known) = tree.validity.borrow().nodes.get(&id) {
        return known;
    }
    let computed = compute(tree, id);
    tree.validity.borrow_mut().nodes.insert(id, computed);
    computed
}

/// Whether the candidates in `ids` all satisfy their constraints.
fn all_valid(tree: &VirtualTree, ids: impl IntoIterator<Item = NodeId>) -> bool {
    ids.into_iter()
        .all(|id| validity(tree, id).is_none_or(Validity::is_valid))
}

/// Whether `id` satisfies its constraints: a candidate by its own, a `form` by the candidates it
/// owns and a `fieldset` by the candidates below it. `None` for any other node.
fn satisfies(tree: &VirtualTree, id: NodeId) -> Option<bool> {
    let node = tree.get(id)?;
    let in_form = node.is_html("form");
    if !in_form && !node.is_html("fieldset") {
        return validity(tree, id).map(Validity::is_valid);
    }
    tree.validity.borrow_mut().sync(tree.generation());
    if let Some(&known) = tree.validity.borrow().groups.get(&id) {
        return Some(known);
    }
    let scope = if in_form { tree.root_of(id).ok()? } else { id };
    let owned = tree
        .subtree(scope)
        .into_iter()
        .filter(|&member| member != id && (!in_form || form_owner(tree, member) == Some(id)));
    let all = all_valid(tree, owned);
    tree.validity.borrow_mut().groups.insert(id, all);
    Some(all)
}

/// Whether `id` matches `:valid`.
#[must_use]
pub fn is_valid(tree: &VirtualTree, id: NodeId) -> bool {
    satisfies(tree, id) == Some(true)
}

/// Whether `id` matches `:invalid`.
#[must_use]
pub fn is_invalid(tree: &VirtualTree, id: NodeId) -> bool {
    satisfies(tree, id) == Some(false)
}

/// Whether the user has validity on `id`, an `input`, `textarea` or `select`.
fn has_user_validity(tree: &VirtualTree, id: NodeId) -> bool {
    tree.get(id).is_some_and(|node| {
        ["input", "textarea", "select"]
            .iter()
            .any(|name| node.is_html(name))
    }) && tree
        .control_state(id)
        .is_some_and(ControlState::has_user_validity)
}

/// Whether `id` matches `:user-valid`.
#[must_use]
pub fn is_user_valid(tree: &VirtualTree, id: NodeId) -> bool {
    has_user_validity(tree, id) && is_valid(tree, id)
}

/// Whether `id` matches `:user-invalid`.
#[must_use]
pub fn is_user_invalid(tree: &VirtualTree, id: NodeId) -> bool {
    has_user_validity(tree, id) && is_invalid(tree, id)
}

/// Whether `id` is a candidate `input` that has a minimum or a maximum.
fn has_limits(tree: &VirtualTree, id: NodeId) -> bool {
    let Some(node) = tree.get(id).filter(|node| node.is_html("input")) else {
        return false;
    };
    let kind = input_kind(node);
    let limits = Limits::of(node, kind);
    kind.has_range_limits()
        && (limits.min.is_some() || limits.max.is_some())
        && validity(tree, id).is_some()
}

/// Whether `id` matches `:in-range`.
#[must_use]
pub fn is_in_range(tree: &VirtualTree, id: NodeId) -> bool {
    has_limits(tree, id) && validity(tree, id).is_some_and(|v| !v.is_out_of_range())
}

/// Whether `id` matches `:out-of-range`.
#[must_use]
pub fn is_out_of_range(tree: &VirtualTree, id: NodeId) -> bool {
    has_limits(tree, id) && validity(tree, id).is_some_and(Validity::is_out_of_range)
}

/// Whether `required` applies to `id`: an `input` of a state it applies to, a `select` or a
/// `textarea`.
fn required_applies(control: &Control) -> bool {
    match control.kind {
        Some(kind) => kind.required_applies(),
        None => control.node.is_html("select") || control.is_textarea(),
    }
}

/// Whether `id` matches `:required`.
#[must_use]
pub fn is_required(tree: &VirtualTree, id: NodeId) -> bool {
    Control::new(tree, id)
        .is_some_and(|control| required_applies(&control) && control.has("required"))
}

/// Whether `id` matches `:optional`.
#[must_use]
pub fn is_optional(tree: &VirtualTree, id: NodeId) -> bool {
    Control::new(tree, id)
        .is_some_and(|control| required_applies(&control) && !control.has("required"))
}

/// Whether `id` matches `:placeholder-shown`: it has a `placeholder` that applies and no value.
#[must_use]
pub fn is_placeholder_shown(tree: &VirtualTree, id: NodeId) -> bool {
    Control::new(tree, id).is_some_and(|control| {
        (control.is_textarea() || control.kind.is_some_and(InputKind::placeholder_applies))
            && control.has("placeholder")
            && control.value.is_empty()
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::{Page, page};
    use rstest::rstest;

    impl Page {
        /// Sets the control value of `id`, as a user edit when `user_edit`.
        fn set(&mut self, id: &str, value: &str, user_edit: bool) {
            let node = self.id(id);
            self.tree.set_control_value(node, value, user_edit);
        }

        fn valid(&self, id: &str) -> Option<bool> {
            let node = self.id(id);
            (is_valid(&self.tree, node) || is_invalid(&self.tree, node))
                .then(|| is_valid(&self.tree, node))
        }
    }

    /// Whether the control `x` of `markup` with `value` typed in it is `:valid`, `None` when it
    /// is neither valid nor invalid.
    fn typed(markup: &str, value: &str) -> Option<bool> {
        let mut page = page(markup);
        page.set("x", value, true);
        page.valid("x")
    }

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

    #[rstest]
    #[case::over_the_limit_after_an_edit("<input id=x maxlength=2>", true, "abc", Some(false))]
    #[case::over_the_limit_by_script("<input id=x maxlength=2>", false, "abc", Some(true))]
    #[case::utf16_length("<input id=x maxlength=1>", true, "\u{1F600}", Some(false))]
    #[case::under_the_minimum_after_an_edit("<input id=x minlength=3>", true, "ab", Some(false))]
    #[case::under_the_minimum_by_script("<input id=x minlength=3>", false, "ab", Some(true))]
    #[case::empty_is_not_too_short("<input id=x minlength=3>", true, "", Some(true))]
    #[case::not_applied_to_a_number("<input id=x type=number minlength=5>", true, "12", Some(true))]
    #[case::textarea("<textarea id=x minlength=3></textarea>", true, "ab", Some(false))]
    fn the_length_limits_count_only_what_the_user_edited(
        #[case] markup: &str,
        #[case] user_edit: bool,
        #[case] value: &str,
        #[case] want: Option<bool>,
    ) {
        let mut page = page(markup);
        page.set("x", value, user_edit);

        assert_eq!(page.valid("x"), want);
    }

    #[rstest]
    #[case::mismatch("<input id=x pattern=[a-c]+>", "abd", false)]
    #[case::match_("<input id=x pattern=[a-c]+>", "abc", true)]
    #[case::empty_value("<input id=x pattern=[a-c]+>", "", true)]
    #[case::a_pattern_that_does_not_compile("<input id=x pattern=[(]>", "abc", true)]
    #[case::each_address_of_a_list(
        "<input id=x type=email multiple pattern=a.*>",
        "a@b, c@d",
        false
    )]
    #[case::not_applied_to_a_number("<input id=x type=number pattern=x>", "1", true)]
    fn pattern_mismatch_needs_a_non_empty_value_that_does_not_match(
        #[case] markup: &str,
        #[case] value: &str,
        #[case] want: bool,
    ) {
        assert_eq!(typed(markup, value), Some(want));
    }

    #[rstest]
    #[case::invalid_address("<input id=x type=email>", "a", false)]
    #[case::valid_address("<input id=x type=email>", "a@b", true)]
    #[case::list("<input id=x type=email multiple>", "a@b, c@d", true)]
    #[case::list_without_multiple("<input id=x type=email>", "a@b,c@d", false)]
    #[case::whitespace_around("<input id=x type=email>", " a@b ", false)]
    #[case::relative_url("<input id=x type=url>", "/a", false)]
    #[case::absolute_url("<input id=x type=url>", "https://a.b/", true)]
    fn type_mismatch_checks_email_and_url(
        #[case] markup: &str,
        #[case] value: &str,
        #[case] want: bool,
    ) {
        assert_eq!(typed(markup, value), Some(want));
    }

    #[rstest]
    #[case::number_below("<input id=x type=number min=5>", "4", false)]
    #[case::number_above("<input id=x type=number max=5>", "6", false)]
    #[case::number_inside("<input id=x type=number min=1 max=5>", "3", true)]
    #[case::number_off_step("<input id=x type=number step=2>", "3", false)]
    #[case::number_that_cannot_be_parsed("<input id=x type=number min=5>", "abc", false)]
    #[case::date_that_cannot_be_parsed("<input id=x type=date>", "2020-13-01", false)]
    #[case::range_is_never_bad_input("<input id=x type=range>", "abc", true)]
    #[case::text_is_never_bad_input("<input id=x>", "abc", true)]
    #[case::empty_number("<input id=x type=number min=5>", "", true)]
    #[case::range_below("<input id=x type=range min=5>", "4", false)]
    #[case::date_below("<input id=x type=date min=2020-01-02>", "2020-01-01", false)]
    #[case::date_inside("<input id=x type=date min=2020-01-01>", "2020-01-01", true)]
    #[case::month_above("<input id=x type=month max=2020-01>", "2020-02", false)]
    #[case::week_below("<input id=x type=week min=2020-W10>", "2020-W09", false)]
    #[case::time_above("<input id=x type=time max=10:00>", "10:01", false)]
    #[case::time_off_the_minute("<input id=x type=time>", "10:00:30", false)]
    #[case::local_below(
        "<input id=x type=datetime-local min=2020-01-01T10:00>",
        "2020-01-01T09:59",
        false
    )]
    fn the_range_types_check_their_limits_and_step(
        #[case] markup: &str,
        #[case] value: &str,
        #[case] want: bool,
    ) {
        assert_eq!(typed(markup, value), Some(want));
    }

    #[test]
    fn a_required_number_with_text_that_is_no_number_has_bad_input_and_a_value() {
        let mut page = page("<input id=x type=number required>");
        page.set("x", "1e", true);

        let validity = validity(&page.tree, page.id("x")).unwrap();

        assert!(validity.has(Constraint::BadInput));
        assert!(!validity.has(Constraint::ValueMissing));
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

    #[rstest]
    #[case::form("<form id=x><input required></form>", false)]
    #[case::form_without_an_invalid_candidate("<form id=x><input></form>", true)]
    #[case::form_owning_by_the_form_attribute("<form id=x></form><input form=x required>", false)]
    #[case::form_ignores_an_outside_control("<form id=x></form><input required>", true)]
    #[case::fieldset("<fieldset id=x><input required></fieldset>", false)]
    #[case::fieldset_without_an_invalid_candidate("<fieldset id=x><input></fieldset>", true)]
    #[case::fieldset_with_a_required_input_in_a_template(
        "<fieldset id=x><input value=a><template><input required></template></fieldset>",
        true
    )]
    fn a_form_and_a_fieldset_are_valid_when_their_candidates_are(
        #[case] markup: &str,
        #[case] want: bool,
    ) {
        assert_eq!(page(markup).valid("x"), Some(want));
    }

    #[test]
    fn a_second_query_with_no_change_reads_the_memo() {
        let mut page = page("<input id=x pattern=a>");
        page.set("x", "a", true);
        let node = page.id("x");
        assert_eq!(validity(&page.tree, node), Some(Validity::default()));
        let mut marked = Validity::default();
        marked.set(Constraint::ValueMissing, true);
        page.tree
            .validity
            .borrow_mut()
            .nodes
            .insert(node, Some(marked));

        assert_eq!(validity(&page.tree, node), Some(marked));
        page.set("x", "b", true);
        assert_eq!(
            validity(&page.tree, node).map(|v| v.has(Constraint::PatternMismatch)),
            Some(true)
        );
    }

    #[test]
    fn a_value_change_gives_the_new_validity() {
        let mut page = page("<input id=x required>");
        assert_eq!(page.valid("x"), Some(false));

        page.set("x", "a", true);

        assert_eq!(page.valid("x"), Some(true));
    }

    #[test]
    fn a_checked_write_on_another_radio_of_the_group_gives_the_new_validity() {
        let mut page =
            page("<input id=x type=radio name=g required><input id=y type=radio name=g>");
        assert_eq!(page.valid("x"), Some(false));

        let other = page.id("y");
        page.tree.set_attribute(other, "checked", "").unwrap();

        assert_eq!(page.valid("x"), Some(true));
    }

    #[test]
    fn a_disabled_write_on_an_ancestor_fieldset_gives_the_new_validity() {
        let mut page = page("<fieldset id=y><input id=x required></fieldset>");
        assert_eq!(page.valid("x"), Some(false));

        let fieldset = page.id("y");
        page.tree.set_attribute(fieldset, "disabled", "").unwrap();

        assert_eq!(page.valid("x"), None);
    }

    #[test]
    fn a_value_change_recomputes_without_compiling_the_pattern_again() {
        let mut page = page("<input id=x pattern=a+>");
        page.set("x", "b", true);
        assert_eq!(page.valid("x"), Some(false));

        page.set("x", "a", true);

        assert_eq!(page.valid("x"), Some(true));
        assert_eq!(page.tree.validity.borrow().patterns.compilations, 1);
    }

    #[test]
    fn a_pattern_no_node_uses_leaves_the_cache_at_the_second_clear_after_its_last_use() {
        let mut page = page("<input id=x pattern=a+>");
        page.set("x", "a", true);
        assert!(is_valid(&page.tree, page.id("x")));
        let node = page.id("x");

        page.tree.remove_attribute(node, "pattern").unwrap();
        assert!(is_valid(&page.tree, node));
        assert_eq!(page.tree.validity.borrow().patterns.len(), 1);

        page.tree.set_attribute(node, "class", "c").unwrap();
        assert!(is_valid(&page.tree, node));
        assert_eq!(page.tree.validity.borrow().patterns.len(), 0);
    }

    #[rstest]
    #[case::invalid_with_user_validity("<input id=x required>", true, false, true)]
    #[case::invalid_without_user_validity("<input id=x required>", false, false, false)]
    #[case::valid_with_user_validity("<input id=x>", true, true, false)]
    #[case::valid_without_user_validity("<input id=x>", false, false, false)]
    #[case::a_button_never("<button id=x></button>", true, false, false)]
    fn user_validity_shows_the_validity_only_after_the_user_acted(
        #[case] markup: &str,
        #[case] user_validity: bool,
        #[case] user_valid: bool,
        #[case] user_invalid: bool,
    ) {
        let mut page = page(markup);
        let node = page.id("x");
        page.tree.set_user_validity(node, user_validity);

        assert_eq!(is_user_valid(&page.tree, node), user_valid);
        assert_eq!(is_user_invalid(&page.tree, node), user_invalid);
    }

    #[rstest]
    #[case::below("<input id=x type=number min=5>", "4", false, true)]
    #[case::inside("<input id=x type=number min=1 max=9>", "5", true, false)]
    #[case::empty_is_in_range("<input id=x type=number min=5>", "", true, false)]
    #[case::no_limit("<input id=x type=number>", "5", false, false)]
    #[case::range_with_a_maximum("<input id=x type=range max=5>", "6", false, true)]
    #[case::range_with_no_attribute("<input id=x type=range>", "50", true, false)]
    #[case::range_past_the_default_maximum("<input id=x type=range>", "101", false, true)]
    #[case::range_with_an_invalid_maximum("<input id=x type=range max=x>", "50", true, false)]
    #[case::a_text_input("<input id=x min=5>", "4", false, false)]
    #[case::disabled("<input id=x type=number min=5 disabled>", "4", false, false)]
    fn the_range_states_need_a_limit_and_a_candidate(
        #[case] markup: &str,
        #[case] value: &str,
        #[case] in_range: bool,
        #[case] out_of_range: bool,
    ) {
        let mut page = page(markup);
        page.set("x", value, true);
        let node = page.id("x");

        assert_eq!(is_in_range(&page.tree, node), in_range);
        assert_eq!(is_out_of_range(&page.tree, node), out_of_range);
    }

    #[rstest]
    #[case::required_text("<input id=x required>", true, false)]
    #[case::optional_text("<input id=x>", false, true)]
    #[case::required_checkbox("<input id=x type=checkbox required>", true, false)]
    #[case::hidden("<input id=x type=hidden required>", false, false)]
    #[case::range("<input id=x type=range required>", false, false)]
    #[case::color("<input id=x type=color>", false, false)]
    #[case::select("<select id=x required></select>", true, false)]
    #[case::optional_select("<select id=x></select>", false, true)]
    #[case::textarea("<textarea id=x></textarea>", false, true)]
    #[case::button("<button id=x required></button>", false, false)]
    fn required_and_optional_follow_the_required_attribute(
        #[case] markup: &str,
        #[case] required: bool,
        #[case] optional: bool,
    ) {
        let page = page(markup);

        assert_eq!(is_required(&page.tree, page.id("x")), required);
        assert_eq!(is_optional(&page.tree, page.id("x")), optional);
    }

    #[rstest]
    #[case::empty("<input id=x placeholder=a>", "", true)]
    #[case::empty_placeholder("<input id=x placeholder=''>", "", true)]
    #[case::blank_placeholder("<input id=x placeholder=' '>", "", true)]
    #[case::no_placeholder("<input id=x>", "", false)]
    #[case::with_a_value("<input id=x placeholder=a>", "a", false)]
    #[case::checkbox("<input id=x type=checkbox placeholder=a>", "", false)]
    #[case::textarea("<textarea id=x placeholder=a></textarea>", "", true)]
    fn placeholder_shown_needs_a_placeholder_and_an_empty_value(
        #[case] markup: &str,
        #[case] value: &str,
        #[case] want: bool,
    ) {
        let mut page = page(markup);
        page.set("x", value, true);

        assert_eq!(is_placeholder_shown(&page.tree, page.id("x")), want);
    }
}
