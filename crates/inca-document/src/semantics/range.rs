// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The values of a range widget: the native values of an HTML element, else the ARIA values.

use inca_node::form::{InputKind, Limits, input_kind, is_indeterminate, parse_number, step_grid};
use inca_node::tree::{AttributeValue, NodeId, VirtualNode, parse_float_value};

use super::role::is_focusable;
use super::roles::Role;
use crate::DocumentState;

/// The values of a slider, a spin button, a progress bar, a meter, a scroll bar or a focusable
/// separator.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RangeValue {
    /// The current value, `None` when there is none.
    pub now: Option<f64>,
    /// The smallest value.
    pub min: Option<f64>,
    /// The largest value.
    pub max: Option<f64>,
    /// The distance between two values, `None` when any value is allowed or none is known.
    pub step: Option<f64>,
    /// The text that stands for the value.
    pub text: Option<String>,
}

impl DocumentState {
    /// The values of `node` whose role is `role`, `None` for a role that is no range widget.
    pub(super) fn range_of(&self, node: NodeId, role: Option<Role>) -> Option<RangeValue> {
        let element = self.tree.get(node)?;
        let role = role.filter(|role| match role {
            Role::Slider | Role::Spinbutton | Role::Progressbar | Role::Meter | Role::Scrollbar => {
                true
            }
            // Only a focusable separator is a widget.
            Role::Separator => is_focusable(self, node, element),
            _ => false,
        })?;
        let number = |name| attribute_number(element, name);
        let input = element
            .is_html("input")
            .then(|| input_kind(element))
            .filter(|kind| matches!(kind, InputKind::Range | InputKind::Number));
        let mut range = if let Some(kind) = input {
            let limits = Limits::of(element, kind);
            RangeValue {
                now: parse_number(kind, &self.text_control_value(node)),
                min: limits.min,
                max: limits.max,
                step: step_grid(element, kind).map(|grid| grid.width.to_f64()),
                text: None,
            }
        } else if element.is_html("progress") {
            let max = number("max").filter(|&max| max > 0.0).unwrap_or(1.0);
            let value = number("value").filter(|&value| value > 0.0).unwrap_or(0.0);
            RangeValue {
                now: (!is_indeterminate(&self.tree, node)).then_some(value.min(max)),
                min: Some(0.0),
                max: Some(max),
                ..RangeValue::default()
            }
        } else if element.is_html("meter") {
            let min = number("min").unwrap_or(0.0);
            let max = number("max").unwrap_or(1.0).max(min);
            RangeValue {
                now: Some(number("value").unwrap_or(0.0).clamp(min, max)),
                min: Some(min),
                max: Some(max),
                ..RangeValue::default()
            }
        } else {
            let implicit = |value| (role != Role::Spinbutton).then_some(value);
            RangeValue {
                now: number("aria-valuenow"),
                min: number("aria-valuemin").or_else(|| implicit(0.0)),
                max: number("aria-valuemax").or_else(|| implicit(100.0)),
                ..RangeValue::default()
            }
        };
        range.text = element
            .attributes()
            .get("aria-valuetext")
            .map(AttributeValue::text);
        Some(range)
    }
}

fn attribute_number(element: &VirtualNode, name: &str) -> Option<f64> {
    parse_float_value(&element.attributes().get(name)?.text())
}

#[cfg(test)]
mod tests {
    use super::{RangeValue, Role};
    use crate::tests::page;
    use inca_node::form::RangeMotion;
    use rstest::rstest;

    fn range(markup: &str) -> Option<RangeValue> {
        let (document, ids) = page(markup);
        document.range_of(ids["t"], document.role(ids["t"]))
    }

    /// `[now, min, max, step]` of the element `t` of `markup`.
    fn numbers(markup: &str) -> Option<[Option<f64>; 4]> {
        range(markup).map(|range| [range.now, range.min, range.max, range.step])
    }

