// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The steps of the value of an `input`: by its step methods, its keys and a position on a range.

use super::decimal::Decimal;
use super::kind::{InputKind, input_kind};
use super::sanitize::range_value;
use super::value_format::{civil, iso_week};
use super::value_parse::{
    DAY_MS, StepGrid, decimal_limits, grid_of, time_text, value_decimal, within_calendar,
};
use crate::tree::VirtualNode;

/// Why a value cannot be stepped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepError {
    /// The node is no `input` of a state with a step.
    NotApplicable,
    /// The `step` is `any`.
    NoStep,
}

/// One step of a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepCall {
    /// Whether the value goes up.
    pub up: bool,
    /// The number of steps.
    pub n: i32,
    /// Whether a key asks for it. A key steps `step="any"` by the default step, takes a value
    /// outside a limit to that limit, and makes no step of an unchanged text.
    pub by_key: bool,
}

/// The value a step gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stepped {
    /// The text of the new value.
    pub text: String,
    /// Whether the step is announced before it is written. A jump to a limit is not.
    pub announced: bool,
}

/// A move of the value of a range by a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeMotion {
    /// One step up.
    Up,
    /// One step down.
    Down,
    /// One step toward the left end.
    Left,
    /// One step toward the right end.
    Right,
    /// A large step up.
    PageUp,
    /// A large step down.
    PageDown,
    /// To the minimum.
    Home,
    /// To the maximum.
    End,
}

/// The value that the step `call` gives the `input` `node` holding `value`. `None` when the step
/// changes nothing.
///
/// # Errors
///
/// [`StepError::NotApplicable`] for a node with no step, and [`StepError::NoStep`] for
/// `step="any"` unless a key asks.
pub fn stepped_value(
    node: &VirtualNode,
    value: &str,
    call: StepCall,
) -> Result<Option<Stepped>, StepError> {
    let kind = input_kind(node);
    if !node.is_html("input") || !kind.has_range_limits() {
        return Err(StepError::NotApplicable);
    }
    let grid = grid_of(node, kind, call.by_key).ok_or(StepError::NoStep)?;
    Ok(step_on(node, kind, &grid, value, call))
}

fn step_on(
    node: &VirtualNode,
    kind: InputKind,
    grid: &StepGrid,
    value: &str,
    call: StepCall,
) -> Option<Stepped> {
    let StepGrid { base, width } = grid;
    let on_grid = |count| base.add(&width.times(&count));
    let at_most = |bound: &Decimal| on_grid(grid.position(bound).0);
    let at_least = |bound: &Decimal| {
        let (steps, exact) = grid.position(bound);
        on_grid(if exact { steps } else { steps + 1 })
    };
    let (min, max) = decimal_limits(node, kind);
    if let (Some(min), Some(max)) = (&min, &max)
        && (min > max || at_least(min) > *max)
    {
        return None;
    }
    let parsed = value_decimal(kind, value);
    let empty = parsed.is_none();
    let before = parsed.unwrap_or_default();
    let jump = match (call.by_key, call.up) {
        (true, true) => min.as_ref().filter(|&min| before < *min).map(at_least),
        (true, false) => max.as_ref().filter(|&max| before > *max).map(at_most),
        (false, _) => None,
    };
    let announced = jump.is_none();
    let next = if let Some(limit) = jump {
        limit.rounded()
    } else {
        let (steps, exact) = grid.position(&before);
        let mut next = on_grid(match (exact, call.up) {
            (true, true) => steps + i64::from(call.n),
            (true, false) => steps - i64::from(call.n),
            (false, true) => steps + 1,
            (false, false) => steps,
        });
        if let Some(min) = min.as_ref().filter(|&min| next < *min) {
            next = at_least(min);
        }
        if let Some(max) = max.as_ref().filter(|&max| next > *max) {
            next = at_most(max);
        }
        let next = next.rounded();
        let backward = if call.up {
            next < before
        } else {
            next > before
        };
        if backward && !(call.by_key && empty) {
            return None;
        }
        if kind == InputKind::Month {
            whole_months(&before, next, call.up)
        } else {
            next
        }
    };
    let text = number_text(kind, &next)?;
    (!call.by_key || text != value).then_some(Stepped { text, announced })
}

