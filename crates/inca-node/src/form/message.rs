// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The text that explains why a control fails its constraints.

use super::candidate::Control;
use super::kind::InputKind;
use super::validity::{Constraint, validity};
use super::value_format::{format_time, format_value, step_shows_seconds};
use super::value_parse::{Limits, nearest_step_values, parse_float, parse_number};
use crate::tree::{ControlState, NodeId, VirtualTree, parse_non_negative_saturating};

const VALUE_MISSING: &str = "Please fill out this field.";
const VALUE_MISSING_CHECKBOX: &str = "Please check this box if you want to proceed.";
const VALUE_MISSING_RADIO: &str = "Please select one of these options.";
const EMAIL_MISSING_AT: &str =
    "Please include an '@' in the email address. '{}' is missing an '@'.";
const EMAIL_NOTHING_AFTER: &str = "Please enter a part following '@'. '{}' is incomplete.";
const EMAIL_NOTHING_BEFORE: &str = "Please enter a part followed by '@'. '{}' is incomplete.";
const EMAIL_SECOND_AT: &str = "A part following '@' should not contain the symbol '@'.";
const EMAIL_SYMBOL_BEFORE: &str = "A part followed by '@' should not contain the symbol '{}'.";
const EMAIL_SYMBOL_AFTER: &str = "A part following '@' should not contain the symbol '{}'.";
const EMAIL_OTHER: &str = "Please enter an email address.";
const EMAIL_EMPTY: &str = "Please enter a non-empty email address.";
const URL: &str = "Please enter a URL.";
const PATTERN: &str = "Please match the requested format.";
const TOO_LONG: &str = concat!(
    "Please shorten this text to {} characters or less ",
    "(you are currently using {} characters)."
);
const TOO_SHORT: &str = concat!(
    "Please lengthen this text to {} characters or more ",
    "(you are currently using {} {})."
);
const NUMBER_UNDERFLOW: &str = "Value must be greater than or equal to {}.";
const NUMBER_OVERFLOW: &str = "Value must be less than or equal to {}.";
const DATE_UNDERFLOW: &str = "Value must be {} or later.";
const DATE_OVERFLOW: &str = "Value must be {} or earlier.";
const TIME_BETWEEN: &str = "Value must be between {} and {}.";
const REVERSED_RANGE: &str = "Minimum value ({}) must be less than the maximum value ({}).";
const STEP_TWO: &str = "Please enter a valid value. The two nearest valid values are {} and {}.";
const STEP_ONE: &str = "Please enter a valid value. The nearest valid value is {}.";
const BAD_NUMBER: &str = "Please enter a number.";
const BAD_DATE: &str =
    "Please enter a valid value. The field is incomplete or has an invalid date.";

/// The constraints in the order that picks the message when several hold.
const ORDER: [Constraint; 10] = [
    Constraint::CustomError,
    Constraint::ValueMissing,
    Constraint::TypeMismatch,
    Constraint::PatternMismatch,
    Constraint::TooLong,
    Constraint::TooShort,
    Constraint::RangeUnderflow,
    Constraint::RangeOverflow,
    Constraint::StepMismatch,
    Constraint::BadInput,
];

/// Fills the `{}` of `template` with `parts` in order.
fn fill(template: &str, parts: &[&str]) -> String {
    parts.iter().fold(template.to_owned(), |text, part| {
        text.replacen("{}", part, 1)
    })
}

