// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The constraints of a form control and the pseudo-class states that read them.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::candidate::{Control, is_candidate, value_missing};
use super::grammar::{PatternCache, is_absolute_url, is_email, is_email_list, pattern_matches};
use super::kind::{InputKind, input_kind};
use super::owner::form_owner;
use super::value_parse::{Limits, parse_number, step_mismatch};
use crate::tree::{ControlState, NodeId, VirtualTree, parse_non_negative_saturating};

/// A constraint that a control can suffer from.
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
    CustomError,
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

    /// Whether the control suffers from a constraint other than `constraint`.
    #[must_use]
    pub fn has_other_than(self, constraint: Constraint) -> bool {
        self.0 & !(1 << constraint as u16) != 0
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
/// groups, selected options and default buttons they read. All of it is valid for one generation
/// of the tree. The compiled patterns depend on their text alone, so they outlive a generation.
#[derive(Debug, Default)]
pub(crate) struct ValidityMemo {
    generation: u64,
    states: HashMap<NodeId, Validity>,
    candidates: HashMap<NodeId, bool>,
    groups: HashMap<NodeId, bool>,
    pub(super) owners: HashMap<NodeId, Option<NodeId>>,
    pub(super) radio_groups: HashMap<GroupKey, Rc<Vec<NodeId>>>,
    pub(super) selected: HashMap<NodeId, Rc<HashSet<NodeId>>>,
    pub(super) default_buttons: HashMap<NodeId, Option<NodeId>>,
    // Whether a radio button group has no checked member, by its first member.
    pub(super) indeterminate_groups: HashMap<NodeId, bool>,
    pub(crate) patterns: PatternCache,
}

impl ValidityMemo {
    /// Forgets what the tree moved on from the generation it was computed in, and drops the
    /// patterns that no node used since the last time.
    pub(super) fn sync(&mut self, generation: u64) {
        if self.generation != generation {
            self.generation = generation;
            self.states.clear();
            self.candidates.clear();
            self.groups.clear();
            self.owners.clear();
            self.radio_groups.clear();
            self.selected.clear();
            self.default_buttons.clear();
            self.indeterminate_groups.clear();
            self.patterns.retire();
        }
    }
}

/// The constraints the control `id` suffers from whether or not it is a candidate, with the
/// pattern cache of the tree.
fn compute(tree: &VirtualTree, id: NodeId) -> Validity {
    let Some(control) = Control::new(tree, id) else {
        return Validity::default();
    };
    let mut validity = Validity::default();
    validity.set(Constraint::CustomError, control.custom_error);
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
                    value.split(',').map(str::trim_ascii).collect()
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
    validity
}

/// The constraints `id` suffers from, memoized for the generation.
fn states(tree: &VirtualTree, id: NodeId) -> Validity {
    tree.validity.borrow_mut().sync(tree.generation());
    if let Some(&known) = tree.validity.borrow().states.get(&id) {
        return known;
    }
    let computed = compute(tree, id);
    tree.validity.borrow_mut().states.insert(id, computed);
    computed
}

/// Whether `id` is a candidate for constraint validation, memoized for the generation. It stays
/// apart from the constraints, so a barred control is not matched against its pattern for it.
fn candidate(tree: &VirtualTree, id: NodeId) -> bool {
    tree.validity.borrow_mut().sync(tree.generation());
    if let Some(&known) = tree.validity.borrow().candidates.get(&id) {
        return known;
    }
    let known = Control::new(tree, id).is_some_and(|control| is_candidate(tree, id, &control));
    tree.validity.borrow_mut().candidates.insert(id, known);
    known
}

/// The constraints `id` suffers from, also when it is barred from constraint validation.
#[must_use]
pub fn validity_states(tree: &VirtualTree, id: NodeId) -> Validity {
    states(tree, id)
}

/// The constraints `id` suffers from. `None` for a node that is no candidate for constraint
/// validation: a control of a kind without constraints, or one that is disabled, `readonly` or
/// inside a `datalist`.
#[must_use]
pub fn validity(tree: &VirtualTree, id: NodeId) -> Option<Validity> {
    candidate(tree, id).then(|| states(tree, id))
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
    use crate::tests::{page, typed};
    use rstest::rstest;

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

    #[test]
    fn a_non_breaking_space_is_part_of_a_listed_address_for_the_pattern() {
        let mut page = page("<input id=x type=email multiple pattern=a@b>");
        page.set("x", "a@b,\u{a0}a@b", false);

        assert_eq!(
            validity(&page.tree, page.id("x")).map(|v| v.has(Constraint::PatternMismatch)),
            Some(true)
        );
    }

    #[rstest]
    #[case::list("<input id=x type=email multiple>", "a@b, c@d", true)]
    #[case::list_without_multiple("<input id=x type=email>", "a@b,c@d", false)]
    #[case::relative_url("<input id=x type=url>", "/a", false)]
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
    #[case::range_is_never_bad_input("<input id=x type=range>", "abc", true)]
    #[case::text_is_never_bad_input("<input id=x>", "abc", true)]
    #[case::empty_number("<input id=x type=number min=5>", "", true)]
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

    #[rstest]
    #[case::form("<form id=x><input required></form>", false)]
    #[case::form_without_an_invalid_candidate("<form id=x><input></form>", true)]
    #[case::form_owning_by_the_form_attribute("<form id=x></form><input form=x required>", false)]
    #[case::form_ignores_an_outside_control("<form id=x></form><input required>", true)]
    #[case::fieldset("<fieldset id=x><input required></fieldset>", false)]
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
        page.tree.validity.borrow_mut().states.insert(node, marked);

        assert_eq!(validity(&page.tree, node), Some(marked));
        page.set("x", "b", true);
        assert_eq!(
            validity(&page.tree, node).map(|v| v.has(Constraint::PatternMismatch)),
            Some(true)
        );
    }

    #[rstest]
    #[case::none(&[], false)]
    #[case::only_the_named_one(&[Constraint::ValueMissing], false)]
    #[case::another_one(&[Constraint::TooLong], true)]
    #[case::the_named_one_and_another(&[Constraint::ValueMissing, Constraint::StepMismatch], true)]
    fn has_other_than_ignores_the_constraint_it_names(
        #[case] suffers: &[Constraint],
        #[case] want: bool,
    ) {
        let mut validity = Validity::default();
        for &constraint in suffers {
            validity.set(constraint, true);
        }

        assert_eq!(validity.has_other_than(Constraint::ValueMissing), want);
    }

    #[test]
    fn a_barred_control_is_not_matched_against_its_pattern_until_its_states_are_read() {
        let mut page = page("<input id=x pattern=a+ disabled>");
        page.set("x", "b", true);
        let node = page.id("x");

        assert_eq!(validity(&page.tree, node), None);
        assert_eq!(page.tree.validity.borrow().patterns.compilations, 0);

        assert!(validity_states(&page.tree, node).has(Constraint::PatternMismatch));
        assert_eq!(page.tree.validity.borrow().patterns.compilations, 1);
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
    #[case::no_limit("<input id=x type=number>", "5", false, false)]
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
    #[case::a_message("x", true)]
    #[case::the_empty_string("", false)]
    fn a_custom_message_sets_the_custom_error_while_it_is_not_empty(
        #[case] message: &str,
        #[case] error: bool,
    ) {
        let mut page = page("<input id=x>");
        let node = page.id("x");
        page.tree.set_custom_validity(node, "x");
        page.tree.set_custom_validity(node, message);
        let validity = validity(&page.tree, node).unwrap();

        assert_eq!(validity.has(Constraint::CustomError), error);
        assert_eq!(validity.is_valid(), !error);
    }

    #[test]
    fn the_memo_gives_the_new_answer_after_a_custom_message() {
        let mut page = page("<input id=x>");
        let node = page.id("x");
        assert_eq!(validity(&page.tree, node), Some(Validity::default()));

        page.tree.set_custom_validity(node, "x");
        assert!(validity(&page.tree, node).is_some_and(|v| v.has(Constraint::CustomError)));

        page.tree.set_custom_validity(node, "");
        assert_eq!(validity(&page.tree, node), Some(Validity::default()));
    }

    #[test]
    fn a_custom_message_makes_the_control_its_fieldset_and_its_form_invalid() {
        let mut page = page("<form id=f><fieldset id=s><input id=x></fieldset></form>");
        page.tree.set_custom_validity(page.id("x"), "x");

        for id in ["x", "s", "f"] {
            assert!(is_invalid(&page.tree, page.id(id)), "{id}");
            assert!(!is_valid(&page.tree, page.id(id)), "{id}");
        }
    }

    #[test]
    fn a_custom_message_alone_gives_no_user_validity() {
        let mut page = page("<form id=f><fieldset id=s><input id=x></fieldset></form>");
        page.tree.set_custom_validity(page.id("x"), "x");

        for id in ["x", "s", "f"] {
            assert!(!is_user_invalid(&page.tree, page.id(id)), "{id}");
        }
    }

    #[test]
    fn user_validity_after_a_custom_message_matches_the_control_alone() {
        let mut page = page("<form id=f><fieldset id=s><input id=x></fieldset></form>");
        page.tree.set_custom_validity(page.id("x"), "x");
        page.set("x", "a", true);
        page.tree.set_user_validity(page.id("x"), true);

        assert!(is_user_invalid(&page.tree, page.id("x")));
        assert!(!is_user_invalid(&page.tree, page.id("s")));
        assert!(!is_user_invalid(&page.tree, page.id("f")));
    }

    #[test]
    fn a_custom_message_survives_a_change_of_type_value_required_and_disabled() {
        let mut page = page("<input id=x>");
        let node = page.id("x");
        page.tree.set_custom_validity(node, "x");

        page.tree.set_attribute(node, "type", "number").unwrap();
        page.set("x", "5", true);
        page.tree.set_attribute(node, "required", "").unwrap();
        page.tree.set_attribute(node, "disabled", "").unwrap();
        assert!(validity_states(&page.tree, node).has(Constraint::CustomError));
        page.tree.remove_attribute(node, "disabled").unwrap();

        assert_eq!(
            page.tree.control_state(node).unwrap().custom_validity(),
            "x"
        );
        assert!(validity(&page.tree, node).is_some_and(|v| v.has(Constraint::CustomError)));
    }

    #[rstest]
    #[case::required_text("<input id=x required>", true, false)]
    #[case::optional_text("<input id=x>", false, true)]
    #[case::hidden("<input id=x type=hidden required>", false, false)]
    #[case::select("<select id=x required></select>", true, false)]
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
