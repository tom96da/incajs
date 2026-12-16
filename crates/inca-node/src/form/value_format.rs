// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The text of a value: the fixed `en-US` text of a date or time, and the text of a number.

use super::kind::InputKind;
use super::value_parse::{DAY_MS, parse_float, step_grid};
use crate::tree::{AttributeValue, VirtualNode};

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The year, month and day of a day count since 1970-01-01, in the proleptic Gregorian calendar.
/// Plain floats keep a year past six digits exact enough to print.
fn civil(days: f64) -> (f64, f64, f64) {
    let shifted = days + 719_468.0;
    let era = (shifted / 146_097.0).floor();
    let of_era = shifted - era * 146_097.0;
    let year_of_era = ((of_era - (of_era / 1460.0).floor() + (of_era / 36_524.0).floor()
        - (of_era / 146_096.0).floor())
        / 365.0)
        .floor();
    let of_year = of_era
        - (365.0 * year_of_era + (year_of_era / 4.0).floor() - (year_of_era / 100.0).floor());
    let march_month = ((5.0 * of_year + 2.0) / 153.0).floor();
    let day = of_year - ((153.0 * march_month + 2.0) / 5.0).floor() + 1.0;
    let month = if march_month < 10.0 {
        march_month + 3.0
    } else {
        march_month - 9.0
    };
    let year = year_of_era + era * 400.0 + if month <= 2.0 { 1.0 } else { 0.0 };
    (year, month, day)
}

/// The days from 1970-01-01 to January 1 of `year`.
fn new_year(year: f64) -> f64 {
    let before = year - 1.0;
    let leaps = |at: f64| (at / 4.0).floor() - (at / 100.0).floor() + (at / 400.0).floor();
    365.0 * (year - 1970.0) + leaps(before) - leaps(1969.0)
}

fn month_name(month: f64) -> &'static str {
    MONTHS
        .iter()
        .zip(1..)
        .find(|&(_, number)| (f64::from(number) - month).abs() < 0.5)
        .map_or("", |(name, _)| name)
}

/// `MM/DD/YYYY` of the milliseconds since the epoch.
fn format_date(milliseconds: f64) -> String {
    let (year, month, day) = civil((milliseconds / DAY_MS).floor());
    format!("{month:02}/{day:02}/{year:04}")
}

/// `h:mm AM` of the milliseconds since midnight, with U+202F before `AM` or `PM`. The seconds are
/// written when `seconds` or when the second or millisecond is not zero, and the milliseconds when
/// they are not zero.
pub(super) fn format_time(milliseconds: f64, seconds: bool) -> String {
    let total = milliseconds.round().rem_euclid(DAY_MS);
    let minutes = (total / 60_000.0).floor();
    let (hour, minute) = ((minutes / 60.0).floor(), minutes % 60.0);
    let (second, milli) = ((total / 1000.0).floor() % 60.0, total % 1000.0);
    let tail = if milli > 0.0 {
        format!(":{second:02}.{milli:03}")
    } else if seconds || second > 0.0 {
        format!(":{second:02}")
    } else {
        String::new()
    };
    let clock = if hour % 12.0 == 0.0 {
        12.0
    } else {
        hour % 12.0
    };
    let suffix = if hour < 12.0 { "AM" } else { "PM" };
    format!("{clock}:{minute:02}{tail}\u{202f}{suffix}")
}

/// The ISO week of the Monday at `milliseconds`: `Week WW, YYYY`.
fn format_week(milliseconds: f64) -> String {
    let thursday = (milliseconds / DAY_MS).floor() + 3.0;
    let (year, _, _) = civil(thursday);
    let week = ((thursday - new_year(year)) / 7.0).floor() + 1.0;
    format!("Week {week:02}, {year:04}")
}

/// Whether the `step` of `node` is no whole number of minutes, which makes a time show seconds.
pub(super) fn step_shows_seconds(node: &VirtualNode, kind: InputKind) -> bool {
    step_grid(node, kind).is_some_and(|(_, width)| width % 60_000.0 != 0.0)
}

