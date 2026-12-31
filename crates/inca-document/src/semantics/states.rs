// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The states of an element for assistive technology: the native state of an HTML element, else
//! the ARIA state of its role.

use std::iter::successors;

use inca_node::form::{
    Constraint, InputKind, input_kind, is_actually_disabled, is_checked, is_required, is_selected,
    is_user_invalid, validity,
};
use inca_node::tree::{NodeId, VirtualNode};

use super::implicit_role::Named;
use super::role::{Resolved, is_focusable};
use super::roles::{AriaAttribute, Role};
use super::tab_index::is_summary_of_details;
use crate::DocumentState;

/// The value of a state that can be mixed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    /// Off.
    False,
    /// On.
    True,
    /// Neither on nor off.
    Mixed,
}

/// The kind of invalid value a control holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    /// The value is invalid.
    True,
    /// The value has a grammatical error.
    Grammar,
    /// The value has a spelling error.
    Spelling,
}

/// The item that marks an element as current in its set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Current {
    /// The element is current.
    True,
    /// The current page of a set of pages.
    Page,
    /// The current step of a process.
    Step,
    /// The current location of a flow chart or an environment.
    Location,
    /// The current date of a calendar.
    Date,
    /// The current time of a schedule.
    Time,
}

/// The states of an element. A field that is off or `None` is not set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct States {
    /// Whether the element is disabled.
    pub disabled: bool,
    /// Whether the element is checked.
    pub checked: Option<Toggle>,
    /// Whether the element is pressed.
    pub pressed: Option<Toggle>,
    /// Whether the element is expanded.
    pub expanded: Option<bool>,
    /// Whether the element is selected.
    pub selected: Option<bool>,
    /// Whether the element needs a value.
    pub required: bool,
    /// Whether the user cannot change the element.
    pub read_only: bool,
    /// Whether the value of the element is invalid.
    pub invalid: Option<Invalid>,
    /// Whether the element is being updated.
    pub busy: bool,
    /// Which item of a set the element is.
    pub current: Option<Current>,
}

/// The value of the attribute `name` of `element`, without its leading and trailing ASCII
/// whitespace and in lower case.
pub(super) fn token(element: &VirtualNode, name: &str) -> Option<String> {
    element
        .attributes()
        .get(name)
        .map(|value| value.text().trim_ascii().to_ascii_lowercase())
}

/// Whether the attribute `name` of `element` is `true`.
pub(super) fn is_true(element: &VirtualNode, name: &str) -> bool {
    token(element, name).as_deref() == Some("true")
}

impl DocumentState {
    /// The states of `node`. They are the native states of an HTML element, else the ARIA states
    /// that its role supports. `States::default()` for a node that is not an element and an
    /// unknown id.
    #[must_use]
    pub fn accessibility_states(&self, node: NodeId) -> States {
        let Some(element) = self.tree.get(node).filter(|node| node.is_element()) else {
            return States::default();
        };
        self.states_of(node, element, self.role(node))
    }

    /// [`Self::accessibility_states`] of an element whose role is already known.
    pub(super) fn states_of(
        &self,
        node: NodeId,
        element: &VirtualNode,
        role: Option<Role>,
    ) -> States {
        States {
            disabled: self.disabled(node, element, role),
            checked: self.checked(node, element, role),
            pressed: pressed(element, role),
            expanded: self.expanded(node, element, role),
            selected: self.selected(node, element, role),
            required: self.required(node, element, role),
            read_only: self.read_only_state(node, element, role),
            invalid: self.invalid(node, element, role),
            busy: is_true(element, "aria-busy"),
            current: current(element),
        }
    }

    /// Whether the native state or hint of `element` that `attribute` stands for is exposed. It is
    /// left out only when the `role` attribute gave the element another role than its own, and
    /// `role` does not support the attribute.
    pub(super) fn keeps_native(
        &self,
        node: NodeId,
        element: &VirtualNode,
        role: Option<Role>,
        attribute: AriaAttribute,
    ) -> bool {
        supports(role, attribute)
            || !element.attributes().contains_key("role")
            || !self
                .resolve(node, Named::Compute)
                .is_some_and(Resolved::is_overridden)
    }

