// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The fixed `en-US` text of a date or time value.

use super::kind::InputKind;
use super::value_parse::{DAY_MS, step_grid};
use crate::tree::VirtualNode;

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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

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
}
