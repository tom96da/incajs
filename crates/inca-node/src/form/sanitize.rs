// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The value sanitization algorithm of each state of an `input`.

use super::decimal::Decimal;
use super::kind::{InputKind, input_kind};
use super::value_parse::{normalize_local_date_time, parse_number, step_grid};
use crate::input_text::sanitized;
use crate::tree::VirtualNode;

/// The value of `node` that the sanitization algorithm of its `type` state makes of `value`. A node
/// that is no HTML `input` gets `value` back. `color` turns a text into the value of a Color
/// `input`.
#[must_use]
pub fn sanitize_value(node: &VirtualNode, value: &str, color: &dyn Fn(&str) -> String) -> String {
    if !node.is_html("input") {
        return value.to_owned();
    }
    let kind = input_kind(node);
    match kind {
        InputKind::Text | InputKind::Search | InputKind::Telephone | InputKind::Password => {
            sanitized(value)
        }
        InputKind::Email if node.attributes().contains_key("multiple") => sanitized(value)
            .split(',')
            .map(trimmed)
            .collect::<Vec<_>>()
            .join(","),
        InputKind::Url | InputKind::Email => trimmed(&sanitized(value)),
        InputKind::Number
        | InputKind::Date
        | InputKind::Month
        | InputKind::Week
        | InputKind::Time => {
            parse_number(kind, value).map_or_else(String::new, |_| value.to_owned())
        }
        InputKind::LocalDateTime => normalize_local_date_time(value).unwrap_or_default(),
        InputKind::Range => range_value(node, value),
        InputKind::File => String::new(),
        InputKind::Color => color(value),
        _ => value.to_owned(),
    }
}

fn trimmed(text: &str) -> String {
    text.trim_matches(|c: char| c.is_ascii_whitespace())
        .to_owned()
}