    fn disabled(&self, node: NodeId, element: &VirtualNode, role: Option<Role>) -> bool {
        let tree = &self.tree;
        is_actually_disabled(tree, node)
            || self.aria_disabled(node, element, role)
            || (is_focusable(self, node, element)
                && successors(self.accessibility_parent(node), |&id| {
                    self.accessibility_parent(id)
                })
                .any(|ancestor| {
                    tree.get(ancestor).is_some_and(|ancestor_element| {
                        is_true(ancestor_element, "aria-disabled")
                            && self.aria_disabled(ancestor, ancestor_element, self.role(ancestor))
                    })
                }))
    }

    /// Whether `element` has an `aria-disabled` of `true` that its role supports. A `separator`
    /// supports it only when it is focusable.
    fn aria_disabled(&self, node: NodeId, element: &VirtualNode, role: Option<Role>) -> bool {
        is_true(element, "aria-disabled")
            && supports(role, AriaAttribute::Disabled)
            && (role != Some(Role::Separator) || is_focusable(self, node, element))
    }

    fn checked(&self, node: NodeId, element: &VirtualNode, role: Option<Role>) -> Option<Toggle> {
        if element.is_html("input")
            && input_kind(element).checkedness_applies()
            && self.keeps_native(node, element, role, AriaAttribute::Checked)
        {
            if input_kind(element) == InputKind::Checkbox && self.tree.indeterminate(node) {
                return Some(Toggle::Mixed);
            }
            return Some(toggle(is_checked(&self.tree, node)));
        }
        let role = role.filter(|role| role.supports(AriaAttribute::Checked))?;
        match token(element, "aria-checked").as_deref() {
            Some("true") => Some(Toggle::True),
            Some("false") => Some(Toggle::False),
            Some("mixed") if matches!(role, Role::Radio | Role::Menuitemradio | Role::Switch) => {
                Some(Toggle::False)
            }
            Some("mixed") => Some(Toggle::Mixed),
            _ => matches!(
                role,
                Role::Checkbox
                    | Role::Menuitemcheckbox
                    | Role::Menuitemradio
                    | Role::Radio
                    | Role::Switch
            )
            .then_some(Toggle::False),
        }
    }

    fn expanded(&self, node: NodeId, element: &VirtualNode, role: Option<Role>) -> Option<bool> {
        let tree = &self.tree;
        if element.is_html("summary")
            && is_summary_of_details(tree, node, element)
            && self.keeps_native(node, element, role, AriaAttribute::Expanded)
        {
            let details = element.parent().and_then(|parent| tree.get(parent))?;
            return Some(details.attributes().contains_key("open"));
        }
        if element.is_html("select") && role == Some(Role::Combobox) {
            return Some(tree.popup().is_some_and(|popup| popup.select == node));
        }
        aria_bool(element, role, "aria-expanded", AriaAttribute::Expanded)
    }

    fn selected(&self, node: NodeId, element: &VirtualNode, role: Option<Role>) -> Option<bool> {
        if element.is_html("option")
            && self.keeps_native(node, element, role, AriaAttribute::Selected)
        {
            return Some(is_selected(&self.tree, node));
        }
        aria_bool(element, role, "aria-selected", AriaAttribute::Selected)
            .or_else(|| (role == Some(Role::Tab)).then_some(false))
    }

    fn required(&self, node: NodeId, element: &VirtualNode, role: Option<Role>) -> bool {
        let native = element.is_html("textarea")
            || element.is_html("select")
            || (element.is_html("input") && input_kind(element).required_applies());
        if native {
            return self.keeps_native(node, element, role, AriaAttribute::Required)
                && is_required(&self.tree, node);
        }
        supports(role, AriaAttribute::Required) && is_true(element, "aria-required")
    }

    fn invalid(&self, node: NodeId, element: &VirtualNode, role: Option<Role>) -> Option<Invalid> {
        let aria =
            token(element, "aria-invalid").filter(|_| supports(role, AriaAttribute::Invalid));
        match aria.as_deref() {
            None | Some("") => self
                .keeps_native(node, element, role, AriaAttribute::Invalid)
                .then(|| self.native_invalid(node))
                .flatten(),
            Some("false") => None,
            Some("grammar") => Some(Invalid::Grammar),
            Some("spelling") => Some(Invalid::Spelling),
            Some(_) => Some(Invalid::True),
        }
    }

