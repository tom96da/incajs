// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The HTML parsers of numbers, dates and times, and the range and step rules of each type.

use super::decimal::Decimal;
use super::kind::InputKind;
use crate::tree::{AttributeValue, VirtualNode};
use num_bigint::BigInt;

pub(super) const DAY_MS: f64 = 86_400_000.0;

/// The last millisecond a date and time state holds, at the start of 275760-09-13.
const LAST_MS: f64 = 8_640_000_000_000_000.0;

/// The last month a Month holds, 275760-09, counted from January 1970.
const LAST_MONTH: f64 = (275_760.0 - 1970.0) * 12.0 + 8.0;
/// The grid values tried on one side of a value for one the control can hold, which a step with
/// no whole-unit multiple near the value never reaches.
const MAX_STEPS_SEARCHED: usize = 1_000;
/// The Monday of week 1 of 1970, in milliseconds since the epoch.
const WEEK_STEP_BASE: i64 = -259_200_000;

/// The value of a valid floating-point number. `None` for any other text, and for a number that
/// is not finite.
#[must_use]
pub fn parse_float(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    let digits_from = |start: usize| {
        bytes[start..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let mut at = usize::from(bytes.first() == Some(&b'-'));
    let whole = digits_from(at);
    at += whole;
    let mut fraction = 0;
    if bytes.get(at) == Some(&b'.') {
        fraction = digits_from(at + 1);
        if fraction == 0 {
            return None;
        }
        at += 1 + fraction;
    }
    if whole == 0 && fraction == 0 {
        return None;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        at += 1;
        at += usize::from(matches!(bytes.get(at), Some(b'+' | b'-')));
        let exponent = digits_from(at);
        if exponent == 0 {
            return None;
        }
        at += exponent;
    }
    (at == bytes.len())
        .then(|| text.parse::<f64>().ok())
        .flatten()
        .filter(|number| number.is_finite())
}

/// A run of exactly `count` ASCII digits as a number.
fn fixed(text: &str, count: usize) -> Option<u32> {
    (text.len() == count && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// A year of at least four ASCII digits that is above zero, as a float and its remainder modulo
/// 400, which is all the calendar needs.
#[derive(Clone, Copy)]
struct Year {
    value: f64,
    rem: i32,
}

fn parse_year(text: &str) -> Option<Year> {
    if text.len() < 4 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value = text
        .parse::<f64>()
        .ok()
        .filter(|year| year.is_finite() && *year > 0.0)?;
    let rem = text
        .bytes()
        .fold(0, |rem, b| (rem * 10 + i32::from(b - b'0')) % 400);
    Some(Year { value, rem })
}

fn is_leap(rem: i32) -> bool {
    rem % 4 == 0 && (rem % 100 != 0 || rem % 400 == 0)
}

fn days_in_month(year: Year, month: u32) -> u32 {
    match month {
        2 if is_leap(year.rem) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The days from 1970-01-01 to the date in the proleptic Gregorian calendar, as the days of the
/// whole 400 year cycles and the days left over. A cycle is a multiple of 7 days.
fn days_from_civil(year: Year, month: u32, day: u32) -> (f64, i32) {
    let (value, rem) = if month <= 2 {
        (year.value - 1.0, (year.rem + 399) % 400)
    } else {
        (year.value, year.rem)
    };
    let era = ((value - f64::from(rem)) / 400.0).round();
    let shifted = i32::try_from((month + 9) % 12).unwrap_or(0);
    let of_year = (153 * shifted + 2) / 5 + i32::try_from(day).unwrap_or(1) - 1;
    let of_day = rem * 365 + rem / 4 - rem / 100 + of_year;
    (era * 146_097.0, of_day - 719_468)
}

/// The day of the week of a date, from 1 for Monday to 7 for Sunday.
fn weekday(year: Year, month: u32, day: u32) -> i32 {
    (days_from_civil(year, month, day).1 + 3).rem_euclid(7) + 1
}

/// The milliseconds since the epoch at the start of a valid date string, `YYYY-MM-DD`.
fn parse_date(text: &str) -> Option<f64> {
    let mut parts = text.splitn(3, '-');
    let (year, month, day) = (
        parse_year(parts.next()?)?,
        fixed(parts.next()?, 2)?,
        fixed(parts.next()?, 2)?,
    );
    ((1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day)).then(|| {
        let (cycles, rest) = days_from_civil(year, month, day);
        (cycles + f64::from(rest)) * DAY_MS
    })
}

/// The number of months since January 1970 of a valid month string, `YYYY-MM`.
fn parse_month(text: &str) -> Option<f64> {
    let (year, month) = text.split_once('-')?;
    let (year, month) = (parse_year(year)?, fixed(month, 2)?);
    (1..=12)
        .contains(&month)
        .then(|| (year.value - 1970.0) * 12.0 + f64::from(month) - 1.0)
}

fn weeks_in_year(year: Year) -> u32 {
    let first = weekday(year, 1, 1);
    if first == 4 || (is_leap(year.rem) && first == 3) {
        53
    } else {
        52
    }
}

/// The milliseconds since the epoch at the Monday of a valid week string, `YYYY-Www`.
fn parse_week(text: &str) -> Option<f64> {
    let (year, week) = text.split_once("-W")?;
    let (year, week) = (parse_year(year)?, fixed(week, 2)?);
    if !(1..=weeks_in_year(year)).contains(&week) {
        return None;
    }
    let (cycles, rest) = days_from_civil(year, 1, 4);
    let monday = rest - (weekday(year, 1, 4) - 1) + 7 * i32::try_from(week - 1).unwrap_or(0);
    Some((cycles + f64::from(monday)) * DAY_MS)
}

/// A valid time string: hour, minute, and optionally seconds and up to three digits of a second.
struct Time {
    hour: u32,
    minute: u32,
    second: u32,
    millisecond: u32,
}

impl Time {
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.splitn(3, ':');
        let (hour, minute) = (fixed(parts.next()?, 2)?, fixed(parts.next()?, 2)?);
        let (mut second, mut millisecond) = (0, 0);
        if let Some(rest) = parts.next() {
            let (whole, fraction) = rest
                .split_once('.')
                .map_or((rest, None), |(w, f)| (w, Some(f)));
            second = fixed(whole, 2)?;
            if let Some(fraction) = fraction {
                let digits = u32::try_from(fraction.len())
                    .ok()
                    .filter(|n| (1..=3).contains(n))?;
                millisecond = fixed(fraction, fraction.len())? * 10_u32.pow(3 - digits);
            }
        }
        (hour < 24 && minute < 60 && second < 60).then_some(Self {
            hour,
            minute,
            second,
            millisecond,
        })
    }

    fn milliseconds(&self) -> f64 {
        f64::from(((self.hour * 60 + self.minute) * 60 + self.second) * 1000 + self.millisecond)
    }

    /// The shortest string: seconds only when they or the fraction are not zero.
    fn normalized(&self) -> String {
        let mut text = format!("{:02}:{:02}", self.hour, self.minute);
        if self.second != 0 || self.millisecond != 0 {
            text = format!("{text}:{:02}", self.second);
        }
        if self.millisecond != 0 {
            let fraction = format!("{:03}", self.millisecond);
            text = format!("{text}.{}", fraction.trim_end_matches('0'));
        }
        text
    }
}

/// The shortest time string of the milliseconds since midnight, `None` outside the day.
pub(super) fn time_text(milliseconds: f64) -> Option<String> {
    if !(0.0..DAY_MS).contains(&milliseconds) {
        return None;
    }
    // Adding 0.0 turns -0.0, which formats as "-0", into 0.0.
    let total: u32 = format!("{:.0}", milliseconds.floor() + 0.0).parse().ok()?;
    let time = Time {
        hour: total / 3_600_000,
        minute: total / 60_000 % 60,
        second: total / 1000 % 60,
        millisecond: total % 1000,
    };
    Some(time.normalized())
}

/// The parts of a valid local date and time string: the date and time strings, joined by `T` or
/// a space.
fn split_local(text: &str) -> Option<(f64, Time, &str)> {
    let (date, time) = text.split_once(['T', ' '])?;
    Some((parse_date(date)?, Time::parse(time)?, date))
}

/// The valid normalized local date and time string of `text`, `None` when `text` is not a valid
/// local date and time string.
#[must_use]
pub fn normalize_local_date_time(text: &str) -> Option<String> {
    parse_number(InputKind::LocalDateTime, text)?;
    let (_, time, date) = split_local(text)?;
    Some(format!("{date}T{}", time.normalized()))
}

/// The number that `kind` makes of `text`: a floating-point number for Number and Range, and for
/// a date or time state the milliseconds since the epoch (the months for Month, the milliseconds
/// since midnight for Time). `None` when the text is not valid, and for a state without a number.
#[must_use]
pub fn parse_number(kind: InputKind, text: &str) -> Option<f64> {
    let number = match kind {
        InputKind::Number | InputKind::Range => parse_float(text),
        InputKind::Date => parse_date(text),
        InputKind::Month => parse_month(text),
        InputKind::Week => parse_week(text),
        InputKind::Time => Time::parse(text).map(|time| time.milliseconds()),
        InputKind::LocalDateTime => {
            split_local(text).map(|(date, time, _)| date + time.milliseconds())
        }
        _ => None,
    };
    number.filter(|&number| within_calendar(kind, number))
}

/// Whether the state `kind` can hold `number`, which a date or time state limits.
pub(super) fn within_calendar(kind: InputKind, number: f64) -> bool {
    match kind {
        InputKind::Date | InputKind::Week | InputKind::LocalDateTime => number <= LAST_MS,
        InputKind::Month => number <= LAST_MONTH,
        _ => true,
    }
}

/// The `min` and `max` of an `input`, each parsed by its state. A missing or invalid attribute is
/// no limit, except for a Range, which has a minimum of 0 and a maximum of 100 then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// The minimum, `None` without a valid `min`.
    pub min: Option<f64>,
    /// The maximum, `None` without a valid `max`.
    pub max: Option<f64>,
}

impl Limits {
    /// The limits of `node` in the state `kind`. A Range with a maximum below its minimum has the
    /// minimum as its maximum.
    #[must_use]
    pub fn of(node: &VirtualNode, kind: InputKind) -> Self {
        let read = |name| {
            node.attributes()
                .get(name)
                .and_then(|value| parse_number(kind, &value.text()))
        };
        let (min, max) = (read("min"), read("max"));
        if kind != InputKind::Range {
            return Self { min, max };
        }
        let min = min.unwrap_or(0.0);
        Self {
            min: Some(min),
            max: Some(max.unwrap_or(100.0).max(min)),
        }
    }

    /// Whether the value is below the minimum, and whether it is above the maximum. A Time with a
    /// minimum above its maximum takes the range across midnight, so a value between them is both.
    #[must_use]
    pub fn violations(self, kind: InputKind, value: f64) -> (bool, bool) {
        if let (InputKind::Time, Some(min), Some(max)) = (kind, self.min, self.max)
            && min > max
        {
            let outside = value > max && value < min;
            return (outside, outside);
        }
        (
            self.min.is_some_and(|min| value < min),
            self.max.is_some_and(|max| value > max),
        )
    }
}

/// The `min` and `max` of `node` as exact numbers, with the defaults of [`Limits::of`].
pub(super) fn decimal_limits(
    node: &VirtualNode,
    kind: InputKind,
) -> (Option<Decimal>, Option<Decimal>) {
    let read = |name| {
        node.attributes()
            .get(name)
            .and_then(|value| value_decimal(kind, &value.text()))
    };
    let (min, max) = (read("min"), read("max"));
    if kind != InputKind::Range {
        return (min, max);
    }
    let min = min.unwrap_or_default();
    let max = max.unwrap_or_else(|| Decimal::from(100)).max(min.clone());
    (Some(min), Some(max))
}

/// The step of a state: its default in the units of the `step` attribute and the milliseconds, or
/// months, of one unit.
fn step_unit(kind: InputKind) -> (i64, i64) {
    match kind {
        InputKind::Date => (1, 86_400_000),
        InputKind::Week => (1, 604_800_000),
        InputKind::Time | InputKind::LocalDateTime => (60, 1000),
        _ => (1, 1),
    }
}

/// The exact number that `kind` makes of `text`, `None` where [`parse_number`] gives none.
#[must_use]
pub fn value_decimal(kind: InputKind, text: &str) -> Option<Decimal> {
    match kind {
        InputKind::Number | InputKind::Range => Decimal::parse(text),
        _ => parse_number(kind, text).and_then(Decimal::from_integer_f64),
    }
}

/// The values an `input` accepts: `base` plus every whole multiple of `width`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepGrid {
    /// The value the steps are counted from.
    pub base: Decimal,
    /// The distance between two values, above zero.
    pub width: Decimal,
}

/// The values `node` accepts in the state `kind`. `None` for `step="any"`. The base is the `min`
/// attribute, else the `value` attribute, else the base of the state.
#[must_use]
pub fn step_grid(node: &VirtualNode, kind: InputKind) -> Option<StepGrid> {
    grid_of(node, kind, false)
}

/// The grid of [`step_grid`], where `any_is_default` reads `step="any"` as the default step.
pub(super) fn grid_of(
    node: &VirtualNode,
    kind: InputKind,
    any_is_default: bool,
) -> Option<StepGrid> {
    let attributes = node.attributes();
    let (default, unit) = step_unit(kind);
    let step = match attributes.get("step").map(AttributeValue::text) {
        Some(text) if text.eq_ignore_ascii_case("any") => {
            if !any_is_default {
                return None;
            }
            None
        }
        Some(text) => Decimal::parse(&text).filter(|step| *step > Decimal::default()),
        None => None,
    };
    let number = |name| {
        attributes
            .get(name)
            .and_then(|text| value_decimal(kind, &text.text()))
    };
    let base = number("min")
        .or_else(|| number("value"))
        .unwrap_or_else(|| {
            Decimal::from(if kind == InputKind::Week {
                WEEK_STEP_BASE
            } else {
                0
            })
        });
    Some(StepGrid {
        base,
        width: step.unwrap_or_else(|| Decimal::from(default)).mul_int(unit),
    })
}

impl StepGrid {
    /// The whole steps from the base to `value`, rounded down, and whether `value` is on a step.
    /// A value is written as a float, so the float nearest a step is on it.
    pub(super) fn position(&self, value: &Decimal) -> (BigInt, bool) {
        let (below, exact) = value.steps_from(&self.base, &self.width);
        if exact {
            return (below, true);
        }
        let nearest = |steps: &BigInt| self.base.add(&self.width.times(steps)).rounded() == *value;
        let above = &below + 1;
        if nearest(&above) {
            return (above, true);
        }
        let on_below = nearest(&below);
        (below, on_below)
    }
}

/// Whether `value` is off the step grid of `node` in the state `kind`.
#[must_use]
pub fn step_mismatch(node: &VirtualNode, kind: InputKind, value: &Decimal) -> bool {
    step_grid(node, kind).is_some_and(|grid| !grid.position(value).1)
}

/// The values of the step grid of `node` just below and just above `value`, each one the
/// control can hold. A neighbor is `None` when it lies outside the `min` and `max` limits or,
/// for a time, outside the day, and when no such grid value lies within
/// [`MAX_STEPS_SEARCHED`] steps. Both are `None` for `step="any"`.
#[must_use]
pub fn nearest_step_values(
    node: &VirtualNode,
    kind: InputKind,
    value: &Decimal,
) -> (Option<f64>, Option<f64>) {
    let Some(grid) = step_grid(node, kind) else {
        return (None, None);
    };
    let (below, exact) = grid.position(value);
    let StepGrid { base, width } = grid;
    let above = if exact { below.clone() } else { &below + 1 };
    let limits = Limits::of(node, kind);
    let inside = |at: f64| {
        (kind != InputKind::Time || (0.0..DAY_MS).contains(&at))
            && limits.min.is_none_or(|min| at >= min)
            && limits.max.is_none_or(|max| at <= max)
            && at.is_finite()
            && within_calendar(kind, at)
    };
    let whole = |at: &Decimal| {
        let from = match kind {
            InputKind::Week => WEEK_STEP_BASE,
            InputKind::Date | InputKind::Month | InputKind::Time | InputKind::LocalDateTime => 0,
            _ => return true,
        };
        let unit = match kind {
            InputKind::Date | InputKind::Week => step_unit(kind).1,
            _ => 1,
        };
        at.steps_from(&Decimal::from(from), &Decimal::from(unit)).1
    };
    let nearest = |count: BigInt, direction: i64| {
        let step = width.mul_int(direction);
        std::iter::successors(Some(base.add(&width.times(&count))), |at| {
            Some(at.add(&step))
        })
        .take(MAX_STEPS_SEARCHED)
        .find(whole)
        .map(|at| at.to_f64())
        .filter(|&at| inside(at))
    };
    (nearest(below, -1), nearest(above, 1))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::node;
    use crate::tree::VirtualTree;
    use rstest::rstest;

    const WEEK_MS: f64 = 604_800_000.0;
    const WEEK_BASE_MS: f64 = -259_200_000.0;

    fn decimal(number: f64) -> Decimal {
        Decimal::parse(&number.to_string()).unwrap()
    }

    #[rstest]
    #[case::integer("12", Some(12.0))]
    #[case::negative("-1.5", Some(-1.5))]
    #[case::leading_point(".5", Some(0.5))]
    #[case::exponent("1e3", Some(1000.0))]
    #[case::signed_exponent("2E-2", Some(0.02))]
    #[case::trailing_point("1.", None)]
    #[case::plus_sign("+1", None)]
    #[case::whitespace(" 1", None)]
    #[case::bare_exponent("1e", None)]
    #[case::word("abc", None)]
    #[case::empty("", None)]
    #[case::not_finite("1e999", None)]
    fn parse_float_reads_a_valid_floating_point_number(
        #[case] text: &str,
        #[case] want: Option<f64>,
    ) {
        assert_eq!(parse_float(text), want);
    }

    #[rstest]
    #[case::date(InputKind::Date, "1970-01-02", Some(DAY_MS))]
    #[case::leap_day(InputKind::Date, "2020-02-29", Some(18321.0 * DAY_MS))]
    #[case::not_a_leap_day(InputKind::Date, "2021-02-29", None)]
    #[case::short_year(InputKind::Date, "970-01-01", None)]
    #[case::year_zero(InputKind::Date, "0000-01-01", None)]
    #[case::year_past_five_digits(InputKind::Date, "200000-01-01", Some(72_328_972.0 * DAY_MS))]
    #[case::last_date(InputKind::Date, "275760-09-13", Some(100_000_000.0 * DAY_MS))]
    #[case::past_the_last_date(InputKind::Date, "275760-09-14", None)]
    #[case::last_month(InputKind::Month, "275760-09", Some(3_285_488.0))]
    #[case::past_the_last_month(InputKind::Month, "275760-10", None)]
    #[case::past_the_last_week(InputKind::Week, "275760-W38", None)]
    #[case::past_the_last_local_time(InputKind::LocalDateTime, "275760-09-13T00:01", None)]
    #[case::leap_day_past_five_digits(InputKind::Date, "200000-02-29", Some(72_329_031.0 * DAY_MS))]
    #[case::month_number(InputKind::Date, "2020-13-01", None)]
    #[case::month(InputKind::Month, "1971-02", Some(13.0))]
    #[case::month_zero(InputKind::Month, "1971-00", None)]
    #[case::month_past_five_digits(InputKind::Month, "200000-01", Some(2_376_360.0))]
    #[case::week(InputKind::Week, "1970-W01", Some(WEEK_BASE_MS))]
    #[case::week_53(InputKind::Week, "2020-W53", Some(18624.0 * DAY_MS))]
    #[case::week_53_missing(InputKind::Week, "2021-W53", None)]
    #[case::week_past_five_digits(InputKind::Week, "200000-W01", Some(72_328_974.0 * DAY_MS))]
    #[case::time(InputKind::Time, "01:02", Some(3_720_000.0))]
    #[case::time_seconds(InputKind::Time, "00:00:01.5", Some(1500.0))]
    #[case::time_hour(InputKind::Time, "24:00", None)]
    #[case::time_fraction(InputKind::Time, "00:00:01.1234", None)]
    #[case::local(InputKind::LocalDateTime, "1970-01-01 00:01", Some(60_000.0))]
    #[case::local_past_five_digits(InputKind::LocalDateTime, "200000-01-01T00:01", Some(72_328_972.0 * DAY_MS + 60_000.0))]
    #[case::local_without_time(InputKind::LocalDateTime, "1970-01-01", None)]
    #[case::number(InputKind::Number, "2.5", Some(2.5))]
    #[case::text(InputKind::Text, "2", None)]
    fn parse_number_reads_the_valid_strings_of_a_state(
        #[case] kind: InputKind,
        #[case] text: &str,
        #[case] want: Option<f64>,
    ) {
        assert_eq!(parse_number(kind, text), want);
    }

    #[rstest]
    #[case::t_separator("2020-01-01T10:00", Some("2020-01-01T10:00"))]
    #[case::space_separator("2020-01-01 10:00", Some("2020-01-01T10:00"))]
    #[case::zero_seconds("2020-01-01T10:00:00", Some("2020-01-01T10:00"))]
    #[case::seconds("2020-01-01T10:00:05", Some("2020-01-01T10:00:05"))]
    #[case::trimmed_fraction("2020-01-01T10:00:00.500", Some("2020-01-01T10:00:00.5"))]
    #[case::invalid("2020-01-01", None)]
    fn normalize_local_date_time_gives_the_shortest_string(
        #[case] text: &str,
        #[case] want: Option<&str>,
    ) {
        assert_eq!(normalize_local_date_time(text).as_deref(), want);
    }

    /// An `input` carrying `attributes`.
    fn input(attributes: &[(&str, &str)]) -> (VirtualTree, crate::tree::NodeId) {
        let mut tree = VirtualTree::new();
        let id = node(&mut tree, "input");
        for (name, value) in attributes {
            tree.set_attribute(id, *name, *value).unwrap();
        }
        (tree, id)
    }

    #[rstest]
    #[case::below(InputKind::Number, &[("min", "5")], 4.0, (true, false))]
    #[case::above(InputKind::Number, &[("max", "5")], 6.0, (false, true))]
    #[case::inside(InputKind::Number, &[("min", "1"), ("max", "5")], 3.0, (false, false))]
    #[case::at_the_limits(InputKind::Number, &[("min", "1"), ("max", "5")], 5.0, (false, false))]
    #[case::unparsable_limit(InputKind::Number, &[("min", "x")], -9.0, (false, false))]
    #[case::date_below(InputKind::Date, &[("min", "2020-01-02")], 0.0, (true, false))]
    #[case::time_across_midnight_inside(
        InputKind::Time, &[("min", "22:00"), ("max", "02:00")], 79_200_000.0, (false, false)
    )]
    #[case::time_across_midnight_between(
        InputKind::Time, &[("min", "22:00"), ("max", "02:00")], 43_200_000.0, (true, true)
    )]
    fn limits_report_underflow_and_overflow(
        #[case] kind: InputKind,
        #[case] attributes: &[(&str, &str)],
        #[case] value: f64,
        #[case] want: (bool, bool),
    ) {
        let (tree, id) = input(attributes);
        let limits = Limits::of(tree.get(id).unwrap(), kind);

        assert_eq!(limits.violations(kind, value), want);
    }

    #[rstest]
    #[case::integer_step(InputKind::Number, &[], "3", false)]
    #[case::fraction_off_the_default_step(InputKind::Number, &[], "3.5", true)]
    #[case::explicit_step(InputKind::Number, &[("step", "0.1")], "0.3", false)]
    #[case::off_an_explicit_step(InputKind::Number, &[("step", "0.1")], "0.35", true)]
    #[case::any(InputKind::Number, &[("step", "any")], "0.35", false)]
    #[case::invalid_step_uses_the_default(InputKind::Number, &[("step", "0")], "0.5", true)]
    #[case::base_is_min(InputKind::Number, &[("min", "1"), ("step", "2")], "4", true)]
    #[case::base_is_value(InputKind::Number, &[("value", "1"), ("step", "2")], "3", false)]
    #[case::date_in_days(InputKind::Date, &[], "1970-01-02", false)]
    #[case::date_off_a_day(InputKind::Date, &[("step", "2")], "1970-01-02", true)]
    #[case::week_base(InputKind::Week, &[], "1970-W02", false)]
    #[case::date_fractional_step_counts_from_the_base(InputKind::Date, &[("step", "1.5")], "1970-01-03", true)]
    #[case::date_on_a_fractional_step(InputKind::Date, &[("step", "1.5")], "1970-01-04", false)]
    #[case::time_fractional_step_counts_from_the_base(InputKind::Time, &[("step", "0.0015")], "10:00:00.002", true)]
    #[case::time_in_seconds(InputKind::Time, &[("step", "1")], "00:00:01", false)]
    #[case::time_off_the_minute(InputKind::Time, &[], "00:00:01", true)]
    #[case::half_a_step_off_a_large_value(InputKind::Number, &[], "1000000000000000.5", true)]
    #[case::a_small_offset_from_a_large_value(InputKind::Number, &[], "1000000000000000.125", true)]
    #[case::on_a_decimal_step_from_a_decimal_min(InputKind::Number, &[("min", "0.1"), ("step", "0.5")], "0.6", false)]
    #[case::the_float_nearest_a_step_is_on_it(InputKind::Number, &[("min", "0"), ("step", "0.30000000000000004")], "0.9000000000000001", false)]
    #[case::a_float_next_to_a_step_is_off_it(InputKind::Number, &[("min", "0"), ("step", "0.1")], "0.30000000000000004", true)]
    #[case::digits_beyond_a_float_do_not_count(InputKind::Number, &[("min", "0"), ("step", "0.1")], "0.10000000000000000001", false)]
    #[case::the_float_above_a_step(InputKind::Number, &[("min", "0"), ("step", "0.1")], "0.30000000000000004", true)]
    #[case::a_step_below_the_float_range_is_the_default(InputKind::Number, &[("step", "1e-400")], "0.5", true)]
    fn step_mismatch_measures_from_the_step_base(
        #[case] kind: InputKind,
        #[case] attributes: &[(&str, &str)],
        #[case] value: &str,
        #[case] want: bool,
    ) {
        let (tree, id) = input(attributes);
        let value = value_decimal(kind, value).unwrap();

        assert_eq!(step_mismatch(tree.get(id).unwrap(), kind, &value), want);
    }

    #[rstest]
    #[case::a_second_off_the_minute("2026-01-01T00:00:01", true)]
    #[case::on_the_minute("2026-01-01T00:01", false)]
    fn step_mismatch_of_a_current_date_and_time_counts_a_second_off_the_minute(
        #[case] text: &str,
        #[case] want: bool,
    ) {
        let kind = InputKind::LocalDateTime;
        let (tree, id) = input(&[]);
        let value = value_decimal(kind, text).unwrap();

        assert_eq!(step_mismatch(tree.get(id).unwrap(), kind, &value), want);
    }

    #[rstest]
    #[case::range_without_attributes(InputKind::Range, &[], (Some(0.0), Some(100.0)))]
    #[case::range_with_invalid_attributes(
        InputKind::Range, &[("min", "x"), ("max", "y")], (Some(0.0), Some(100.0))
    )]
    #[case::range_with_a_maximum_below_the_minimum(
        InputKind::Range, &[("min", "5"), ("max", "3")], (Some(5.0), Some(5.0))
    )]
    #[case::number_keeps_its_limits(InputKind::Number, &[("min", "5")], (Some(5.0), None))]
    fn limits_give_a_range_its_default_minimum_and_maximum(
        #[case] kind: InputKind,
        #[case] attributes: &[(&str, &str)],
        #[case] want: (Option<f64>, Option<f64>),
    ) {
        let (tree, id) = input(attributes);
        let limits = Limits::of(tree.get(id).unwrap(), kind);

        assert_eq!((limits.min, limits.max), want);
    }

    #[rstest]
    #[case::both_sides(&[("step", "2")], InputKind::Number, 3.0, (Some(2.0), Some(4.0)))]
    #[case::grid_from_min(&[("step", "2"), ("min", "1")], InputKind::Number, 4.0, (Some(3.0), Some(5.0)))]
    #[case::grid_from_the_value_attribute(
        &[("step", "2"), ("value", "1")], InputKind::Number, 2.0, (Some(1.0), Some(3.0))
    )]
    #[case::date_grid_from_the_epoch(
        &[("step", "2")], InputKind::Date, 1_577_923_200_000.0,
        (Some(1_577_836_800_000.0), Some(1_578_009_600_000.0))
    )]
    #[case::above_the_maximum_is_dropped(
        &[("step", "2"), ("min", "0"), ("max", "1")], InputKind::Number, 1.0, (Some(0.0), None)
    )]
    #[case::below_the_minimum_is_dropped(
        &[("step", "2"), ("min", "0")], InputKind::Number, -0.5, (None, Some(0.0))
    )]
    #[case::time_at_midnight_is_dropped(
        &[("step", "3600")], InputKind::Time, 84_600_000.0, (Some(82_800_000.0), None)
    )]
    #[case::time_before_the_day_is_dropped(
        &[("step", "3600"), ("value", "00:30")], InputKind::Time, 600_000.0, (None, Some(1_800_000.0))
    )]
    #[case::date_skips_a_half_day_of_a_fractional_step(
        &[("step", "1.5")], InputKind::Date, DAY_MS, (Some(0.0), Some(3.0 * DAY_MS))
    )]
    #[case::month_skips_a_half_month_of_a_fractional_step(
        &[("step", "1.5")], InputKind::Month, 1.0, (Some(0.0), Some(3.0))
    )]
    #[case::week_skips_a_half_week_of_a_fractional_step(
        &[("step", "1.5")],
        InputKind::Week,
        WEEK_BASE_MS + WEEK_MS,
        (Some(WEEK_BASE_MS), Some(WEEK_BASE_MS + 3.0 * WEEK_MS))
    )]
    #[case::time_skips_a_half_millisecond_of_a_fractional_step(
        &[("step", "0.0015")], InputKind::Time, 36_000_001.0, (Some(36_000_000.0), Some(36_000_003.0))
    )]
    #[case::local_date_time_skips_a_half_millisecond_of_a_fractional_step(
        &[("step", "0.0015")],
        InputKind::LocalDateTime,
        36_000_001.0,
        (Some(36_000_000.0), Some(36_000_003.0))
    )]
    #[case::date_gives_a_unit_not_the_float_just_below_it(
        &[("min", "1970-01-01"), ("step", "1.4")],
        InputKind::Date,
        6.0 * DAY_MS,
        (Some(0.0), Some(7.0 * DAY_MS))
    )]
    #[case::date_skips_a_grid_value_a_few_ms_short_of_a_day(
        &[("min", "2026-01-01"), ("step", "1.00001")],
        InputKind::Date,
        20_455.0 * DAY_MS,
        (Some(20_454.0 * DAY_MS), None)
    )]
    #[case::decimal_step(&[("step", "0.1")], InputKind::Number, 0.35, (Some(0.3), Some(0.4)))]
    #[case::any(&[("step", "any")], InputKind::Number, 0.35, (None, None))]
    fn nearest_step_values_gives_the_grid_values_around_a_value(
        #[case] attributes: &[(&str, &str)],
        #[case] kind: InputKind,
        #[case] value: f64,
        #[case] want: (Option<f64>, Option<f64>),
    ) {
        let (tree, id) = input(attributes);

        assert_eq!(
            nearest_step_values(tree.get(id).unwrap(), kind, &decimal(value)),
            want
        );
    }

    #[rstest]
    #[case::minimum_and_default_step(InputKind::Range, &[("min", "3")], Some(("3", "1")))]
    #[case::value_without_minimum(InputKind::Range, &[("value", "2"), ("step", "5")], Some(("2", "5")))]
    #[case::minimum_before_value(InputKind::Number, &[("min", "1"), ("value", "2")], Some(("1", "1")))]
    #[case::default_base(InputKind::Range, &[], Some(("0", "1")))]
    #[case::invalid_step(InputKind::Number, &[("step", "x")], Some(("0", "1")))]
    #[case::negative_step(InputKind::Number, &[("step", "-2")], Some(("0", "1")))]
    #[case::date(InputKind::Date, &[], Some(("0", "86400000")))]
    #[case::week(InputKind::Week, &[], Some(("-259200000", "604800000")))]
    #[case::time(InputKind::Time, &[], Some(("0", "60000")))]
    #[case::any(InputKind::Range, &[("step", "ANY")], None)]
    fn the_step_grid_starts_at_the_minimum_then_the_value_then_the_base_of_the_state(
        #[case] kind: InputKind,
        #[case] attributes: &[(&str, &str)],
        #[case] want: Option<(&str, &str)>,
    ) {
        let (tree, id) = input(attributes);
        let want = want.map(|(base, width)| StepGrid {
            base: Decimal::parse(base).unwrap(),
            width: Decimal::parse(width).unwrap(),
        });

        assert_eq!(step_grid(tree.get(id).unwrap(), kind), want);
    }

    #[test]
    fn a_neighbor_past_the_float_range_is_left_out() {
        let (tree, id) = input(&[("type", "date"), ("step", "1e308")]);
        let node = tree.get(id).unwrap();
        let value = value_decimal(InputKind::Date, "1970-01-02").unwrap();

        assert_eq!(
            nearest_step_values(node, InputKind::Date, &value),
            (Some(0.0), None)
        );
    }
}