    #[rstest]
    #[case::native_wins(
        r#"<input id="t" type="range" min="10" max="20" step="2" value="14" aria-valuenow="1">"#,
        [Some(14.0), Some(10.0), Some(20.0), Some(2.0)]
    )]
    #[case::range_limits_by_default(
        r#"<input id="t" type="range" value="30">"#,
        [Some(30.0), Some(0.0), Some(100.0), Some(1.0)]
    )]
    #[case::empty_number(r#"<input id="t" type="number">"#, [None, None, None, Some(1.0)])]
    #[case::any_step(r#"<input id="t" type="number" step="any">"#, [None, None, None, None])]
    #[case::indeterminate_progress(
        r#"<progress id="t"></progress>"#,
        [None, Some(0.0), Some(1.0), None]
    )]
    #[case::progress_value(
        r#"<progress id="t" value="0.5"></progress>"#,
        [Some(0.5), Some(0.0), Some(1.0), None]
    )]
    #[case::progress_past_max(
        r#"<progress id="t" value="3" max="2"></progress>"#,
        [Some(2.0), Some(0.0), Some(2.0), None]
    )]
    #[case::progress_zero_max(
        r#"<progress id="t" value="1" max="0"></progress>"#,
        [Some(1.0), Some(0.0), Some(1.0), None]
    )]
    #[case::progress_negative_value(
        r#"<progress id="t" value="-1"></progress>"#,
        [Some(0.0), Some(0.0), Some(1.0), None]
    )]
    #[case::bare_meter(r#"<meter id="t"></meter>"#, [Some(0.0), Some(0.0), Some(1.0), None])]
    #[case::meter_max_below_min(
        r#"<meter id="t" min="5" max="2" value="9"></meter>"#,
        [Some(5.0), Some(5.0), Some(5.0), None]
    )]
    #[case::aria(
        r#"<div id="t" role="slider" aria-valuenow="3" aria-valuemin="1" aria-valuemax="9"></div>"#,
        [Some(3.0), Some(1.0), Some(9.0), None]
    )]
    #[case::aria_defaults(
        r#"<div id="t" role="slider"></div>"#,
        [None, Some(0.0), Some(100.0), None]
    )]
    #[case::spinbutton_has_no_default(
        r#"<div id="t" role="spinbutton"></div>"#,
        [None, None, None, None]
    )]
    #[case::focusable_separator(
        r#"<div id="t" role="separator" tabindex="0" aria-valuenow="30"></div>"#,
        [Some(30.0), Some(0.0), Some(100.0), None]
    )]
    #[case::unparsable(
        r#"<div id="t" role="spinbutton" aria-valuenow="abc"></div>"#,
        [None, None, None, None]
    )]
    #[case::parsed_up_to_the_tail(
        r#"<div id="t" role="spinbutton" aria-valuenow=" 5x"></div>"#,
        [Some(5.0), None, None, None]
    )]
    #[case::aria_on_a_text_input(
        r#"<input id="t" role="spinbutton" aria-valuenow="3">"#,
        [Some(3.0), None, None, None]
    )]
    fn a_range_widget_has_its_native_values_else_the_aria_ones(
        #[case] markup: &str,
        #[case] want: [Option<f64>; 4],
    ) {
        assert_eq!(numbers(markup), Some(want));
    }

    #[rstest]
    #[case::aria(r#"<div id="t" role="slider" aria-valuetext="low"></div>"#)]
    #[case::native(r#"<input id="t" type="range" aria-valuetext="low">"#)]
    fn aria_valuetext_is_the_text_of_the_value(#[case] markup: &str) {
        assert_eq!(
            range(markup).and_then(|range| range.text).as_deref(),
            Some("low")
        );
    }

    #[test]
    fn a_key_step_of_a_range_moves_its_accessible_value() {
        let (mut document, ids) = page(r#"<input id="t" type="range" value="50">"#);

        document.move_range(ids["t"], RangeMotion::Up);

        let role = document.role(ids["t"]);
        let range = document.range_of(ids["t"], role);
        assert_eq!(role, Some(Role::Slider));
        assert_eq!(range.and_then(|range| range.now), Some(51.0));
    }

    #[rstest]
    #[case::div(r#"<div id="t"></div>"#)]
    #[case::button(r#"<button id="t"></button>"#)]
    #[case::unfocusable_separator(r#"<div id="t" role="separator" aria-valuenow="3"></div>"#)]
    fn another_role_has_no_range(#[case] markup: &str) {
        assert_eq!(range(markup), None);
    }
}