    fn read_only_state(&self, node: NodeId, element: &VirtualNode, role: Option<Role>) -> bool {
        if element.is_html("textarea")
            || (element.is_html("input") && input_kind(element).readonly_applies())
        {
            return self.keeps_native(node, element, role, AriaAttribute::Readonly)
                && element.attributes().contains_key("readonly");
        }
        if !supports(role, AriaAttribute::Readonly) {
            return false;
        }
        match token(element, "aria-readonly").as_deref() {
            Some("true") => true,
            Some("false") => false,
            _ => {
                matches!(
                    role,
                    Some(Role::Gridcell | Role::Columnheader | Role::Rowheader)
                ) && self.in_read_only_grid(node)
            }
        }
    }

    /// Whether the nearest `grid` or `treegrid` above `node` that has an `aria-readonly` of
    /// `true` or `false` has `true`.
    fn in_read_only_grid(&self, node: NodeId) -> bool {
        successors(self.accessibility_parent(node), |&id| {
            self.accessibility_parent(id)
        })
        .find_map(|id| {
            let value = match token(self.tree.get(id)?, "aria-readonly")?.as_str() {
                "true" => true,
                "false" => false,
                _ => return None,
            };
            matches!(self.role(id), Some(Role::Grid | Role::Treegrid)).then_some(value)
        })
        .unwrap_or(false)
    }

    /// A missing value waits for the user, as `required` does, and the other constraints do not.
    fn native_invalid(&self, node: NodeId) -> Option<Invalid> {
        let tree = &self.tree;
        let eager = !is_required(tree, node)
            && validity(tree, node).is_some_and(|v| v.has_other_than(Constraint::ValueMissing));
        (is_user_invalid(tree, node) || eager).then_some(Invalid::True)
    }
}

fn toggle(on: bool) -> Toggle {
    if on { Toggle::True } else { Toggle::False }
}

fn supports(role: Option<Role>, attribute: AriaAttribute) -> bool {
    role.is_some_and(|role| role.supports(attribute))
}

/// The `true` or `false` of `name` on an element whose role supports `attribute`.
fn aria_bool(
    element: &VirtualNode,
    role: Option<Role>,
    name: &str,
    attribute: AriaAttribute,
) -> Option<bool> {
    if !supports(role, attribute) {
        return None;
    }
    match token(element, name).as_deref() {
        Some("true") => Some(true),
        Some("false") => Some(false),
        _ => None,
    }
}

fn pressed(element: &VirtualNode, role: Option<Role>) -> Option<Toggle> {
    if !supports(role, AriaAttribute::Pressed) {
        return None;
    }
    match token(element, "aria-pressed").as_deref() {
        Some("true") => Some(Toggle::True),
        Some("false") => Some(Toggle::False),
        Some("mixed") => Some(Toggle::Mixed),
        _ => None,
    }
}