/// The value of a Range `input` for `value`: the default halfway between the minimum and the
/// maximum for a text that is no number, held between them and on the step grid.
fn range_value(node: &VirtualNode, value: &str) -> String {
    let read = |name| {
        node.attributes()
            .get(name)
            .and_then(|value| Decimal::parse(&value.text()))
    };
    let min = read("min").unwrap_or_default();
    let max = read("max")
        .unwrap_or_else(|| Decimal::from(100))
        .max(min.clone());
    let parsed = Decimal::parse(value);
    let held = parsed
        .clone()
        .unwrap_or_else(|| min.add(&max.sub(&min).half()).rounded())
        .clamp(min.clone(), max.clone());
    let mut number = held.clone();
    if let Some(grid) = step_grid(node, InputKind::Range)
        && !held.steps_from(&grid.base, &grid.width).1
    {
        // The floor of half a width further on sends a halfway value toward positive infinity.
        let steps = held
            .add(&grid.width.half())
            .steps_from(&grid.base, &grid.width)
            .0;
        let near = grid.base.add(&grid.width.times(&steps));
        let on_grid = if near < min {
            near.add(&grid.width)
        } else if near > max {
            near.sub(&grid.width)
        } else {
            near
        };
        if on_grid >= min && on_grid <= max {
            number = on_grid.rounded();
        }
    }
    if parsed.as_ref() == Some(&number) {
        value.to_owned()
    } else {
        number.text()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::node;
    use crate::tree::VirtualTree;
    use rstest::rstest;

    /// `value` sanitized for an element `tag` carrying `attributes`.
    fn run(tag: &str, attributes: &[(&str, &str)], value: &str) -> String {
        let mut tree = VirtualTree::new();
        let id = node(&mut tree, tag);
        for (name, text) in attributes {
            tree.set_attribute(id, *name, *text).unwrap();
        }
        sanitize_value(tree.get(id).unwrap(), value, &|text| {
            format!("color:{text}")
        })
    }

    #[rstest]
    #[case::text("input", &[], "a\r\nb", "ab")]
    #[case::search("input", &[("type", "search")], "a\nb", "ab")]
    #[case::url("input", &[("type", "url")], "a\nb", "ab")]
    fn a_single_line_text_value_loses_its_line_breaks(
        #[case] tag: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] value: &str,
        #[case] want: &str,
    ) {
        assert_eq!(run(tag, attributes, value), want);
    }

    #[test]
    fn a_url_value_is_trimmed() {
        assert_eq!(run("input", &[("type", "url")], " a "), "a");
    }

    #[rstest]
    #[case::email(&[("type", "email")], " a@b ", "a@b")]
    #[case::each_part_of_a_list(&[("type", "email"), ("multiple", "")], " a@b , c@d ", "a@b,c@d")]
    fn an_email_value_is_trimmed(
        #[case] attributes: &[(&str, &str)],
        #[case] value: &str,
        #[case] want: &str,
    ) {
        assert_eq!(run("input", attributes, value), want);
    }

    #[rstest]
    #[case::a_textarea("textarea", &[], "a\r\nb")]
    #[case::a_checkbox("input", &[("type", "checkbox")], "a\nb")]
    fn a_value_with_line_breaks_stays_in_a_state_that_keeps_it(
        #[case] tag: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] value: &str,
    ) {
        assert_eq!(run(tag, attributes, value), value);
    }

    #[rstest]
    #[case::number("number", "abc")]
    #[case::date("date", "abc")]
    #[case::month("month", "abc")]
    #[case::week("week", "abc")]
    #[case::time("time", "abc")]
    #[case::local("datetime-local", "abc")]
    fn an_invalid_number_date_or_time_value_becomes_empty(#[case] kind: &str, #[case] value: &str) {
        assert_eq!(run("input", &[("type", kind)], value), "");
    }

    #[rstest]
    #[case::number("number", "1.5")]
    #[case::date("date", "2020-01-01")]
    #[case::time("time", "10:00")]
    fn a_valid_number_date_or_time_value_stays(#[case] kind: &str, #[case] value: &str) {
        assert_eq!(run("input", &[("type", kind)], value), value);
    }

    #[test]
    fn a_local_date_time_value_is_normalized() {
        assert_eq!(
            run("input", &[("type", "datetime-local")], "2020-01-01 10:00"),
            "2020-01-01T10:00"
        );
    }

    #[rstest]
    #[case::default("x", &[], "50")]
    #[case::between_the_limits("x", &[("min", "10"), ("max", "20")], "15")]
    #[case::maximum_below_minimum("x", &[("min", "10"), ("max", "5")], "10")]
    #[case::valid_value_stays("7", &[], "7")]
    fn a_range_that_is_no_number_gets_its_default(
        #[case] value: &str,
        #[case] limits: &[(&str, &str)],
        #[case] want: &str,
    ) {
        let attributes = [&[("type", "range")][..], limits].concat();

        assert_eq!(run("input", &attributes, value), want);
    }

    #[rstest]
    #[case::below_the_minimum("5", &[("min", "10")], "10")]
    #[case::above_the_maximum("150", &[], "100")]
    #[case::above_a_given_maximum("12", &[("max", "9")], "9")]
    #[case::off_the_step_down("12", &[("step", "5")], "10")]
    #[case::off_the_step_up("13", &[("step", "5")], "15")]
    #[case::step_counts_from_the_minimum("12", &[("min", "1"), ("step", "5")], "11")]
    #[case::halfway_goes_up("3", &[("step", "2")], "4")]
    #[case::halfway_below_the_base_goes_up("4", &[("value", "5"), ("step", "2")], "5")]
    #[case::step_held_by_the_maximum("99", &[("step", "5")], "100")]
    #[case::step_held_by_the_minimum("1", &[("min", "3"), ("step", "5")], "3")]
    #[case::default_off_the_step("x", &[("step", "30")], "60")]
    #[case::any_step_keeps_the_fraction("2.5", &[("step", "any")], "2.5")]
    #[case::on_the_step_keeps_its_text("2.50", &[("step", "0.5")], "2.50")]
    #[case::the_same_number_keeps_its_text("50.0", &[], "50.0")]
    #[case::halfway_of_a_decimal_step_goes_up("0.35", &[("step", "0.1")], "0.4")]
    #[case::the_float_above_a_step_goes_to_it("0.30000000000000004", &[("step", "0.1")], "0.3")]
    #[case::default_between_fraction_limits("x", &[("max", "1"), ("step", "any")], "0.5")]
    #[case::no_step_within_the_limits(
        "0.5", &[("max", "0.2"), ("step", "1"), ("value", "0.5")], "0.2"
    )]
    fn a_range_value_is_held_between_its_limits_and_on_its_step(
        #[case] value: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] want: &str,
    ) {
        let attributes = [&[("type", "range")][..], attributes].concat();

        assert_eq!(run("input", &attributes, value), want);
    }

    #[test]
    fn a_file_input_has_no_text_value() {
        assert_eq!(run("input", &[("type", "file")], "x"), "");
    }

    #[test]
    fn a_color_is_what_the_given_function_makes_of_the_value() {
        assert_eq!(run("input", &[("type", "color")], "red"), "color:red");
    }
}