/// The message of the first constraint the control `id` suffers from, in English. `""` for a node
/// that is no candidate for constraint validation and for one that satisfies its constraints.
#[must_use]
pub fn validation_message(tree: &VirtualTree, id: NodeId) -> String {
    let (Some(states), Some(control)) = (validity(tree, id), Control::new(tree, id)) else {
        return String::new();
    };
    ORDER
        .iter()
        .find(|&&constraint| states.has(constraint))
        .map_or_else(String::new, |&constraint| match constraint {
            Constraint::CustomError => tree
                .control_state(id)
                .map_or("", ControlState::custom_validity)
                .to_owned(),
            Constraint::ValueMissing => match control.kind {
                Some(InputKind::Checkbox) => VALUE_MISSING_CHECKBOX,
                Some(InputKind::Radio) => VALUE_MISSING_RADIO,
                _ => VALUE_MISSING,
            }
            .to_owned(),
            Constraint::TypeMismatch => type_mismatch(&control),
            Constraint::PatternMismatch => PATTERN.to_owned(),
            Constraint::TooLong => {
                let (max, length) = lengths(&control, "maxlength");
                fill(TOO_LONG, &[&max.to_string(), &length.to_string()])
            }
            Constraint::TooShort => {
                let (min, length) = lengths(&control, "minlength");
                let word = if length == 1 {
                    "character"
                } else {
                    "characters"
                };
                fill(TOO_SHORT, &[&min.to_string(), &length.to_string(), word])
            }
            Constraint::RangeUnderflow | Constraint::RangeOverflow => range(
                &control,
                constraint,
                states.has(Constraint::RangeUnderflow) && states.has(Constraint::RangeOverflow),
            ),
            Constraint::StepMismatch => step(&control),
            Constraint::BadInput => match control.kind {
                Some(InputKind::Number) => BAD_NUMBER,
                _ => BAD_DATE,
            }
            .to_owned(),
        })
}

/// The limit of `control` in the attribute `name`, as the field shows it: the attribute text of
/// a number and the formatted value of a date or time.
fn limit(control: &Control, kind: InputKind, name: &str) -> String {
    let text = control.attribute(name).unwrap_or_default();
    match parse_number(kind, &text) {
        Some(number) if kind != InputKind::Number => format_value(control.node, kind, number),
        _ => text,
    }
}

/// The maximum or minimum named by `name`, and the length of the value in UTF-16 units.
fn lengths(control: &Control, name: &str) -> (u32, usize) {
    let limit = control
        .attribute(name)
        .and_then(|text| parse_non_negative_saturating(&text))
        .unwrap_or_default();
    (limit, control.value.encode_utf16().count())
}

fn type_mismatch(control: &Control) -> String {
    if control.kind != Some(InputKind::Email) {
        return URL.to_owned();
    }
    let address = if control.has("multiple") {
        control
            .value
            .split(',')
            .map(str::trim_ascii)
            .find(|address| !super::grammar::is_email(address))
            .unwrap_or_default()
    } else {
        control.value
    };
    if address.is_empty() {
        return EMAIL_EMPTY.to_owned();
    }
    match address.split_once('@') {
        None => fill(EMAIL_MISSING_AT, &[address]),
        Some(("", _)) => fill(EMAIL_NOTHING_BEFORE, &[address]),
        Some((_, "")) => fill(EMAIL_NOTHING_AFTER, &[address]),
        Some((_, domain)) if domain.contains('@') => EMAIL_SECOND_AT.to_owned(),
        Some((local, domain)) => {
            let space = |part: &str| {
                part.chars()
                    .find(|c| [' ', '\u{a0}', '\u{3000}'].contains(c))
            };
            let symbol = |template, c: char| fill(template, &[c.encode_utf8(&mut [0; 4])]);
            space(local)
                .map(|c| symbol(EMAIL_SYMBOL_BEFORE, c))
                .or_else(|| space(domain).map(|c| symbol(EMAIL_SYMBOL_AFTER, c)))
                .unwrap_or_else(|| EMAIL_OTHER.to_owned())
        }
    }
}

/// The `min` and `max` of a time control whose range runs across midnight.
fn reversed_time(control: &Control) -> Option<(f64, f64)> {
    if control.kind != Some(InputKind::Time) {
        return None;
    }
    let limits = Limits::of(control.node, InputKind::Time);
    limits.min.zip(limits.max).filter(|(min, max)| min > max)
}