/// `next`, or for a fraction of a month `before` moved by the distance to `next` in whole
/// months, at least one. No month has a text for a fraction.
fn whole_months(before: &Decimal, next: Decimal, up: bool) -> Decimal {
    if next.to_f64().fract() == 0.0 {
        return next;
    }
    let months = match next.sub(before).to_f64().round() {
        0.0 if up => 1.0,
        0.0 => -1.0,
        months => months,
    };
    before.add(&Decimal::shortest(months).unwrap_or_default())
}

/// The text of `number` in the state `kind`, `None` where the state has no text for it.
fn number_text(kind: InputKind, number: &Decimal) -> Option<String> {
    let value = number.to_f64();
    if !value.is_finite() || !within_calendar(kind, value) {
        return None;
    }
    let date = |milliseconds: f64| {
        let (year, month, day) = civil((milliseconds / DAY_MS).floor());
        (year >= 1.0).then(|| format!("{year:04}-{month:02}-{day:02}"))
    };
    match kind {
        InputKind::Date => date(value),
        InputKind::Month => {
            let year = 1970.0 + (value / 12.0).floor();
            let month = value.rem_euclid(12.0).floor() + 1.0;
            (year >= 1.0).then(|| format!("{year:04}-{month:02}"))
        }
        InputKind::Week => {
            let (year, week) = iso_week((value / DAY_MS).floor());
            (year >= 1.0).then(|| format!("{year:04}-W{week:02}"))
        }
        InputKind::Time => time_text(value),
        InputKind::LocalDateTime => Some(format!(
            "{}T{}",
            date(value)?,
            time_text(value.rem_euclid(DAY_MS))?
        )),
        _ => Some(number.text()),
    }
}

/// The value of the range `node` after `motion` from `value`, where `rtl` swaps left and right.
/// `None` when the value stays.
#[must_use]
pub fn range_moved(
    node: &VirtualNode,
    value: &str,
    motion: RangeMotion,
    rtl: bool,
) -> Option<String> {
    let (min, max) = decimal_limits(node, InputKind::Range);
    let (min, max) = (min.unwrap_or_default(), max.unwrap_or_default());
    let now = Decimal::parse(value)?;
    let span = max.sub(&min);
    let step =
        grid_of(node, InputKind::Range, false).map_or_else(|| span.shifted(2), |grid| grid.width);
    let big = span.shifted(1).max(step.clone());
    let right = if rtl { step.mul_int(-1) } else { step.clone() };
    let target = match motion {
        RangeMotion::Up => now.add(&step),
        RangeMotion::Down => now.sub(&step),
        RangeMotion::Right => now.add(&right),
        RangeMotion::Left => now.sub(&right),
        RangeMotion::PageUp => now.add(&big),
        RangeMotion::PageDown => now.sub(&big),
        RangeMotion::Home => min.clone(),
        RangeMotion::End => max.clone(),
    };
    // Past the float range the text is `Infinity`, which reads as no value.
    let next = range_value(node, &target.clamp(min, max).text());
    (Decimal::parse(&next) != Some(now)).then_some(next)
}