fn current(element: &VirtualNode) -> Option<Current> {
    match token(element, "aria-current").as_deref() {
        None | Some("" | "false") => None,
        Some("page") => Some(Current::Page),
        Some("step") => Some(Current::Step),
        Some("location") => Some(Current::Location),
        Some("date") => Some(Current::Date),
        Some("time") => Some(Current::Time),
        Some(_) => Some(Current::True),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{Current, Invalid, States, Toggle};
    use crate::tests::page;
    use rstest::rstest;

    /// The states of the element `t` of `markup`.
    fn states_of(markup: &str) -> States {
        let (document, ids) = page(markup);
        document.accessibility_states(ids["t"])
    }

    const T: Option<Toggle> = Some(Toggle::True);
    const F: Option<Toggle> = Some(Toggle::False);
    const M: Option<Toggle> = Some(Toggle::Mixed);

    #[rstest]
    #[case::closed("", false, Some(false))]
    #[case::open("", true, Some(true))]
    #[case::aria_expanded_yields(r#"aria-expanded="true""#, false, Some(false))]
    #[case::listbox("multiple", true, None)]
    fn a_combobox_select_is_expanded_while_its_popup_is_open(
        #[case] attributes: &str,
        #[case] open: bool,
        #[case] want: Option<bool>,
    ) {
        let (mut document, ids) = crate::tests::page(&format!(
            r#"<select id="t" {attributes}><option>x</option></select>"#
        ));
        if open {
            assert!(document.open_popup(ids["t"]));
        }

        let tree = document.accessibility_tree();

        let Some(crate::Content::Element(data)) = tree.node(ids["t"]).map(|node| &node.content)
        else {
            panic!("the select is no element of the tree");
        };
        assert_eq!(data.states.expanded, want);
    }

    #[test]
    fn a_highlighted_option_of_an_open_popup_is_not_selected() {
        let (mut document, ids) = crate::tests::page(
            r#"<select id="t"><option id="a">a</option><option id="b">b</option></select>"#,
        );
        assert!(document.open_popup(ids["t"]));
        assert!(document.highlight(ids["b"], true));

        let tree = document.accessibility_tree();

        let selected = ["a", "b"].map(|id| match &tree.node(ids[id]).unwrap().content {
            crate::Content::Element(data) => data.states.selected,
            crate::Content::Text(_) => panic!("an option is no element of the tree"),
        });
        assert_eq!(selected, [Some(true), Some(false)]);
    }

    #[rstest]
    #[case::checked_checkbox(r#"<input id="t" type="checkbox" checked>"#, T)]
    #[case::unchecked_checkbox(r#"<input id="t" type="checkbox">"#, F)]
    #[case::checked_radio(r#"<input id="t" type="radio" checked>"#, T)]
    #[case::unchecked_radio(r#"<input id="t" type="radio">"#, F)]
    #[case::aria_true_is_ignored(r#"<input id="t" type="checkbox" aria-checked="true">"#, F)]
    #[case::aria_false_is_ignored(
        r#"<input id="t" type="checkbox" checked aria-checked="false">"#,
        T
    )]
    #[case::aria_mixed_is_ignored(r#"<input id="t" type="checkbox" aria-checked="mixed">"#, F)]
    #[case::checkbox_as_a_button(r#"<input id="t" type="checkbox" role="button" checked>"#, None)]
    #[case::checkbox_as_a_switch(r#"<input id="t" type="checkbox" role="switch" checked>"#, T)]
    #[case::aria_true(r#"<div id="t" role="checkbox" aria-checked="true"></div>"#, T)]
    #[case::aria_false(r#"<div id="t" role="checkbox" aria-checked="false"></div>"#, F)]
    #[case::aria_mixed(r#"<div id="t" role="checkbox" aria-checked="mixed"></div>"#, M)]
    #[case::required_role_without_the_attribute(r#"<div id="t" role="checkbox"></div>"#, F)]
    #[case::option_without_the_attribute(r#"<div id="t" role="option"></div>"#, None)]
    #[case::mixed_radio(r#"<div id="t" role="radio" aria-checked="mixed"></div>"#, F)]
    #[case::mixed_menuitemradio(
        r#"<div id="t" role="menuitemradio" aria-checked="mixed"></div>"#,
        F
    )]
    #[case::mixed_switch(r#"<div id="t" role="switch" aria-checked="mixed"></div>"#, F)]
    #[case::unsupported_role(r#"<div id="t" aria-checked="true"></div>"#, None)]
    #[case::trimmed_and_case_insensitive(
        r#"<div id="t" role="checkbox" aria-checked=" TRUE "></div>"#,
        T
    )]
    #[case::invalid_token_reads_as_absent(
        r#"<div id="t" role="checkbox" aria-checked="x"></div>"#,
        F
    )]
    #[case::invalid_token_on_an_option(
        r#"<div id="t" role="option" aria-checked="x"></div>"#,
        None
    )]
    fn checked_follows_the_native_state_then_aria(
        #[case] markup: &str,
        #[case] want: Option<Toggle>,
    ) {
        assert_eq!(states_of(markup).checked, want);
    }

    #[rstest]
    #[case::unchecked_checkbox(r#"<input id="t" type="checkbox">"#, M)]
    #[case::checked_checkbox(r#"<input id="t" type="checkbox" checked>"#, M)]
    #[case::radio(r#"<input id="t" type="radio">"#, F)]
    fn an_indeterminate_checkbox_alone_is_mixed(
        #[case] markup: &str,
        #[case] want: Option<Toggle>,
    ) {
        let (mut document, ids) = page(markup);
        document.set_indeterminate(ids["t"], true);

        assert_eq!(document.accessibility_states(ids["t"]).checked, want);
    }

    #[rstest]
    #[case::true_(r#"<div id="t" role="button" aria-pressed="true"></div>"#, T)]
    #[case::false_(r#"<div id="t" role="button" aria-pressed="false"></div>"#, F)]
    #[case::mixed(r#"<div id="t" role="button" aria-pressed="mixed"></div>"#, M)]
    #[case::link(r#"<div id="t" role="link" aria-pressed="true"></div>"#, None)]
    #[case::file_input(r#"<input id="t" type="file" aria-pressed="true">"#, None)]
    fn pressed_reads_aria_pressed_on_a_button(#[case] markup: &str, #[case] want: Option<Toggle>) {
        assert_eq!(states_of(markup).pressed, want);
    }

    #[rstest]
    #[case::closed_details(r#"<details><summary id="t">s</summary></details>"#, Some(false))]
    #[case::open_details(r#"<details open><summary id="t">s</summary></details>"#, Some(true))]
    #[case::aria_true(r#"<div id="t" role="button" aria-expanded="true"></div>"#, Some(true))]
    #[case::aria_false(
        r#"<div id="t" role="button" aria-expanded="false"></div>"#,
        Some(false)
    )]
    #[case::invalid_token(r#"<div id="t" role="button" aria-expanded="x"></div>"#, None)]
    #[case::file_input(r#"<input id="t" type="file" aria-expanded="true">"#, Some(true))]
    #[case::summary_as_a_note(
        r#"<details><summary id="t" role="note">s</summary></details>"#,
        None
    )]
    fn expanded_follows_the_details_then_aria(#[case] markup: &str, #[case] want: Option<bool>) {
        assert_eq!(states_of(markup).expanded, want);
    }

    #[rstest]
    #[case::selected_option(
        r#"<select multiple><option id="t" selected>a</option></select>"#,
        Some(true)
    )]
    #[case::unselected_option(
        r#"<select multiple><option id="t">a</option></select>"#,
        Some(false)
    )]
    #[case::aria_is_ignored_on_an_option(
        r#"<select multiple><option id="t" aria-selected="true">a</option></select>"#,
        Some(false)
    )]
    #[case::option_as_a_menuitem(
        r#"<select multiple><option id="t" role="menuitem" tabindex="0">a</option></select>"#,
        None
    )]
    #[case::tab_defaults_to_false(r#"<div id="t" role="tab"></div>"#, Some(false))]
    #[case::aria_true_on_a_row(r#"<div id="t" role="row" aria-selected="true"></div>"#, Some(true))]
    fn selected_follows_the_option_then_aria(#[case] markup: &str, #[case] want: Option<bool>) {
        assert_eq!(states_of(markup).selected, want);
    }

    #[rstest]
    #[case::required_input(r#"<input id="t" required>"#, true)]
    #[case::aria_false_is_ignored(r#"<input id="t" required aria-required="false">"#, true)]
    #[case::input_as_a_button(r#"<input id="t" role="button" required>"#, false)]
    #[case::radio_input(r#"<input id="t" type="radio" required>"#, true)]
    #[case::file_input(r#"<input id="t" type="file" required>"#, true)]
    #[case::role_of_its_own(r#"<input id="t" type="radio" role="radio" required>"#, true)]
    #[case::aria_true_on_a_textbox(
        r#"<div id="t" role="textbox" aria-required="true"></div>"#,
        true
    )]
    fn required_follows_the_native_state_then_aria(#[case] markup: &str, #[case] want: bool) {
        assert_eq!(states_of(markup).required, want);
    }

    #[rstest]
    #[case::text_input(r#"<input id="t" readonly>"#, true)]
    #[case::textarea(r#"<textarea id="t" readonly></textarea>"#, true)]
    #[case::checkbox(r#"<input id="t" type="checkbox" readonly>"#, false)]
    #[case::date_input(r#"<input id="t" type="date" readonly>"#, true)]
    #[case::aria_on_a_slider(r#"<div id="t" role="slider" aria-readonly="true"></div>"#, true)]
    #[case::input_as_a_button(r#"<input id="t" role="button" readonly>"#, false)]
    #[case::cell_of_a_read_only_grid(
        r#"<div role="grid" aria-readonly="true"><div role="row">
            <div id="t" role="gridcell"></div></div></div>"#,
        true
    )]
    #[case::column_header_of_a_read_only_treegrid(
        r#"<div role="treegrid" aria-readonly="true"><div role="row">
            <div id="t" role="columnheader"></div></div></div>"#,
        true
    )]
    #[case::row_header_of_a_read_only_grid(
        r#"<table role="grid" aria-readonly="true"><tr><th id="t" scope="row"></th></tr></table>"#,
        true
    )]
    #[case::cell_that_overrides_its_grid(
        r#"<div role="grid" aria-readonly="true"><div role="row">
            <div id="t" role="gridcell" aria-readonly="false"></div></div></div>"#,
        false
    )]
    #[case::read_only_cell_of_a_writable_grid(
        r#"<div role="grid" aria-readonly="false"><div role="row">
            <div id="t" role="gridcell" aria-readonly="true"></div></div></div>"#,
        true
    )]
    #[case::writable_grid_inside_a_read_only_one(
        r#"<div role="grid" aria-readonly="true"><div role="grid" aria-readonly="false">
            <div role="row"><div id="t" role="gridcell"></div></div></div></div>"#,
        false
    )]
    #[case::grid_without_a_value_inside_a_read_only_one(
        r#"<div role="grid" aria-readonly="true"><div role="grid">
            <div role="row"><div id="t" role="gridcell"></div></div></div></div>"#,
        true
    )]
    #[case::row_of_a_read_only_grid(
        r#"<div role="grid" aria-readonly="true"><div id="t" role="row"></div></div>"#,
        false
    )]
    fn read_only_follows_the_native_state_then_aria(#[case] markup: &str, #[case] want: bool) {
        assert_eq!(states_of(markup).read_only, want);
    }

    #[rstest]
    #[case::grammar("grammar", Some(Invalid::Grammar))]
    #[case::spelling("spelling", Some(Invalid::Spelling))]
    #[case::other("x", Some(Invalid::True))]
    #[case::false_("false", None)]
    #[case::empty("", None)]
    fn aria_invalid_reads_its_tokens(#[case] value: &str, #[case] want: Option<Invalid>) {
        let markup = format!(r#"<div id="t" role="textbox" aria-invalid="{value}"></div>"#);

        assert_eq!(states_of(&markup).invalid, want);
    }

    #[rstest]
    #[case::mismatch_at_load(r#"<input id="t" type="email" value="no">"#, Some(Invalid::True))]
    #[case::required_mismatch_waits(r#"<input id="t" type="email" value="no" required>"#, None)]
    #[case::aria_false_wins(r#"<input id="t" type="email" value="no" aria-invalid="false">"#, None)]
    #[case::mismatch_as_a_button(r#"<input id="t" type="email" value="no" role="button">"#, None)]
    #[case::aria_true_wins(r#"<input id="t" aria-invalid="true">"#, Some(Invalid::True))]
    #[case::empty_aria_falls_to_native(
        r#"<input id="t" type="email" value="no" aria-invalid="">"#,
        Some(Invalid::True)
    )]
    #[case::radio_in_a_required_group_waits(
        r#"<input type="radio" name="g" required><input id="t" type="radio" name="g">"#,
        None
    )]
    #[case::password_reads_aria(
        r#"<input id="t" type="password" aria-invalid="true">"#,
        Some(Invalid::True)
    )]
    #[case::date_reads_aria(
        r#"<input id="t" type="date" aria-invalid="true">"#,
        Some(Invalid::True)
    )]
    #[case::color_reads_aria(
        r#"<input id="t" type="color" aria-invalid="true">"#,
        Some(Invalid::True)
    )]
    #[case::file_reads_aria(
        r#"<input id="t" type="file" aria-invalid="true">"#,
        Some(Invalid::True)
    )]
    fn invalid_follows_aria_when_present_else_the_constraints(
        #[case] markup: &str,
        #[case] want: Option<Invalid>,
    ) {
        assert_eq!(states_of(markup).invalid, want);
    }

    #[rstest]
    #[case::required_input(r#"<input id="t" required>"#)]
    #[case::required_textarea(r#"<textarea id="t" required></textarea>"#)]
    #[case::radio_in_a_required_group(
        r#"<input type="radio" name="g" required><input id="t" type="radio" name="g">"#
    )]
    fn a_missing_value_reads_invalid_once_the_user_has_validity(#[case] markup: &str) {
        let (mut document, ids) = page(markup);
        let id = ids["t"];
        assert_eq!(document.accessibility_states(id).invalid, None);

        document.tree.set_user_validity(id, true);

        assert_eq!(
            document.accessibility_states(id).invalid,
            Some(Invalid::True)
        );
    }

    #[test]
    fn aria_invalid_false_on_a_required_file_input_after_user_validity_reads_none() {
        let (mut document, ids) =
            page(r#"<input id="t" type="file" required aria-invalid="false">"#);
        document.tree.set_user_validity(ids["t"], true);

        assert_eq!(document.accessibility_states(ids["t"]).invalid, None);
    }

    #[rstest]
    #[case::true_("true", Some(Current::True))]
    #[case::page("page", Some(Current::Page))]
    #[case::step("step", Some(Current::Step))]
    #[case::location("location", Some(Current::Location))]
    #[case::date("date", Some(Current::Date))]
    #[case::time("time", Some(Current::Time))]
    #[case::false_("false", None)]
    #[case::empty("", None)]
    #[case::other("x", Some(Current::True))]
    fn aria_current_reads_its_tokens(#[case] value: &str, #[case] want: Option<Current>) {
        let markup = format!(r#"<div id="t" aria-current="{value}"></div>"#);

        assert_eq!(states_of(&markup).current, want);
    }

    #[test]
    fn aria_busy_true_makes_an_element_busy() {
        assert!(states_of(r#"<div id="t" aria-busy="true"></div>"#).busy);
    }

    #[rstest]
    #[case::button(r#"<button id="t" disabled></button>"#, true)]
    #[case::aria_false_does_not_undo_it(
        r#"<button id="t" disabled aria-disabled="false"></button>"#,
        true
    )]
    #[case::aria_on_an_owner(
        r#"<div role="group" aria-disabled="true" aria-owns="t"></div><div id="t" tabindex="0"></div>"#,
        true
    )]
    #[case::aria_on_a_button_role(r#"<div id="t" role="button" aria-disabled="true"></div>"#, true)]
    #[case::aria_on_an_unsupported_role(r#"<div id="t" aria-disabled="true"></div>"#, false)]
    #[case::focusable_under_a_group(
        r#"<div role="group" aria-disabled="true"><div id="t" tabindex="0"></div></div>"#,
        true
    )]
    #[case::plain_under_a_group(
        r#"<div role="group" aria-disabled="true"><div id="t"></div></div>"#,
        false
    )]
    #[case::option_with_disabled(
        r#"<select multiple><option id="t" disabled></option></select>"#,
        true
    )]
    #[case::option_in_a_disabled_optgroup(
        r#"<select multiple><optgroup disabled><option id="t"></option></optgroup></select>"#,
        true
    )]
    #[case::fieldset(r#"<fieldset id="t" disabled></fieldset>"#, true)]
    #[case::button_in_a_disabled_fieldset(
        r#"<fieldset disabled><button id="t"></button></fieldset>"#,
        true
    )]
    #[case::button_in_the_first_legend(
        r#"<fieldset disabled><legend><button id="t"></button></legend></fieldset>"#,
        false
    )]
    #[case::file_input(r#"<input id="t" type="file" aria-disabled="true">"#, true)]
    #[case::password_input(r#"<input id="t" type="password" aria-disabled="true">"#, true)]
    #[case::date_input(r#"<input id="t" type="date" aria-disabled="true">"#, true)]
    #[case::focusable_separator(
        r#"<div id="t" role="separator" tabindex="0" aria-disabled="true"></div>"#,
        true
    )]
    #[case::unfocusable_separator(
        r#"<div id="t" role="separator" aria-disabled="true"></div>"#,
        false
    )]
    fn disabled_follows_the_native_state_then_aria(#[case] markup: &str, #[case] want: bool) {
        assert_eq!(states_of(markup).disabled, want);
    }

    #[test]
    fn a_text_node_and_an_unknown_id_have_no_states() {
        let (document, ids) = page(r#"<button id="t" disabled>x</button>"#);
        let text = document.tree().first_child(ids["t"]).unwrap();

        assert_eq!(document.accessibility_states(text), States::default());
        assert_eq!(document.accessibility_states(9999), States::default());
    }
}