fn range(control: &Control, constraint: Constraint, reversed: bool) -> String {
    let kind = control.kind.unwrap_or(InputKind::Text);
    if let Some((min, max)) = reversed_time(control) {
        // One limit with seconds gives both seconds, so `limit` cannot write them one by one.
        let seconds = step_shows_seconds(control.node, kind)
            || [min, max].iter().any(|at| at % 60_000.0 != 0.0);
        return fill(
            TIME_BETWEEN,
            &[&format_time(min, seconds), &format_time(max, seconds)],
        );
    }
    let (min, max) = (limit(control, kind, "min"), limit(control, kind, "max"));
    if reversed {
        return fill(REVERSED_RANGE, &[&min, &max]);
    }
    let number = kind == InputKind::Number;
    match (constraint, number) {
        (Constraint::RangeUnderflow, true) => fill(NUMBER_UNDERFLOW, &[&min]),
        (Constraint::RangeUnderflow, false) => fill(DATE_UNDERFLOW, &[&min]),
        (_, true) => fill(NUMBER_OVERFLOW, &[&max]),
        (_, false) => fill(DATE_OVERFLOW, &[&max]),
    }
}

fn step(control: &Control) -> String {
    let kind = control.kind.unwrap_or(InputKind::Text);
    if let (Some((min, _)), Some(value)) =
        (reversed_time(control), parse_number(kind, control.value))
    {
        // A neighbor could lie across midnight, so the text names the limit at the far end.
        return if value >= min {
            fill(DATE_OVERFLOW, &[&limit(control, kind, "max")])
        } else {
            fill(DATE_UNDERFLOW, &[&limit(control, kind, "min")])
        };
    }
    let digits = decimals(control);
    let show = |at: f64| {
        if kind == InputKind::Number {
            decimal(at, digits)
        } else {
            format_value(control.node, kind, at)
        }
    };
    // A step mismatch holds only for a value that parses.
    let number = parse_number(kind, control.value).unwrap_or_default();
    match nearest_step_values(control.node, kind, number) {
        (Some(below), Some(above)) => fill(STEP_TWO, &[&show(below), &show(above)]),
        (Some(only), None) | (None, Some(only)) => fill(STEP_ONE, &[&show(only)]),
        // Only a time loses both neighbors, and its text then names the value itself.
        (None, None) => fill(STEP_ONE, &[&show(number)]),
    }
}

/// The number of fraction digits of a number text, at most 100.
fn fraction_digits(text: &str) -> usize {
    let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let fraction = mantissa
        .split_once('.')
        .map_or(0, |(_, digits)| digits.len());
    let shift = exponent.parse::<i64>().unwrap_or(0);
    usize::try_from(i64::try_from(fraction).unwrap_or(0).saturating_sub(shift))
        .unwrap_or(0)
        .min(100)
}

/// The fraction digits a step neighbor is written with: the most of the `step` and the base
/// texts.
fn decimals(control: &Control) -> usize {
    let number = |name| {
        control
            .attribute(name)
            .filter(|text| parse_float(text).is_some())
    };
    // The current value stays out, since its digits would bring the f64 error into the text.
    [number("step"), number("min").or_else(|| number("value"))]
        .into_iter()
        .flatten()
        .map(|text| fraction_digits(&text))
        .max()
        .unwrap_or(0)
}

