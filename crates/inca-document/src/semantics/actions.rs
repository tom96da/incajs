// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The actions that assistive technology may take on a node.

use std::iter::successors;
use std::rc::Rc;

use inca_node::form::{InputKind, input_kind, is_read_only_control};
use inca_node::tree::NodeId;

use super::AriaReferences;
use super::role::is_focusable;
use super::roles::{AriaAttribute, HtmlRole, Role};
use crate::DocumentState;
use crate::event::EventTargetId;

/// An action that assistive technology asks a node to take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessibleAction {
    /// Fires a click.
    Click,
    /// Moves the focus to the node.
    Focus,
    /// Scrolls the node into view.
    ScrollIntoView,
    /// Opens the context menu of the node.
    ShowContextMenu,
    /// Sets the selection of a text control.
    SetTextSelection,
    /// Replaces the whole value of a text control.
    SetValue,
    /// Replaces the selected text of a text control.
    ReplaceSelectedText,
    /// Raises the value of a slider, a spin button or a number or range `input`.
    Increment,
    /// Lowers the value of a slider, a spin button or a number or range `input`.
    Decrement,
}

impl AccessibleAction {
    /// Every action.
    pub const ALL: [Self; 9] = [
        Self::Click,
        Self::Focus,
        Self::ScrollIntoView,
        Self::ShowContextMenu,
        Self::SetTextSelection,
        Self::SetValue,
        Self::ReplaceSelectedText,
        Self::Increment,
        Self::Decrement,
    ];

    const fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// A set of [`AccessibleAction`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AccessibleActions(u16);

impl AccessibleActions {
    /// Whether `action` is in the set.
    #[must_use]
    pub fn contains(self, action: AccessibleAction) -> bool {
        self.0 & action.bit() != 0
    }

    fn insert(&mut self, action: AccessibleAction) {
        self.0 |= action.bit();
    }
}

/// Whether a node of `role` takes a click from assistive technology without a listener.
fn clickable(role: Option<Role>) -> bool {
    matches!(
        role,
        Some(
            Role::Button
                | Role::Checkbox
                | Role::Link
                | Role::Menuitem
                | Role::Menuitemcheckbox
                | Role::Menuitemradio
                | Role::Option
                | Role::Radio
                | Role::Switch
                | Role::Tab
                | Role::Treeitem
                | Role::Html(HtmlRole::Summary | HtmlRole::InputFile)
        )
    )
}

/// The elements that control where their active descendant is, with what each controls.
pub(crate) type Controllers = Vec<(NodeId, Vec<NodeId>)>;

impl DocumentState {
    /// The actions that assistive technology may take on `node`. Empty for a node that is not an
    /// element and an unknown id. A disabled element takes no click, no value change and no
    /// step, and a `readonly` text control takes no value change. An `input` that takes no text
    /// takes no selection and no value change.
    #[must_use]
    pub fn accessible_actions(&self, node: NodeId) -> AccessibleActions {
        let mut actions = AccessibleActions::default();
        let Some(element) = self.tree.get(node).filter(|node| node.is_element()) else {
            return actions;
        };
        let role = self.role(node);
        let states = self.accessibility_states(node);
        let text_control = element.text_control().is_some();
        let mut allow = |condition: bool, action| {
            if condition {
                actions.insert(action);
            }
        };
        allow(
            !states.disabled
                && (clickable(role)
                    || element.is_html("select")
                    || self
                        .listeners
                        .has_listener(EventTargetId::Node(node), "click")),
            AccessibleAction::Click,
        );
        allow(self.focus_target(node).is_some(), AccessibleAction::Focus);
        allow(true, AccessibleAction::ScrollIntoView);
        allow(true, AccessibleAction::ShowContextMenu);
        let takes_text = element.takes_text();
        allow(takes_text, AccessibleAction::SetTextSelection);
        let writable = !states.disabled && !is_read_only_control(&self.tree, node);
        allow(
            element.takes_value() && writable,
            AccessibleAction::SetValue,
        );
        allow(
            takes_text && writable,
            AccessibleAction::ReplaceSelectedText,
        );
        let steps = !states.disabled
            && match element.is_html("input").then(|| input_kind(element)) {
                Some(InputKind::Range) => true,
                Some(InputKind::Number) => writable,
                _ => !text_control && matches!(role, Some(Role::Slider | Role::Spinbutton)),
            };
        allow(steps, AccessibleAction::Increment);
        allow(steps, AccessibleAction::Decrement);
        actions
    }