/// The value of the range `node` at `fraction` of the way from its minimum to its maximum.
#[must_use]
pub fn range_value_at(node: &VirtualNode, fraction: f64) -> String {
    let (min, max) = decimal_limits(node, InputKind::Range);
    let (min, max) = (min.unwrap_or_default(), max.unwrap_or_default());
    let fraction = Decimal::shortest(fraction).unwrap_or_default();
    let at = min.add(&max.sub(&min).mul(&fraction)).round_significant(15);
    // Rounding up can leave the float range.
    range_value(node, &at.clamp(min, max).text())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::form::sanitize_value;
    use crate::tests::node;
    use crate::tree::{NodeId, VirtualTree};
    use rstest::rstest;

    /// An element `tag` carrying `attributes`.
    fn element(tag: &str, attributes: &[(&str, &str)]) -> (VirtualTree, NodeId) {
        let mut tree = VirtualTree::new();
        let id = node(&mut tree, tag);
        for (name, value) in attributes {
            tree.set_attribute(id, *name, *value).unwrap();
        }
        (tree, id)
    }

    fn up(n: i32) -> StepCall {
        StepCall {
            up: true,
            n,
            by_key: false,
        }
    }

    fn down(n: i32) -> StepCall {
        StepCall {
            up: false,
            n,
            by_key: false,
        }
    }

    /// The text that `call` gives an `input` of `kind` carrying `attributes` and holding `value`.
    fn stepped(
        kind: &str,
        attributes: &[(&str, &str)],
        value: &str,
        call: StepCall,
    ) -> Option<String> {
        let attributes = [&[("type", kind)][..], attributes].concat();
        let (tree, id) = element("input", &attributes);

        stepped_value(tree.get(id).unwrap(), value, call)
            .unwrap()
            .map(|stepped| stepped.text)
    }

    #[rstest]
    #[case::one_step("1", up(1), Some("2"))]
    #[case::three_steps("1", up(3), Some("4"))]
    #[case::a_step_down_that_would_go_up("1", down(-1), None)]
    #[case::no_negative_zero("-1", up(1), Some("0"))]
    #[case::large_number("1e21", up(1), Some("1e+21"))]
    #[case::digits_beyond_a_float("999999999999999999999", up(1), Some("1e+21"))]
    #[case::no_step_count_writes_the_number("1.0", up(0), Some("1"))]
    #[case::an_empty_value_steps_up_from_zero("", up(1), Some("1"))]
    #[case::a_bad_value_steps_down_from_zero("abc", down(1), Some("-1"))]
    fn a_number_steps_by_its_default_step(
        #[case] value: &str,
        #[case] call: StepCall,
        #[case] want: Option<&str>,
    ) {
        assert_eq!(stepped("number", &[], value, call).as_deref(), want);
    }

    #[rstest]
    #[case::number("number", &[("step", "0.1")], "0.2", up(1), Some("0.3"))]
    #[case::range("range", &[("step", "0.1")], "0.2", up(1), Some("0.3"))]
    #[case::trailing_zero("number", &[("value", "1.50")], "1.50", up(1), Some("2.5"))]
    #[case::exponent("number", &[("step", "1e-7")], "1e-7", up(1), Some("2e-7"))]
    #[case::step_below_the_digits("number", &[("step", "1e-20")], "0.1", up(1), Some("0.1"))]
    #[case::off_the_grid_up("number", &[("min", "0"), ("step", "2")], "3", up(1), Some("4"))]
    #[case::off_the_grid_down("number", &[("min", "0"), ("step", "2")], "3", down(1), Some("2"))]
    #[case::grid_of_the_value_up("number", &[("value", "3"), ("step", "2")], "3", up(1), Some("5"))]
    #[case::grid_of_the_value_down("number", &[("value", "3"), ("step", "2")], "3", down(1), Some("1"))]
    #[case::step_past_the_base("number", &[("min", "0"), ("step", "3")], "1", down(1), Some("0"))]
    #[case::below_the_minimum("number", &[("min", "5")], "1", up(1), Some("5"))]
    #[case::above_the_maximum("number", &[("max", "5")], "9", down(1), Some("5"))]
    #[case::last_step_within_the_maximum(
        "number", &[("min", "0"), ("max", "10"), ("step", "3")], "9", up(1), Some("9")
    )]
    #[case::up_would_go_down("number", &[("max", "0")], "1", up(1), None)]
    #[case::past_the_largest_float("number", &[("step", "1e308")], "1e308", up(1), None)]
    #[case::off_the_grid_at_the_maximum(
        "number", &[("min", "1"), ("max", "1.5"), ("step", "1")], "1.2", up(1), None
    )]
    #[case::minimum_above_maximum("number", &[("min", "10"), ("max", "5")], "7", up(1), None)]
    #[case::no_grid_value_within_the_limits(
        "range", &[("max", "0.2"), ("step", "1"), ("value", "0.5")], "0.2", down(1), None
    )]
    fn a_step_stays_on_the_grid_and_within_the_limits(
        #[case] kind: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] value: &str,
        #[case] call: StepCall,
        #[case] want: Option<&str>,
    ) {
        assert_eq!(stepped(kind, attributes, value, call).as_deref(), want);
    }

    #[rstest]
    #[case::date("date", &[], "2026-01-31", up(1), Some("2026-02-01"))]
    #[case::month("month", &[], "2026-12", up(1), Some("2027-01"))]
    #[case::week_53("week", &[], "2026-W53", up(1), Some("2027-W01"))]
    #[case::another_week_53("week", &[], "2020-W53", up(1), Some("2021-W01"))]
    #[case::an_invalid_week_is_empty("week", &[], "", up(1), Some("1970-W02"))]
    #[case::time("time", &[], "10:00", up(1), Some("10:01"))]
    #[case::time_seconds("time", &[("step", "1")], "10:00:30", up(1), Some("10:00:31"))]
    #[case::time_fraction("time", &[("step", "0.001")], "10:00:30.5", up(1), Some("10:00:30.501"))]
    #[case::local("datetime-local", &[], "2026-12-31T23:59", up(1), Some("2027-01-01T00:00"))]
    #[case::midnight_before_1970(
        "datetime-local", &[], "1969-12-30T23:59", up(1), Some("1969-12-31T00:00")
    )]
    #[case::time_past_the_day("time", &[], "23:59", up(1), None)]
    #[case::time_past_the_last_millisecond(
        "time", &[("step", "0.001")], "23:59:59.999", up(1), None
    )]
    #[case::time_before_the_day("time", &[], "00:00", down(1), None)]
    #[case::date_before_year_one("date", &[], "0001-01-01", down(1), None)]
    #[case::month_before_year_one("month", &[], "0001-01", down(1), None)]
    #[case::week_before_year_one("week", &[], "0001-W01", down(1), None)]
    #[case::first_date("date", &[], "0001-01-02", down(1), Some("0001-01-01"))]
    #[case::five_digit_year("date", &[], "9999-12-31", up(1), Some("10000-01-01"))]
    fn a_date_or_time_steps_and_is_written_in_the_form_of_its_state(
        #[case] kind: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] value: &str,
        #[case] call: StepCall,
        #[case] want: Option<&str>,
    ) {
        assert_eq!(stepped(kind, attributes, value, call).as_deref(), want);
    }

    #[rstest]
    #[case::half_up("0.5", true, "2026-02")]
    #[case::half_down("0.5", false, "2025-12")]
    #[case::under_half_up("0.4", true, "2026-02")]
    #[case::under_half_down("0.4", false, "2025-12")]
    #[case::one_and_under_half_up("1.4", true, "2026-02")]
    #[case::one_and_under_half_down("1.4", false, "2025-12")]
    #[case::one_and_a_half_up("1.5", true, "2026-03")]
    #[case::one_and_a_half_down("1.5", false, "2025-11")]
    #[case::two_and_under_half_up("2.4", true, "2026-03")]
    #[case::two_and_under_half_down("2.4", false, "2025-11")]
    fn a_month_step_with_a_fraction_moves_by_whole_months(
        #[case] step: &str,
        #[case] is_up: bool,
        #[case] want: &str,
    ) {
        let call = if is_up { up(1) } else { down(1) };

        let got = stepped("month", &[("step", step)], "2026-01", call);

        assert_eq!(got.as_deref(), Some(want));
    }

    #[rstest]
    #[case::date_up("date", "2026-01-01", up(1), "2026-01-01")]
    #[case::date_down("date", "2026-01-01", down(1), "2025-12-31")]
    #[case::week_up("week", "2026-W01", up(1), "2026-W01")]
    #[case::week_down("week", "2026-W01", down(1), "2025-W52")]
    fn half_a_date_or_week_step_is_written_as_the_day_or_week_that_holds_it(
        #[case] kind: &str,
        #[case] value: &str,
        #[case] call: StepCall,
        #[case] want: &str,
    ) {
        let got = stepped(kind, &[("step", "0.5")], value, call);

        assert_eq!(got.as_deref(), Some(want));
    }

    /// The text a key step gives a number `input`, and whether it is announced.
    fn key_stepped(
        attributes: &[(&str, &str)],
        value: &str,
        is_up: bool,
    ) -> Option<(String, bool)> {
        let attributes = [&[("type", "number")][..], attributes].concat();
        let (tree, id) = element("input", &attributes);
        let call = StepCall {
            up: is_up,
            n: 1,
            by_key: true,
        };

        stepped_value(tree.get(id).unwrap(), value, call)
            .unwrap()
            .map(|step| (step.text, step.announced))
    }

    #[test]
    fn a_key_steps_an_any_step_by_the_default_step() {
        let got = key_stepped(&[("step", "any"), ("value", "1.5")], "1.5", true);

        assert_eq!(got, Some(("2.5".to_owned(), true)));
    }

    #[rstest]
    #[case::jump_to_the_minimum(&[("min", "5")], "2", true, Some(("5", false)))]
    #[case::jump_to_the_maximum(&[("max", "5")], "9", false, Some(("5", false)))]
    #[case::empty_jumps_up(&[("min", "5")], "", true, Some(("5", false)))]
    #[case::empty_steps_down_to_the_minimum(&[("min", "5")], "", false, Some(("5", true)))]
    fn a_key_announces_a_step_but_not_a_jump_to_a_limit(
        #[case] attributes: &[(&str, &str)],
        #[case] value: &str,
        #[case] is_up: bool,
        #[case] want: Option<(&str, bool)>,
    ) {
        let want = want.map(|(text, announced)| (text.to_owned(), announced));

        assert_eq!(key_stepped(attributes, value, is_up), want);
    }

    #[rstest]
    #[case::away_from_the_minimum(&[("min", "5")], "2", false)]
    #[case::unchanged_text(&[("max", "5")], "5", true)]
    fn a_key_step_with_no_new_value_gives_none(
        #[case] attributes: &[(&str, &str)],
        #[case] value: &str,
        #[case] is_up: bool,
    ) {
        assert_eq!(key_stepped(attributes, value, is_up), None);
    }

    #[rstest]
    #[case::up(&[], "50", RangeMotion::Up, false, Some("51"))]
    #[case::down(&[], "50", RangeMotion::Down, false, Some("49"))]
    #[case::left(&[], "50", RangeMotion::Left, false, Some("49"))]
    #[case::right(&[], "50", RangeMotion::Right, false, Some("51"))]
    #[case::rtl_left(&[], "50", RangeMotion::Left, true, Some("51"))]
    #[case::rtl_right(&[], "50", RangeMotion::Right, true, Some("49"))]
    #[case::page_up_by_a_tenth(&[], "50", RangeMotion::PageUp, false, Some("60"))]
    #[case::page_down_by_a_tenth(&[], "50", RangeMotion::PageDown, false, Some("40"))]
    #[case::page_by_a_large_step(&[("step", "20")], "40", RangeMotion::PageUp, false, Some("60"))]
    #[case::home(&[], "50", RangeMotion::Home, false, Some("0"))]
    #[case::end(&[], "50", RangeMotion::End, false, Some("100"))]
    #[case::any_step(&[("max", "10"), ("step", "any")], "5", RangeMotion::Up, false, Some("5.1"))]
    #[case::at_the_maximum(&[], "100", RangeMotion::Up, false, None)]
    #[case::page_past_the_largest_float(
        &[("max", "1.7e308")], "1.7e308", RangeMotion::PageUp, false, None
    )]
    fn a_key_moves_a_range(
        #[case] attributes: &[(&str, &str)],
        #[case] value: &str,
        #[case] motion: RangeMotion,
        #[case] rtl: bool,
        #[case] want: Option<&str>,
    ) {
        let attributes = [&[("type", "range")][..], attributes].concat();
        let (tree, id) = element("input", &attributes);

        let got = range_moved(tree.get(id).unwrap(), value, motion, rtl);

        assert_eq!(got.as_deref(), want);
    }

    #[rstest]
    #[case::readonly("readonly")]
    #[case::disabled("disabled")]
    fn a_step_method_steps_a_control_the_user_cannot_change(#[case] attribute: &str) {
        let got = stepped("number", &[(attribute, "")], "1", up(1));

        assert_eq!(got.as_deref(), Some("2"));
    }

    #[rstest]
    #[case::any_step("input", &[("type", "number"), ("step", "any")], StepError::NoStep)]
    #[case::text_input("input", &[], StepError::NotApplicable)]
    #[case::no_input("div", &[("type", "number")], StepError::NotApplicable)]
    fn a_value_with_no_step_is_an_error(
        #[case] tag: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] want: StepError,
    ) {
        let (tree, id) = element(tag, attributes);

        assert_eq!(stepped_value(tree.get(id).unwrap(), "1", up(1)), Err(want));
    }

    #[rstest]
    #[case::start(&[("max", "10")], 8.0, "0")]
    #[case::early(&[("max", "10")], 50.0, "2.28260869565217")]
    #[case::trailing_zero(&[("max", "10")], 70.0, "3.3695652173913")]
    #[case::middle(&[("max", "10")], 100.0, "5")]
    #[case::late(&[("max", "10")], 191.0, "9.94565217391304")]
    #[case::unit_range(&[("max", "1")], 70.0, "0.33695652173913")]
    #[case::the_result_is_rounded(&[("max", "3")], 50.0, "0.684782608695652")]
    #[case::from_a_fraction_minimum(&[("min", "0.1"), ("max", "10.1")], 50.0, "2.38260869565217")]
    #[case::negative(&[("min", "-10"), ("max", "0")], 50.0, "-7.71739130434783")]
    fn a_position_on_a_range_gives_a_value_of_15_significant_digits(
        #[case] limits: &[(&str, &str)],
        #[case] offset: f64,
        #[case] want: &str,
    ) {
        let attributes = [&[("type", "range"), ("step", "any")][..], limits].concat();
        let (tree, id) = element("input", &attributes);
        // A 200 wide range with a thumb of 16.
        let fraction = (offset - 8.0) / 184.0;

        assert_eq!(range_value_at(tree.get(id).unwrap(), fraction), want);
    }

    #[rstest]
    #[case::number("number", &[("step", "0.1")], "0.2")]
    #[case::range_off_its_base("range", &[("min", "0.1"), ("step", "0.3")], "0.4")]
    #[case::date("date", &[("step", "1.5")], "2026-01-01")]
    #[case::month("month", &[("step", "1.5")], "2026-01")]
    #[case::week("week", &[("step", "1.5")], "2026-W01")]
    #[case::time("time", &[("step", "0.0015")], "10:00")]
    #[case::local("datetime-local", &[("step", "0.0015")], "2026-01-01T10:00")]
    fn a_stepped_value_is_kept_by_sanitization(
        #[case] kind: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] value: &str,
    ) {
        let attributes = [&[("type", kind)][..], attributes].concat();
        let (tree, id) = element("input", &attributes);
        let input = tree.get(id).unwrap();
        let text = stepped_value(input, value, up(1)).unwrap().unwrap().text;

        assert_eq!(sanitize_value(input, &text, &str::to_owned), text);
    }

    fn key_moved(input: &VirtualNode) -> String {
        range_moved(input, "0.4", RangeMotion::Up, false).unwrap()
    }

    fn dragged(input: &VirtualNode) -> String {
        range_value_at(input, 0.5)
    }

    #[rstest]
    #[case::key(key_moved)]
    #[case::drag(dragged)]
    fn a_moved_range_value_is_kept_by_sanitization(
        #[case] moved: for<'a> fn(&'a VirtualNode) -> String,
    ) {
        let attributes = [("type", "range"), ("min", "0.1"), ("step", "0.3")];
        let (tree, id) = element("input", &attributes);
        let input = tree.get(id).unwrap();
        let text = moved(input);

        assert_eq!(sanitize_value(input, &text, &str::to_owned), text);
    }

    #[test]
    fn a_position_at_the_largest_float_gives_the_maximum() {
        let max = "1.7976931348623157e+308";
        let (tree, id) = element("input", &[("type", "range"), ("max", max)]);

        assert_eq!(range_value_at(tree.get(id).unwrap(), 1.0), max);
    }
}