/// `number` with `digits` fraction digits and no trailing zero.
fn decimal(number: f64, digits: usize) -> String {
    let text = format!("{number:.digits$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::form::sanitize_value;
    use crate::tests::page;
    use rstest::rstest;

    /// The message of the control `x` of `markup` after `value` was set, as a user edit when
    /// `user_edit`.
    fn message(markup: &str, value: &str, user_edit: bool) -> String {
        let mut page = page(markup);
        page.set("x", value, user_edit);

        validation_message(&page.tree, page.id("x"))
    }

    #[rstest]
    #[case::text("<input id=x required>", "", "Please fill out this field.")]
    #[case::textarea(
        "<textarea id=x required></textarea>",
        "",
        "Please fill out this field."
    )]
    #[case::checkbox(
        "<input id=x type=checkbox required>",
        "",
        "Please check this box if you want to proceed."
    )]
    #[case::radio_group(
        "<input id=x type=radio name=g><input type=radio name=g required>",
        "",
        "Please select one of these options."
    )]
    #[case::pattern_without_the_title(
        "<input id=x pattern='[a-c]+' title=three>",
        "abd",
        "Please match the requested format."
    )]
    #[case::url("<input id=x type=url>", "a", "Please enter a URL.")]
    #[case::number_underflow(
        "<input id=x type=number min=5.50 max=7>",
        "4",
        "Value must be greater than or equal to 5.50."
    )]
    #[case::number_overflow(
        "<input id=x type=number min=5 max=7>",
        "8",
        "Value must be less than or equal to 7."
    )]
    #[case::bad_number("<input id=x type=number>", "x", "Please enter a number.")]
    #[case::bad_date(
        "<input id=x type=date>",
        "x",
        "Please enter a valid value. The field is incomplete or has an invalid date."
    )]
    fn a_constraint_has_its_message(#[case] markup: &str, #[case] value: &str, #[case] want: &str) {
        assert_eq!(message(markup, value, false), want);
    }

    #[rstest]
    #[case::too_long(
        "<input id=x maxlength=2>",
        "abc",
        "Please shorten this text to 2 characters or less (you are currently using 3 characters)."
    )]
    #[case::too_short(
        "<input id=x minlength=3>",
        "ab",
        "Please lengthen this text to 3 characters or more (you are currently using 2 characters)."
    )]
    #[case::too_short_with_one_character(
        "<input id=x minlength=3>",
        "a",
        "Please lengthen this text to 3 characters or more (you are currently using 1 character)."
    )]
    #[case::length_in_utf16_units(
        "<input id=x maxlength=1>",
        "\u{1F600}",
        "Please shorten this text to 1 characters or less (you are currently using 2 characters)."
    )]
    fn a_length_message_counts_the_characters_after_an_edit(
        #[case] markup: &str,
        #[case] value: &str,
        #[case] want: &str,
    ) {
        assert_eq!(message(markup, value, true), want);
    }

    #[test]
    fn a_line_break_of_a_textarea_counts_as_one_character() {
        assert_eq!(
            message("<textarea id=x minlength=4></textarea>", "a\nb", true),
            "Please lengthen this text to 4 characters or more (you are currently using 3 characters)."
        );
    }

    #[rstest]
    #[case::too_long_by_script("<input id=x maxlength=2>", "abc")]
    #[case::too_short_by_script("<input id=x minlength=3>", "ab")]
    #[case::textarea_too_short_by_script("<textarea id=x minlength=3></textarea>", "ab")]
    #[case::textarea_too_long_by_script("<textarea id=x maxlength=2></textarea>", "abc")]
    fn a_script_value_is_never_too_long_or_too_short(#[case] markup: &str, #[case] value: &str) {
        assert_eq!(message(markup, value, false), "");
    }

    #[test]
    fn a_number_a_script_sets_to_text_is_sanitized_and_has_no_message() {
        let mut page = page("<input id=x type=number>");
        let node = page.id("x");
        let value = sanitize_value(page.tree.get(node).unwrap(), "abc", &|text| text.to_owned());
        page.set("x", &value, false);

        assert_eq!(validation_message(&page.tree, node), "");
    }

    #[rstest]
    #[case::no_at(
        "a",
        "Please include an '@' in the email address. 'a' is missing an '@'."
    )]
    #[case::nothing_after("a@", "Please enter a part following '@'. 'a@' is incomplete.")]
    #[case::nothing_before("@b", "Please enter a part followed by '@'. '@b' is incomplete.")]
    #[case::second_at("a@b@c", "A part following '@' should not contain the symbol '@'.")]
    #[case::another_mismatch("a@-b", "Please enter an email address.")]
    fn an_email_mismatch_has_a_message_by_its_value(#[case] value: &str, #[case] want: &str) {
        assert_eq!(message("<input id=x type=email>", value, false), want);
    }

    #[rstest]
    #[case::at_the_end("a@b,", "Please enter a non-empty email address.")]
    #[case::at_the_start(",a@b", "Please enter a non-empty email address.")]
    #[case::in_the_middle("a@b,,c@d", "Please enter a non-empty email address.")]
    #[case::alone(",", "Please enter a non-empty email address.")]
    #[case::of_spaces("a@b, ", "Please enter a non-empty email address.")]
    #[case::before_a_failing_address(",a", "Please enter a non-empty email address.")]
    #[case::after_a_failing_address(
        "a,",
        "Please include an '@' in the email address. 'a' is missing an '@'."
    )]
    #[case::of_a_non_breaking_space(
        "a@b,\u{a0}",
        "Please include an '@' in the email address. '\u{a0}' is missing an '@'."
    )]
    #[case::padded_before_the_at(
        "a@b,\u{a0}c@d",
        "A part followed by '@' should not contain the symbol '\u{a0}'."
    )]
    #[case::padded_after_the_at(
        "a@b,c@d\u{3000}",
        "A part following '@' should not contain the symbol '\u{3000}'."
    )]
    #[case::space_before_the_at(
        "a b@c",
        "A part followed by '@' should not contain the symbol ' '."
    )]
    #[case::space_after_the_at("a@b c", "A part following '@' should not contain the symbol ' '.")]
    fn an_email_list_names_its_first_entry_that_fails(#[case] value: &str, #[case] want: &str) {
        assert_eq!(
            message("<input id=x type=email multiple>", value, false),
            want
        );
    }

    #[rstest]
    #[case::time(
        "<input id=x type=time step=3600>",
        "10:30",
        "Please enter a valid value. The two nearest valid values are 10:00\u{202f}AM and 11:00\u{202f}AM."
    )]
    #[case::time_in_a_range_within_a_day(
        "<input id=x type=time min=02:00 max=22:00 step=3600>",
        "12:30",
        "Please enter a valid value. The two nearest valid values are 12:00\u{202f}PM and 1:00\u{202f}PM."
    )]
    #[case::time_with_a_maximum_only(
        "<input id=x type=time max=02:00 step=3600 value=23:30>",
        "01:00",
        "Please enter a valid value. The two nearest valid values are 12:30\u{202f}AM and 1:30\u{202f}AM."
    )]
    #[case::upper_neighbor_at_midnight(
        "<input id=x type=time step=3600>",
        "23:30",
        "Please enter a valid value. The nearest valid value is 11:00\u{202f}PM."
    )]
    #[case::last_minute_of_the_day(
        "<input id=x type=time step=3600>",
        "23:59",
        "Please enter a valid value. The nearest valid value is 11:00\u{202f}PM."
    )]
    #[case::last_grid_value_of_the_day("<input id=x type=time step=3600>", "23:00", "")]
    #[case::grid_off_the_hour_past_midnight(
        "<input id=x type=time step=3600 value=00:30>",
        "23:45",
        "Please enter a valid value. The nearest valid value is 11:30\u{202f}PM."
    )]
    #[case::two_hour_step_past_midnight(
        "<input id=x type=time step=7200>",
        "23:30",
        "Please enter a valid value. The nearest valid value is 10:00\u{202f}PM."
    )]
    #[case::seconds_step_past_midnight(
        "<input id=x type=time step=7>",
        "23:59:59",
        "Please enter a valid value. The nearest valid value is 11:59:54\u{202f}PM."
    )]
    #[case::lower_neighbor_before_midnight(
        "<input id=x type=time step=3600 value=00:30>",
        "00:10",
        "Please enter a valid value. The nearest valid value is 12:30\u{202f}AM."
    )]
    #[case::lower_neighbor_under_a_maximum(
        "<input id=x type=time max=02:00 step=3600 value=23:30>",
        "00:00",
        "Please enter a valid value. The nearest valid value is 12:30\u{202f}AM."
    )]
    #[case::no_neighbor_in_the_day_under_a_maximum(
        "<input id=x type=time max=00:20 step=3600 value=00:30>",
        "00:10",
        "Please enter a valid value. The nearest valid value is 12:10\u{202f}AM."
    )]
    #[case::no_neighbor_at_midnight(
        "<input id=x type=time max=00:20 step=3600 value=00:30>",
        "00:00",
        "Please enter a valid value. The nearest valid value is 12:00\u{202f}AM."
    )]
    #[case::no_neighbor_at_the_maximum(
        "<input id=x type=time max=00:20 step=3600 value=00:30>",
        "00:20",
        "Please enter a valid value. The nearest valid value is 12:20\u{202f}AM."
    )]
    #[case::no_neighbor_in_seconds(
        "<input id=x type=time max=00:00:05 step=20 value=00:00:10>",
        "00:00:03",
        "Please enter a valid value. The nearest valid value is 12:00:03\u{202f}AM."
    )]
    #[case::time_in_seconds(
        "<input id=x type=time step=30>",
        "10:00:15",
        "Please enter a valid value. The two nearest valid values are 10:00:00\u{202f}AM and 10:00:30\u{202f}AM."
    )]
    #[case::time_in_milliseconds(
        "<input id=x type=time step=0.5>",
        "10:00:00.25",
        "Please enter a valid value. The two nearest valid values are 10:00:00\u{202f}AM and 10:00:00.500\u{202f}AM."
    )]
    #[case::date(
        "<input id=x type=date step=2>",
        "2020-01-02",
        "Please enter a valid value. The two nearest valid values are 01/01/2020 and 01/03/2020."
    )]
    #[case::month(
        "<input id=x type=month step=2>",
        "2020-02",
        "Please enter a valid value. The two nearest valid values are January 2020 and March 2020."
    )]
    #[case::local_date_and_time(
        "<input id=x type=datetime-local step=3600>",
        "2020-01-01T10:30",
        "Please enter a valid value. The two nearest valid values are 01/01/2020, 10:00\u{202f}AM and 01/01/2020, 11:00\u{202f}AM."
    )]
    #[case::one_neighbor(
        "<input id=x type=number min=0 max=1 step=2>",
        "1",
        "Please enter a valid value. The nearest valid value is 0."
    )]
    #[case::decimal_step(
        "<input id=x type=number step=0.1>",
        "0.35",
        "Please enter a valid value. The two nearest valid values are 0.3 and 0.4."
    )]
    #[case::base_from_the_value_attribute_after_a_script_value(
        "<input id=x type=number step=2 value=1>",
        "2",
        "Please enter a valid value. The two nearest valid values are 1 and 3."
    )]
    #[case::negative(
        "<input id=x type=number step=2 min=-5>",
        "-2",
        "Please enter a valid value. The two nearest valid values are -3 and -1."
    )]
    #[case::trailing_zero_of_the_step_is_dropped(
        "<input id=x type=number step=0.50>",
        "0.7",
        "Please enter a valid value. The two nearest valid values are 0.5 and 1."
    )]
    #[case::exponent_beyond_the_integer_range(
        "<input id=x type=number min=1e-9223372036854775808 step=2>",
        "1",
        "Please enter a valid value. The two nearest valid values are 0 and 2."
    )]
    #[case::exponent_step(
        "<input id=x type=number step=1e-1>",
        "0.35",
        "Please enter a valid value. The two nearest valid values are 0.3 and 0.4."
    )]
    #[case::whole_step(
        "<input id=x type=number step=1>",
        "2.5",
        "Please enter a valid value. The two nearest valid values are 2 and 3."
    )]
    #[case::quarter_step(
        "<input id=x type=number step=0.25>",
        "0.3",
        "Please enter a valid value. The two nearest valid values are 0.25 and 0.5."
    )]
    #[case::fraction_of_the_value_attribute_base(
        "<input id=x type=number step=0.1 value=0.05>",
        "0.3312345678901234",
        "Please enter a valid value. The two nearest valid values are 0.25 and 0.35."
    )]
    #[case::fraction_of_the_minimum_over_a_long_value(
        "<input id=x type=number step=0.1 min=0.05>",
        "0.3312345678901234",
        "Please enter a valid value. The two nearest valid values are 0.25 and 0.35."
    )]
    fn a_step_message_names_the_valid_values_around_the_value(
        #[case] markup: &str,
        #[case] value: &str,
        #[case] want: &str,
    ) {
        assert_eq!(message(markup, value, false), want);
    }

    #[rstest]
    #[case::three_digits("0.123", "0.1 and 0.2")]
    #[case::seventeen_digits("0.12345678901234567", "0.1 and 0.2")]
    #[case::nineteen_digits("0.1234567890123456789", "0.1 and 0.2")]
    #[case::computed_by_a_script("0.35000000000000003", "0.3 and 0.4")]
    #[case::exponent_form("3.5e-1", "0.3 and 0.4")]
    #[case::large("12345678.123456789", "12345678.1 and 12345678.2")]
    #[case::below_zero("-0.05", "-0.1 and 0")]
    fn the_digits_of_the_value_never_widen_a_step_neighbor(
        #[case] value: &str,
        #[case] want: &str,
    ) {
        assert_eq!(
            message("<input id=x type=number step=0.1>", value, false),
            format!("Please enter a valid value. The two nearest valid values are {want}.")
        );
    }

    #[rstest]
    #[case::gap(
        "<input id=x type=time min=22:00 max=02:00 step=3600>",
        "12:00",
        "Value must be between 10:00\u{202f}PM and 2:00\u{202f}AM."
    )]
    #[case::gap_over_the_step(
        "<input id=x type=time min=22:00 max=02:00 step=3600>",
        "12:30",
        "Value must be between 10:00\u{202f}PM and 2:00\u{202f}AM."
    )]
    #[case::seconds_of_the_value_stay_out(
        "<input id=x type=time min=22:00 max=02:00>",
        "12:00:30",
        "Value must be between 10:00\u{202f}PM and 2:00\u{202f}AM."
    )]
    #[case::seconds_of_the_minimum(
        "<input id=x type=time min=22:00:30 max=02:00>",
        "12:00",
        "Value must be between 10:00:30\u{202f}PM and 2:00:00\u{202f}AM."
    )]
    #[case::seconds_of_the_maximum(
        "<input id=x type=time min=22:00 max=02:00:30>",
        "12:00",
        "Value must be between 10:00:00\u{202f}PM and 2:00:30\u{202f}AM."
    )]
    #[case::seconds_of_the_step(
        "<input id=x type=time min=22:00 max=02:00 step=30>",
        "12:00",
        "Value must be between 10:00:00\u{202f}PM and 2:00:00\u{202f}AM."
    )]
    #[case::any_step(
        "<input id=x type=time min=22:00 max=02:00 step=any>",
        "12:00",
        "Value must be between 10:00\u{202f}PM and 2:00\u{202f}AM."
    )]
    fn a_value_in_the_gap_of_a_time_range_across_midnight_names_both_limits(
        #[case] markup: &str,
        #[case] value: &str,
        #[case] want: &str,
    ) {
        assert_eq!(message(markup, value, false), want);
    }

    #[rstest]
    #[case::before_midnight(
        "<input id=x type=time min=22:00 max=02:00 step=3600>",
        "22:30",
        "Value must be 2:00\u{202f}AM or earlier."
    )]
    #[case::after_midnight(
        "<input id=x type=time min=22:00 max=02:00 step=3600>",
        "00:30",
        "Value must be 10:00\u{202f}PM or later."
    )]
    #[case::before_midnight_nearer_the_minimum(
        "<input id=x type=time min=18:00 max=01:00 step=3600>",
        "18:30",
        "Value must be 1:00\u{202f}AM or earlier."
    )]
    #[case::after_midnight_nearer_the_maximum(
        "<input id=x type=time min=23:00 max=05:00 step=3600>",
        "04:30",
        "Value must be 11:00\u{202f}PM or later."
    )]
    #[case::maximum_off_the_grid(
        "<input id=x type=time min=22:15 max=01:45 step=3600>",
        "23:50",
        "Value must be 1:45\u{202f}AM or earlier."
    )]
    #[case::neighbor_across_midnight(
        "<input id=x type=time min=23:00 max=00:30 step=3600>",
        "23:30",
        "Value must be 12:30\u{202f}AM or earlier."
    )]
    fn a_step_message_of_a_time_range_across_midnight_names_one_limit(
        #[case] markup: &str,
        #[case] value: &str,
        #[case] want: &str,
    ) {
        assert_eq!(message(markup, value, false), want);
    }

    #[test]
    fn a_decimal_step_of_a_negative_value_never_writes_a_negative_zero() {
        assert_eq!(decimal(-0.04, 1), "0");
    }

    #[rstest]
    #[case::missing_over_the_type(
        "<input id=x type=email required>",
        "",
        "Please fill out this field."
    )]
    #[case::type_over_the_pattern(
        "<input id=x type=email pattern='a.*'>",
        "b",
        "Please include an '@' in the email address. 'b' is missing an '@'."
    )]
    #[case::type_over_too_short(
        "<input id=x type=email minlength=9>",
        "b",
        "Please include an '@' in the email address. 'b' is missing an '@'."
    )]
    #[case::pattern_over_too_short(
        "<input id=x pattern='a.*' minlength=9>",
        "b",
        "Please match the requested format."
    )]
    #[case::type_over_too_long(
        "<input id=x type=email maxlength=5>",
        "abcdefg@",
        "Please enter a part following '@'. 'abcdefg@' is incomplete."
    )]
    #[case::underflow_over_the_step(
        "<input id=x type=number min=5 step=2>",
        "2",
        "Value must be greater than or equal to 5."
    )]
    #[case::overflow_over_the_step(
        "<input id=x type=number max=5 step=2>",
        "8",
        "Value must be less than or equal to 5."
    )]
    fn the_first_constraint_in_the_order_gives_the_message(
        #[case] markup: &str,
        #[case] value: &str,
        #[case] want: &str,
    ) {
        let mut page = page(markup);
        let node = page.id("x");
        page.set("x", value, true);

        assert_eq!(validation_message(&page.tree, node), want);
    }

    #[test]
    fn a_reversed_range_has_its_own_message() {
        assert_eq!(
            message("<input id=x type=number min=5 max=3>", "4", false),
            "Minimum value (5) must be less than the maximum value (3)."
        );
    }

    #[test]
    fn the_custom_message_wins_over_every_constraint() {
        let mut page = page("<input id=x type=email required pattern='a.*' minlength=9>");
        let node = page.id("x");
        page.set("x", "b", true);
        page.tree.set_custom_validity(node, "taken");

        assert_eq!(validation_message(&page.tree, node), "taken");
    }

    #[rstest]
    #[case::valid("<input id=x required>", "a")]
    #[case::disabled("<input id=x required disabled>", "")]
    #[case::whitespace_is_a_value("<textarea id=x required></textarea>", " \n ")]
    #[case::inside_a_time_range_across_midnight(
        "<input id=x type=time min=22:00 max=02:00>",
        "23:00"
    )]
    fn a_barred_or_valid_control_has_no_message(#[case] markup: &str, #[case] value: &str) {
        assert_eq!(message(markup, value, false), "");
    }

    #[test]
    fn a_barred_control_with_a_custom_message_has_no_message() {
        let mut page = page("<input id=x disabled>");
        let node = page.id("x");
        page.tree.set_custom_validity(node, "taken");

        assert_eq!(validation_message(&page.tree, node), "");
    }
}
