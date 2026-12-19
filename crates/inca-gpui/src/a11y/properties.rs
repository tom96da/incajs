// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The properties and the actions of a platform node.

use gpui::accesskit;
use inca_document::{
    AccessibleAction, AccessibleActions, Current, ElementData, HasPopup, Invalid, Orientation,
    Politeness, Toggle,
};

use super::actions::platform_action;

/// Writes what `data` carries to `node`, and makes it advertise exactly `actions`.
pub(super) fn write_properties(
    node: &mut accesskit::Node,
    data: &ElementData,
    actions: AccessibleActions,
    live: Option<Politeness>,
) {
    if !data.name.is_empty() {
        node.set_label(data.name.clone());
    }
    if !data.description.is_empty() {
        node.set_description(data.description.clone());
    }
    // The platform reads a value before the number of a range, so a range takes no whole text.
    if let (Some(text), None) = (&data.live_text, &data.range) {
        node.set_value(text.clone());
    }
    write_states(node, data);
    write_values(node, data);
    match live.or(data.live) {
        Some(Politeness::Polite) => node.set_live(accesskit::Live::Polite),
        Some(Politeness::Assertive) => node.set_live(accesskit::Live::Assertive),
        // An unset value inherits the politeness of an ancestor.
        Some(Politeness::Off) => node.set_live(accesskit::Live::Off),
        None => {}
    }
    if data.atomic == Some(true) {
        node.set_live_atomic();
    }
    for action in AccessibleAction::ALL {
        if actions.contains(action) {
            node.add_action(platform_action(action));
        } else {
            node.remove_action(platform_action(action));
        }
    }
}

fn toggled(toggle: Toggle) -> accesskit::Toggled {
    match toggle {
        Toggle::False => accesskit::Toggled::False,
        Toggle::True => accesskit::Toggled::True,
        Toggle::Mixed => accesskit::Toggled::Mixed,
    }
}

fn write_states(node: &mut accesskit::Node, data: &ElementData) {
    let states = &data.states;
    if states.disabled {
        node.set_disabled();
    }
    if let Some(toggle) = states.checked.or(states.pressed) {
        node.set_toggled(toggled(toggle));
    }
    if let Some(expanded) = states.expanded {
        node.set_expanded(expanded);
    }
    if let Some(selected) = states.selected {
        node.set_selected(selected);
    }
    if states.required {
        node.set_required();
    }
    if states.read_only {
        node.set_read_only();
    }
    if states.busy {
        node.set_busy();
    }
    if let Some(invalid) = states.invalid {
        node.set_invalid(match invalid {
            Invalid::True => accesskit::Invalid::True,
            Invalid::Grammar => accesskit::Invalid::Grammar,
            Invalid::Spelling => accesskit::Invalid::Spelling,
        });
    }
    if let Some(current) = states.current {
        node.set_aria_current(match current {
            Current::True => accesskit::AriaCurrent::True,
            Current::Page => accesskit::AriaCurrent::Page,
            Current::Step => accesskit::AriaCurrent::Step,
            Current::Location => accesskit::AriaCurrent::Location,
            Current::Date => accesskit::AriaCurrent::Date,
            Current::Time => accesskit::AriaCurrent::Time,
        });
    }
}