    /// The element that takes the focus when assistive technology asks `node` to: `node` when it
    /// is focusable, else the focusable element whose `aria-activedescendant` can name `node`.
    #[must_use]
    pub fn focus_target(&self, node: NodeId) -> Option<NodeId> {
        let element = self.tree.get(node).filter(|node| node.is_element())?;
        if is_focusable(self, node, element) {
            return Some(node);
        }
        let attributes = element.attributes();
        if !attributes.contains_key("id") || !attributes.contains_key("role") {
            return None;
        }
        let ancestors: Vec<NodeId> = successors(self.accessibility_parent(node), |&id| {
            self.accessibility_parent(id)
        })
        .collect();
        ancestors
            .iter()
            .copied()
            .find(|&id| self.holds_active_descendant(id))
            .or_else(|| self.controller_of(&ancestors))
    }

    /// Whether `id` is focusable, has `aria-activedescendant` and has a role that supports it.
    fn holds_active_descendant(&self, id: NodeId) -> bool {
        self.tree.get(id).is_some_and(|element| {
            element.attributes().contains_key("aria-activedescendant")
                && is_focusable(self, id, element)
                && self
                    .role(id)
                    .is_some_and(|role| role.supports(AriaAttribute::Activedescendant))
        })
    }

    /// The `combobox`, `textbox` or `searchbox` with an active descendant that `aria-controls`
    /// one of `containers`.
    fn controller_of(&self, containers: &[NodeId]) -> Option<NodeId> {
        self.controllers()
            .iter()
            .find(|(_, controlled)| controlled.iter().any(|one| containers.contains(one)))
            .map(|&(id, _)| id)
    }

    /// Each element that can name an active descendant in what it controls, with what it controls,
    /// kept until the document or its interaction state changes.
    fn controllers(&self) -> Rc<Controllers> {
        let key = (self.revision(), self.tree.interaction_generation());
        if let Some((revision, interaction, controllers)) = &*self.controllers.borrow()
            && (*revision, *interaction) == key
        {
            return Rc::clone(controllers);
        }
        let controllers: Rc<Controllers> = Rc::new(
            self.tree
                .document_element()
                .map_or_default(|top| self.tree.subtree(top))
                .into_iter()
                .filter(|&id| self.holds_active_descendant(id))
                .filter_map(|id| Some((id, self.controlled_by(id)?)))
                .collect(),
        );
        *self.controllers.borrow_mut() = Some((key.0, key.1, Rc::clone(&controllers)));
        controllers
    }