/// A date or time value of `node` in the fixed `en-US` form of its state.
pub(super) fn format_value(node: &VirtualNode, kind: InputKind, value: f64) -> String {
    let time = || format_time(value, step_shows_seconds(node, kind));
    match kind {
        InputKind::Date => format_date(value),
        InputKind::Time => time(),
        InputKind::LocalDateTime => format!("{}, {}", format_date(value), time()),
        InputKind::Week => format_week(value),
        _ => {
            let year = 1970.0 + (value / 12.0).floor();
            format!("{} {year:04}", month_name(value.rem_euclid(12.0) + 1.0))
        }
    }
}

/// The number of fraction digits of a number text, at most 400.
fn fraction_digits(text: &str) -> usize {
    let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let fraction = mantissa
        .split_once('.')
        .map_or(0, |(_, digits)| digits.len());
    let shift = exponent.parse::<i64>().unwrap_or(0);
    usize::try_from(i64::try_from(fraction).unwrap_or(0).saturating_sub(shift))
        .unwrap_or(0)
        .min(400)
}

/// The fraction digits a step neighbor is written with: the most of the `step` and the base
/// texts.
pub(super) fn step_decimals(node: &VirtualNode) -> usize {
    let number = |name| {
        node.attributes()
            .get(name)
            .map(AttributeValue::text)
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

/// `number` with `digits` fraction digits and no trailing zero, and at most 15 significant
/// digits, so the error of a float stays out. A number below a millionth, or of 1e18 and more, is
/// written with an exponent, such as `2e-7` and `1e+18`.
pub(super) fn decimal(number: f64, digits: usize) -> String {
    let places = number_exponent(number)
        .map(|exponent| {
            i64::try_from(digits)
                .unwrap_or(i64::MAX)
                .saturating_add(exponent)
        })
        .filter(|&places| places >= 0);
    let Some(places) = places else {
        // The number rounds to the last fraction digit or to zero, so no float error shows.
        return fixed(number, digits);
    };
    let text = format!(
        "{number:.places$e}",
        places = usize::try_from(places.min(14)).unwrap_or(0)
    );
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i64 = exponent.parse().unwrap_or(0);
    let negative = mantissa.starts_with('-');
    let digits = mantissa.replace(['-', '.'], "");
    let digits = digits.trim_end_matches('0');
    let sign = if negative { "-" } else { "" };
    if !(-6..18).contains(&exponent) {
        let (first, rest) = digits.split_at(1);
        let fraction = if rest.is_empty() {
            String::new()
        } else {
            format!(".{rest}")
        };
        let plus = if exponent < 0 { "" } else { "+" };
        return format!("{sign}{first}{fraction}e{plus}{exponent}");
    }
    let whole = usize::try_from(exponent + 1).unwrap_or(0);
    match exponent {
        0.. if digits.len() <= whole => {
            format!("{sign}{digits}{}", "0".repeat(whole - digits.len()))
        }
        0.. => format!("{sign}{}.{}", &digits[..whole], &digits[whole..]),
        _ => format!(
            "{sign}0.{}{digits}",
            "0".repeat(usize::try_from(-exponent - 1).unwrap_or(0))
        ),
    }
}

/// `number` rounded to `digits` fraction digits, with no trailing zero and no negative zero.
fn fixed(number: f64, digits: usize) -> String {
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

/// The decimal exponent of the first digit of `number`, or `None` for zero and a non-finite one.
fn number_exponent(number: f64) -> Option<i64> {
    if number == 0.0 || !number.is_finite() {
        return None;
    }
    format!("{number:e}").split_once('e')?.1.parse().ok()
}

/// The text of a number text the way a decimal number type writes it: at most 18 digits are
/// read and 15 are written after a fraction, a trailing zero of a fraction is dropped, and a
/// number is written with an exponent when its text had one that is not negative, or when it is
/// below a millionth. `text` is a valid floating-point number.
pub(super) fn decimal_text(text: &str) -> String {
    let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let negative = mantissa.starts_with('-');
    let unsigned = mantissa.trim_start_matches('-');
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let mut exponent = exponent
        .parse::<i64>()
        .unwrap_or(0)
        .saturating_sub(i64::try_from(fraction.len()).unwrap_or(0));
    let digits = format!("{whole}{fraction}");
    let mut digits = digits.trim_start_matches('0').to_owned();
    if digits.is_empty() {
        return "0".to_owned();
    }
    if digits.len() > 18 {
        exponent += i64::try_from(digits.len() - 18).unwrap_or(0);
        digits.truncate(18);
    }
    if exponent < 0 {
        let mut last = b'0';
        while digits.len() > 15 {
            last = digits.pop().map_or(b'0', |digit| digit as u8);
            exponent += 1;
        }
        if last >= b'5' {
            digits = (digits.parse::<u64>().unwrap_or(0) + 1).to_string();
        }
        while exponent < 0 && digits.ends_with('0') {
            digits.pop();
            exponent += 1;
        }
    }
    let sign = if negative { "-" } else { "" };
    let adjusted = exponent + i64::try_from(digits.len()).unwrap_or(0) - 1;
    if exponent <= 0 && adjusted >= -6 {
        let split = usize::try_from(adjusted + 1).unwrap_or(0);
        return match adjusted {
            _ if exponent == 0 => format!("{sign}{digits}"),
            0.. => format!("{sign}{}.{}", &digits[..split], &digits[split..]),
            _ => format!(
                "{sign}0.{}{digits}",
                "0".repeat(usize::try_from(-adjusted - 1).unwrap_or(0))
            ),
        };
    }
    let (first, rest) = digits.split_at(1);
    let rest = rest.trim_end_matches('0');
    let fraction = if rest.is_empty() {
        String::new()
    } else {
        format!(".{rest}")
    };
    let suffix = match adjusted {
        0 => String::new(),
        ..0 => format!("e{adjusted}"),
        _ => format!("e+{adjusted}"),
    };
    format!("{sign}{first}{fraction}{suffix}")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::form::validation_message;
    use crate::tests::page;
    use rstest::rstest;

    #[rstest]
    #[case::date_underflow(
        "<input id=x type=date min=2020-01-02>",
        "2020-01-01",
        "Value must be 01/02/2020 or later."
    )]
    #[case::date_overflow(
        "<input id=x type=date max=2020-01-04>",
        "2020-01-05",
        "Value must be 01/04/2020 or earlier."
    )]
    #[case::date_before_the_year_1000(
        "<input id=x type=date min=0100-01-01>",
        "0050-01-01",
        "Value must be 01/01/0100 or later."
    )]
    #[case::time_in_the_morning(
        "<input id=x type=time min=10:00>",
        "09:00",
        "Value must be 10:00\u{202f}AM or later."
    )]
    #[case::time_in_the_afternoon(
        "<input id=x type=time min=13:05>",
        "09:00",
        "Value must be 1:05\u{202f}PM or later."
    )]
    #[case::time_after_midnight(
        "<input id=x type=time min=00:05>",
        "00:01",
        "Value must be 12:05\u{202f}AM or later."
    )]
    #[case::time_at_noon(
        "<input id=x type=time min=12:00>",
        "00:01",
        "Value must be 12:00\u{202f}PM or later."
    )]
    #[case::time_with_seconds(
        "<input id=x type=time min=10:00:30>",
        "10:00",
        "Value must be 10:00:30\u{202f}AM or later."
    )]
    #[case::time_with_milliseconds(
        "<input id=x type=time min=10:00:00.05>",
        "09:00",
        "Value must be 10:00:00.050\u{202f}AM or later."
    )]
    #[case::time_under_a_step_that_is_no_whole_minute(
        "<input id=x type=time min=10:00 step=90>",
        "09:00",
        "Value must be 10:00:00\u{202f}AM or later."
    )]
    #[case::time_under_any_step(
        "<input id=x type=time min=10:00 step=any>",
        "09:00",
        "Value must be 10:00\u{202f}AM or later."
    )]
    #[case::local_date_and_time_under_a_step_of_seconds(
        "<input id=x type=datetime-local min=2020-01-01T10:00 step=30>",
        "2020-01-01T09:59:30",
        "Value must be 01/01/2020, 10:00:00\u{202f}AM or later."
    )]
    #[case::month(
        "<input id=x type=month min=2020-02>",
        "2020-01",
        "Value must be February 2020 or later."
    )]
    #[case::week(
        "<input id=x type=week min=2020-W02>",
        "2020-W01",
        "Value must be Week 02, 2020 or later."
    )]
    #[case::week_53(
        "<input id=x type=week min=2020-W53>",
        "2020-W01",
        "Value must be Week 53, 2020 or later."
    )]
    #[case::week_that_starts_in_the_year_before(
        "<input id=x type=week min=2019-W01>",
        "2018-W50",
        "Value must be Week 01, 2019 or later."
    )]
    #[case::local_date_and_time(
        "<input id=x type=datetime-local min=2020-01-02T10:00>",
        "2020-01-01T10:00",
        "Value must be 01/02/2020, 10:00\u{202f}AM or later."
    )]
    fn a_date_limit_is_written_in_the_en_us_form_of_its_type(
        #[case] markup: &str,
        #[case] value: &str,
        #[case] want: &str,
    ) {
        let mut page = page(markup);
        page.set("x", value, false);

        assert_eq!(validation_message(&page.tree, page.id("x")), want);
    }

    #[rstest]
    #[case::float_error_goes(0.300_000_000_000_000_04, 1, "0.3")]
    #[case::fraction_of_a_large_number(12_345_678.123, 1, "12345678.1")]
    #[case::fixed_up_to_17_places(1e17, 0, "100000000000000000")]
    #[case::fixed_down_to_a_millionth(2e-6, 6, "0.000002")]
    #[case::exponent_below_a_millionth(2e-7, 7, "2e-7")]
    #[case::exponent_with_a_fraction(1.5e-7, 8, "1.5e-7")]
    #[case::exponent_from_18_places(1e18, 0, "1e+18")]
    #[case::trailing_zero_of_the_digits_goes(0.5, 2, "0.5")]
    #[case::at_most_15_digits(0.1, 20, "0.1")]
    #[case::rounds_to_the_last_fraction_digit(0.06, 1, "0.1")]
    #[case::rounds_to_zero_without_a_sign(-0.04, 1, "0")]
    fn a_number_is_written_in_its_fraction_digits_and_an_exponent_outside_a_millionth_to_17_places(
        #[case] number: f64,
        #[case] digits: usize,
        #[case] want: &str,
    ) {
        assert_eq!(decimal(number, digits), want);
    }

    #[rstest]
    #[case::trailing_zero_of_a_fraction("1.50", "1.5")]
    #[case::exponent_of_the_text("5e1", "5e+1")]
    #[case::below_a_millionth("0.0000001", "1e-7")]
    #[case::a_millionth("0.000001", "0.000001")]
    #[case::cut_at_15_digits("0.1234567890123456789", "0.123456789012346")]
    #[case::cut_at_18_digits("123456789012345678901", "1.23456789012345678e+20")]
    #[case::zero("0.00", "0")]
    fn a_number_text_is_written_as_a_decimal_number(#[case] text: &str, #[case] want: &str) {
        assert_eq!(decimal_text(text), want);
    }

    #[rstest]
    #[case::step("<input id=x type=number step=0.1>", 1)]
    #[case::step_with_an_exponent("<input id=x type=number step=1e-1>", 1)]
    #[case::the_most_of_step_and_minimum("<input id=x type=number step=0.1 min=0.05>", 2)]
    #[case::value_attribute_as_the_base("<input id=x type=number step=0.1 value=0.05>", 2)]
    #[case::beyond_a_hundred_places("<input id=x type=number step=1e-101>", 101)]
    #[case::capped_at_400("<input id=x type=number min=1e-9223372036854775808 step=2>", 400)]
    fn a_step_neighbor_is_written_with_the_fraction_digits_of_the_step_and_the_base(
        #[case] markup: &str,
        #[case] want: usize,
    ) {
        let page = page(markup);

        assert_eq!(step_decimals(page.tree.get(page.id("x")).unwrap()), want);
    }

    #[test]
    fn a_value_a_script_sets_never_widens_the_digits_of_a_step_neighbor() {
        let mut page = page("<input id=x type=number step=0.1>");
        page.set("x", "0.1234567890123456789", false);

        assert_eq!(step_decimals(page.tree.get(page.id("x")).unwrap()), 1);
    }
}