fn write_values(node: &mut accesskit::Node, data: &ElementData) {
    let properties = &data.properties;
    if let Some(placeholder) = &properties.placeholder {
        node.set_placeholder(placeholder.clone());
    }
    if let Some(level) = properties.level {
        node.set_level(level as usize);
    }
    if let Some(popup) = properties.has_popup {
        node.set_has_popup(match popup {
            HasPopup::Menu => accesskit::HasPopup::Menu,
            HasPopup::Listbox => accesskit::HasPopup::Listbox,
            HasPopup::Tree => accesskit::HasPopup::Tree,
            HasPopup::Grid => accesskit::HasPopup::Grid,
            HasPopup::Dialog => accesskit::HasPopup::Dialog,
        });
    }
    if let Some(orientation) = properties.orientation {
        node.set_orientation(match orientation {
            Orientation::Horizontal => accesskit::Orientation::Horizontal,
            Orientation::Vertical => accesskit::Orientation::Vertical,
        });
    }
    if properties.multiselectable {
        node.set_multiselectable();
    }
    if properties.modal {
        node.set_modal();
    }
    let Some(range) = &data.range else { return };
    if let Some(now) = range.now {
        node.set_numeric_value(now);
    }
    if let Some(min) = range.min {
        node.set_min_numeric_value(min);
    }
    if let Some(max) = range.max {
        node.set_max_numeric_value(max);
    }
    if let Some(step) = range.step {
        node.set_numeric_value_step(step);
    }
    if let Some(text) = &range.text {
        node.set_value(text.clone());
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::unwrap_used)]

    use gpui::accesskit;
    use inca_document::{
        AccessibleActions, Current, ElementData, HasPopup, Invalid, Orientation, Politeness,
        Properties, RangeValue, Role, States, Toggle,
    };
    use rstest::rstest;

    use super::write_properties;
    use crate::a11y::tests::data;

    fn written(data: &ElementData) -> accesskit::Node {
        let mut node = accesskit::Node::new(accesskit::Role::Button);
        write_properties(&mut node, data, AccessibleActions::default(), None);
        node
    }

    fn states(states: States) -> accesskit::Node {
        written(&ElementData {
            states,
            ..data(Role::Button)
        })
    }

    fn properties(properties: Properties) -> accesskit::Node {
        written(&ElementData {
            properties,
            ..data(Role::Button)
        })
    }

    #[rstest]
    #[case::name(ElementData { name: "n".to_owned(), ..data(Role::Button) }, |n: &accesskit::Node| n.label() == Some("n"))]
    #[case::description(ElementData { description: "d".to_owned(), ..data(Role::Button) }, |n: &accesskit::Node| n.description() == Some("d"))]
    #[case::placeholder(ElementData { properties: Properties { placeholder: Some("p".to_owned()), ..Properties::default() }, ..data(Role::Button) }, |n: &accesskit::Node| n.placeholder() == Some("p"))]
    fn each_text_is_written_to_its_property(
        #[case] element: ElementData,
        #[case] holds: fn(&accesskit::Node) -> bool,
    ) {
        assert!(holds(&written(&element)));
    }

    #[test]
    fn an_element_that_carries_nothing_writes_nothing() {
        let node = written(&data(Role::Button));

        assert_eq!(node, accesskit::Node::new(accesskit::Role::Button));
    }

    #[rstest]
    #[case::disabled(States { disabled: true, ..States::default() }, |n: &accesskit::Node| n.is_disabled())]
    #[case::required(States { required: true, ..States::default() }, |n: &accesskit::Node| n.is_required())]
    #[case::read_only(States { read_only: true, ..States::default() }, |n: &accesskit::Node| n.is_read_only())]
    #[case::busy(States { busy: true, ..States::default() }, |n: &accesskit::Node| n.is_busy())]
    #[case::expanded(States { expanded: Some(false), ..States::default() }, |n: &accesskit::Node| n.is_expanded() == Some(false))]
    #[case::selected(States { selected: Some(true), ..States::default() }, |n: &accesskit::Node| n.is_selected() == Some(true))]
    #[case::checked(States { checked: Some(Toggle::Mixed), ..States::default() }, |n: &accesskit::Node| n.toggled() == Some(accesskit::Toggled::Mixed))]
    #[case::pressed(States { pressed: Some(Toggle::True), ..States::default() }, |n: &accesskit::Node| n.toggled() == Some(accesskit::Toggled::True))]
    #[case::grammar(States { invalid: Some(Invalid::Grammar), ..States::default() }, |n: &accesskit::Node| n.invalid() == Some(accesskit::Invalid::Grammar))]
    #[case::spelling(States { invalid: Some(Invalid::Spelling), ..States::default() }, |n: &accesskit::Node| n.invalid() == Some(accesskit::Invalid::Spelling))]
    #[case::current(States { current: Some(Current::Page), ..States::default() }, |n: &accesskit::Node| n.aria_current() == Some(accesskit::AriaCurrent::Page))]
    fn each_state_maps_to_its_property(
        #[case] value: States,
        #[case] holds: fn(&accesskit::Node) -> bool,
    ) {
        assert!(holds(&states(value)));
    }

    #[rstest]
    #[case::menu(HasPopup::Menu, accesskit::HasPopup::Menu)]
    #[case::listbox(HasPopup::Listbox, accesskit::HasPopup::Listbox)]
    #[case::tree(HasPopup::Tree, accesskit::HasPopup::Tree)]
    #[case::grid(HasPopup::Grid, accesskit::HasPopup::Grid)]
    #[case::dialog(HasPopup::Dialog, accesskit::HasPopup::Dialog)]
    fn each_popup_maps_to_its_kind(#[case] popup: HasPopup, #[case] want: accesskit::HasPopup) {
        let node = properties(Properties {
            has_popup: Some(popup),
            ..Properties::default()
        });

        assert_eq!(node.has_popup(), Some(want));
    }

    #[rstest]
    #[case::level(Properties { level: Some(3), ..Properties::default() }, |n: &accesskit::Node| n.level() == Some(3))]
    #[case::orientation(Properties { orientation: Some(Orientation::Vertical), ..Properties::default() }, |n: &accesskit::Node| n.orientation() == Some(accesskit::Orientation::Vertical))]
    #[case::multiselectable(Properties { multiselectable: true, ..Properties::default() }, |n: &accesskit::Node| n.is_multiselectable())]
    #[case::modal(Properties { modal: true, ..Properties::default() }, |n: &accesskit::Node| n.is_modal())]
    fn each_of_level_orientation_and_the_flags_is_written(
        #[case] value: Properties,
        #[case] holds: fn(&accesskit::Node) -> bool,
    ) {
        assert!(holds(&properties(value)));
    }

    #[test]
    fn a_range_writes_its_values_and_its_text() {
        let node = written(&ElementData {
            range: Some(RangeValue {
                now: Some(2.0),
                min: Some(1.0),
                max: Some(9.0),
                step: Some(0.5),
                text: Some("two".to_owned()),
            }),
            ..data(Role::Slider)
        });

        assert_eq!(node.numeric_value(), Some(2.0));
        assert_eq!(node.min_numeric_value(), Some(1.0));
        assert_eq!(node.max_numeric_value(), Some(9.0));
        assert_eq!(node.numeric_value_step(), Some(0.5));
        assert_eq!(node.value(), Some("two"));
    }

    #[test]
    fn a_range_with_a_current_value_alone_writes_only_that() {
        let node = written(&ElementData {
            range: Some(RangeValue {
                now: Some(2.0),
                ..RangeValue::default()
            }),
            ..data(Role::Slider)
        });
        let mut want = accesskit::Node::new(accesskit::Role::Button);
        want.set_numeric_value(2.0);

        assert_eq!(node, want);
    }

    #[rstest]
    #[case::polite(Politeness::Polite, Some(accesskit::Live::Polite))]
    #[case::assertive(Politeness::Assertive, Some(accesskit::Live::Assertive))]
    #[case::off(Politeness::Off, Some(accesskit::Live::Off))]
    fn politeness_maps_to_live(#[case] live: Politeness, #[case] want: Option<accesskit::Live>) {
        let node = written(&ElementData {
            live: Some(live),
            ..data(Role::Status)
        });

        assert_eq!(node.live(), want);
    }

    #[test]
    fn an_atomic_region_writes_live_atomic() {
        let node = written(&ElementData {
            atomic: Some(true),
            ..data(Role::Status)
        });

        assert!(node.is_live_atomic());
    }

    #[test]
    fn a_whole_text_to_announce_is_the_value() {
        let node = written(&ElementData {
            live_text: Some("a b".to_owned()),
            ..data(Role::Status)
        });

        assert_eq!(node.value(), Some("a b"));
    }

    #[test]
    fn an_override_wins_over_the_politeness_of_the_element() {
        let element = ElementData {
            live: Some(Politeness::Assertive),
            ..data(Role::Button)
        };
        let mut node = accesskit::Node::new(accesskit::Role::Button);

        write_properties(
            &mut node,
            &element,
            AccessibleActions::default(),
            Some(Politeness::Off),
        );

        assert_eq!(node.live(), Some(accesskit::Live::Off));
    }

    #[test]
    fn a_range_has_no_whole_text_in_place_of_its_value() {
        let node = written(&ElementData {
            live_text: Some("a".to_owned()),
            range: Some(RangeValue {
                now: Some(2.0),
                ..RangeValue::default()
            }),
            ..data(Role::Slider)
        });

        assert_eq!(node.value(), None);
    }

    #[test]
    fn a_node_advertises_exactly_the_supported_actions() {
        let mut node = accesskit::Node::new(accesskit::Role::Button);
        // `gpui` adds `Focus` for a tracked handle.
        node.add_action(accesskit::Action::Focus);
        let mut document = inca_document::DocumentState::default();
        let div = document.create_node("div").unwrap();
        let actions = document.accessible_actions(div);

        write_properties(&mut node, &data(Role::Button), actions, None);

        for action in inca_document::AccessibleAction::ALL {
            assert_eq!(
                node.supports_action(super::platform_action(action)),
                actions.contains(action),
                "{action:?}"
            );
        }
    }

    #[test]
    fn a_focusable_node_does_not_advertise_blur() {
        let mut node = accesskit::Node::new(accesskit::Role::Button);
        let mut document = inca_document::DocumentState::default();
        let button = document.create_node("button").unwrap();

        write_properties(
            &mut node,
            &data(Role::Button),
            document.accessible_actions(button),
            None,
        );

        assert!(node.supports_action(accesskit::Action::Focus));
        assert!(!node.supports_action(accesskit::Action::Blur));
    }
}