    /// The elements that `aria-controls` of `id` names and that support `aria-activedescendant`,
    /// when `id` has a role that lets its active descendant be in one of them.
    pub(super) fn controlled_by(&self, id: NodeId) -> Option<Vec<NodeId>> {
        matches!(
            self.role(id),
            Some(Role::Combobox | Role::Textbox | Role::Searchbox)
        )
        .then(|| self.tree.aria_elements(id, "aria-controls"))
        .flatten()
        .map(|mut controlled| {
            controlled.retain(|&one| {
                self.role(one)
                    .is_some_and(|role| role.supports(AriaAttribute::Activedescendant))
            });
            controlled
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::AccessibleAction::{self, *};
    use super::AccessibleActions;
    use crate::DocumentState;
    use crate::event::EventTargetId;
    use crate::tests::page;
    use inca_node::tree::NodeId;
    use rstest::rstest;

    /// Registers a `click` listener on `node`.
    fn listen(document: &mut DocumentState, node: NodeId) {
        let added = document.add_listener(
            EventTargetId::Node(node),
            "click".into(),
            false,
            None,
            None,
            1,
        );
        added.unwrap();
    }

    /// The actions of `ALL` that the element `t` of `markup` supports.
    fn actions_of(markup: &str) -> Vec<AccessibleAction> {
        let (document, ids) = page(markup);
        let actions = document.accessible_actions(ids["t"]);
        AccessibleAction::ALL
            .into_iter()
            .filter(|&action| actions.contains(action))
            .collect()
    }

    #[rstest]
    #[case::button(r#"<button id="t"></button>"#, true)]
    #[case::disabled_button(r#"<button id="t" disabled></button>"#, false)]
    #[case::button_in_a_disabled_fieldset(
        r#"<fieldset disabled><legend>l</legend><button id="t"></button></fieldset>"#,
        false
    )]
    #[case::button_in_the_first_legend_of_a_disabled_fieldset(
        r#"<fieldset disabled><legend><button id="t"></button></legend></fieldset>"#,
        true
    )]
    #[case::aria_disabled_role_button(
        r#"<div id="t" role="button" aria-disabled="true"></div>"#,
        false
    )]
    #[case::checkbox(r#"<div id="t" role="checkbox"></div>"#, true)]
    #[case::link(r#"<div id="t" role="link"></div>"#, true)]
    #[case::menuitem(r#"<div id="t" role="menuitem"></div>"#, true)]
    #[case::menuitemcheckbox(r#"<div id="t" role="menuitemcheckbox"></div>"#, true)]
    #[case::menuitemradio(r#"<div id="t" role="menuitemradio"></div>"#, true)]
    #[case::option(r#"<div id="t" role="option"></div>"#, true)]
    #[case::radio(r#"<div id="t" role="radio"></div>"#, true)]
    #[case::switch(r#"<div id="t" role="switch"></div>"#, true)]
    #[case::tab(r#"<div id="t" role="tab"></div>"#, true)]
    #[case::treeitem(r#"<div id="t" role="treeitem"></div>"#, true)]
    #[case::summary(r#"<details><summary id="t">s</summary></details>"#, true)]
    #[case::file_input(r#"<input id="t" type="file">"#, true)]
    #[case::select(r#"<select id="t"></select>"#, true)]
    #[case::disabled_select(r#"<select id="t" disabled></select>"#, false)]
    #[case::disabled_option(r#"<select><option id="t" disabled></option></select>"#, false)]
    #[case::option_of_a_disabled_select(
        r#"<select disabled><option id="t"></option></select>"#,
        false
    )]
    #[case::plain_div(r#"<div id="t"></div>"#, false)]
    #[case::heading(r#"<h1 id="t">h</h1>"#, false)]
    fn click_follows_the_role_and_the_disabled_state(#[case] markup: &str, #[case] want: bool) {
        assert_eq!(actions_of(markup).contains(&Click), want);
    }

    #[test]
    fn a_div_takes_a_click_with_a_listener_of_its_own() {
        let (mut document, ids) = page(r#"<div id="t"></div>"#);
        listen(&mut document, ids["t"]);

        assert!(document.accessible_actions(ids["t"]).contains(Click));
    }

    #[test]
    fn a_disabled_div_takes_no_click_with_a_listener_of_its_own() {
        let (mut document, ids) = page(r#"<div id="t" role="group" aria-disabled="true"></div>"#);
        listen(&mut document, ids["t"]);

        assert!(!document.accessible_actions(ids["t"]).contains(Click));
    }

    #[test]
    fn a_div_takes_no_click_from_a_listener_of_its_parent() {
        let (mut document, ids) = page(r#"<div id="p"><div id="t"></div></div>"#);
        listen(&mut document, ids["p"]);

        assert!(!document.accessible_actions(ids["t"]).contains(Click));
    }

    #[rstest]
    #[case::focusable(r#"<div id="t" tabindex="0"></div>"#, true)]
    #[case::without_tabindex(r#"<div id="t"></div>"#, false)]
    fn focus_follows_focusability(#[case] markup: &str, #[case] want: bool) {
        assert_eq!(actions_of(markup).contains(&Focus), want);
    }

    #[rstest]
    #[case::descendant(
        r#"<div role="listbox" tabindex="0" aria-activedescendant=""><b id="t" role="option"></b></div>"#,
        true
    )]
    #[case::controlled(concat!(
        r#"<input role="combobox" aria-controls="l" aria-activedescendant="">"#,
        r#"<div id="l" role="listbox"><b id="t" role="option"></b></div>"#
    ), true)]
    #[case::controlled_element_without_support(concat!(
        r#"<input role="combobox" aria-controls="l" aria-activedescendant="">"#,
        r#"<div id="l"><b id="t" role="option"></b></div>"#
    ), false)]
    #[case::without_a_role(
        r#"<div role="listbox" tabindex="0" aria-activedescendant=""><b id="t"></b></div>"#,
        false
    )]
    #[case::container_not_focusable(
        r#"<div role="listbox" aria-activedescendant=""><b id="t" role="option"></b></div>"#,
        false
    )]
    #[case::container_role_without_it(
        r#"<div tabindex="0" aria-activedescendant=""><b id="t" role="option"></b></div>"#,
        false
    )]
    fn focus_is_offered_to_what_an_active_descendant_can_name(
        #[case] markup: &str,
        #[case] want: bool,
    ) {
        assert_eq!(actions_of(markup).contains(&Focus), want);
    }

    #[test]
    fn the_controller_of_an_option_follows_a_change_of_aria_controls() {
        let (mut document, ids) = page(concat!(
            r#"<input id="c" role="combobox" aria-controls="l" aria-activedescendant="">"#,
            r#"<div id="l" role="listbox"><b id="t" role="option"></b></div>"#,
        ));
        assert_eq!(document.focus_target(ids["t"]), Some(ids["c"]));

        document
            .remove_attribute(ids["c"], "aria-controls")
            .unwrap();

        assert_eq!(document.focus_target(ids["t"]), None);
    }

    #[test]
    fn any_element_takes_scroll_into_view_and_the_context_menu() {
        let actions = actions_of(r#"<div id="t"></div>"#);

        assert_eq!(actions, [ScrollIntoView, ShowContextMenu]);
    }

    #[test]
    fn a_text_node_and_an_unknown_id_take_no_action() {
        let (document, ids) = page(r#"<div id="t">x</div>"#);
        let text = document.tree().first_child(ids["t"]).unwrap();

        for node in [text, 9999] {
            assert_eq!(
                document.accessible_actions(node),
                AccessibleActions::default()
            );
        }
    }

    #[rstest]
    #[case::input(r#"<input id="t">"#, true)]
    #[case::textarea(r#"<textarea id="t"></textarea>"#, true)]
    #[case::readonly_input(r#"<input id="t" readonly>"#, true)]
    #[case::disabled_input(r#"<input id="t" disabled>"#, true)]
    #[case::role_textbox_div(r#"<div id="t" role="textbox"></div>"#, false)]
    #[case::checkbox_input(r#"<input id="t" type="checkbox">"#, false)]
    #[case::submit_input(r#"<input id="t" type="submit">"#, false)]
    #[case::range_input(r#"<input id="t" type="range">"#, false)]
    fn a_text_control_takes_a_selection(#[case] markup: &str, #[case] want: bool) {
        assert_eq!(actions_of(markup).contains(&SetTextSelection), want);
    }

    #[rstest]
    #[case::input(r#"<input id="t">"#, true)]
    #[case::textarea(r#"<textarea id="t"></textarea>"#, true)]
    #[case::readonly_input(r#"<input id="t" readonly>"#, false)]
    #[case::disabled_input(r#"<input id="t" disabled>"#, false)]
    #[case::readonly_input_as_a_button(r#"<input id="t" role="button" readonly>"#, false)]
    #[case::aria_readonly_keeps_the_native_value(r#"<input id="t" aria-readonly="true">"#, true)]
    #[case::role_textbox_div(r#"<div id="t" role="textbox"></div>"#, false)]
    #[case::checkbox_input(r#"<input id="t" type="checkbox">"#, false)]
    #[case::submit_input(r#"<input id="t" type="submit">"#, false)]
    fn a_text_control_takes_a_value_unless_it_is_read_only_or_disabled(
        #[case] markup: &str,
        #[case] want: bool,
    ) {
        let actions = actions_of(markup);

        assert_eq!(actions.contains(&SetValue), want);
        assert_eq!(actions.contains(&ReplaceSelectedText), want);
    }

    #[rstest]
    #[case::slider(r#"<div id="t" role="slider"></div>"#, true)]
    #[case::spinbutton(r#"<div id="t" role="spinbutton"></div>"#, true)]
    #[case::disabled_slider(r#"<div id="t" role="slider" aria-disabled="true"></div>"#, false)]
    #[case::button(r#"<button id="t"></button>"#, false)]
    #[case::range_input(r#"<input id="t" type="range">"#, true)]
    #[case::number_input(r#"<input id="t" type="number">"#, true)]
    #[case::disabled_range_input(r#"<input id="t" type="range" disabled>"#, false)]
    #[case::disabled_number_input(r#"<input id="t" type="number" disabled>"#, false)]
    #[case::readonly_range_input(r#"<input id="t" type="range" readonly>"#, true)]
    #[case::readonly_number_input(r#"<input id="t" type="number" readonly>"#, false)]
    #[case::slider_text_input(r#"<input id="t" role="slider">"#, false)]
    fn a_slider_spin_button_number_or_range_steps_when_the_user_can_change_it(
        #[case] markup: &str,
        #[case] want: bool,
    ) {
        let actions = actions_of(markup);

        assert_eq!(actions.contains(&Increment), want);
        assert_eq!(actions.contains(&Decrement), want);
    }

    #[rstest]
    #[case::number_input(r#"<input id="t" type="number">"#, true)]
    #[case::range_input(r#"<input id="t" type="range">"#, true)]
    fn a_native_number_or_range_input_takes_a_value(#[case] markup: &str, #[case] want: bool) {
        assert_eq!(actions_of(markup).contains(&SetValue), want);
    }

    #[test]
    fn a_range_input_takes_no_replaced_selection() {
        assert!(!actions_of(r#"<input id="t" type="range">"#).contains(&ReplaceSelectedText));
    }
}
