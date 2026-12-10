// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The HTML rules for parsing the integers of attribute values.

/// Parses an integer attribute value, such as `tabindex`: optional leading ASCII whitespace, an
/// optional sign, then digits. Trailing characters are ignored. Returns `None` when the digits are
/// missing or exceed `i32`.
#[must_use]
pub fn parse_integer(value: &str) -> Option<i32> {
    i32::try_from(parse_wide_integer(value)?).ok()
}

/// Parses an integer attribute value as `parse_integer` does, with a value past `i32` saturated
/// to `i32::MIN` or `i32::MAX`.
#[must_use]
pub fn parse_integer_saturating(value: &str) -> Option<i32> {
    let value = parse_wide_integer(value)?;
    Some(i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX }))
}

/// Parses a non-negative integer attribute value, such as `maxlength`, as `parse_integer` does,
/// with a value past `u32` saturated to `u32::MAX`. Returns `None` when the digits are missing or
/// the value is negative.
#[must_use]
pub fn parse_non_negative_saturating(value: &str) -> Option<u32> {
    let value = u64::try_from(parse_wide_integer(value)?).ok()?;
    Some(u32::try_from(value).unwrap_or(u32::MAX))
}

/// The integer of `value` as `parse_integer` reads it, saturated to `i64`.
#[must_use]
pub fn parse_wide_integer(value: &str) -> Option<i64> {
    let value = value.trim_start_matches([' ', '\t', '\n', '\x0c', '\r']);
    let (negative, rest) = match value.as_bytes().first()? {
        b'-' => (true, &value[1..]),
        b'+' => (false, &value[1..]),
        _ => (false, value),
    };
    let digits = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if digits == 0 {
        return None;
    }
    Some(rest[..digits].bytes().fold(0_i64, |number, digit| {
        let digit = i64::from(digit - b'0');
        let shifted = number.saturating_mul(10);
        if negative {
            shifted.saturating_sub(digit)
        } else {
            shifted.saturating_add(digit)
        }
    }))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case(" 1.5", Some(1))]
    #[case("+1", Some(1))]
    #[case("-0", Some(0))]
    #[case("-1", Some(-1))]
    #[case("\t\n 7x", Some(7))]
    #[case("1e3", Some(1))]
    #[case("abc", None)]
    #[case("", None)]
    #[case("+", None)]
    #[case("-", None)]
    #[case(".5", None)]
    #[case("2147483648", None)]
    #[case("-2147483649", None)]
    #[case("99999999999", None)]
    #[case("2147483647", Some(i32::MAX))]
    #[case("-2147483648", Some(i32::MIN))]
    fn an_integer_text_parses_to_its_leading_integer(
        #[case] text: &str,
        #[case] want: Option<i32>,
    ) {
        assert_eq!(parse_integer(text), want);
    }

    #[rstest]
    #[case::above("2147483648", Some(i32::MAX))]
    #[case::below("-2147483649", Some(i32::MIN))]
    #[case::past_i64("99999999999999999999", Some(i32::MAX))]
    #[case::in_range("-7", Some(-7))]
    #[case::no_digits("-", None)]
    fn a_saturating_integer_parse_clamps_past_i32(#[case] text: &str, #[case] want: Option<i32>) {
        assert_eq!(parse_integer_saturating(text), want);
    }

    #[rstest]
    #[case::empty("", None)]
    #[case::plus("+", None)]
    #[case::minus("-", None)]
    #[case::letters("abc", None)]
    #[case::negative("-1", None)]
    #[case::negative_zero("-0", Some(0))]
    #[case::leading_whitespace(" \t\n7", Some(7))]
    #[case::trailing_characters("7x", Some(7))]
    #[case::fraction("1.5", Some(1))]
    #[case::u32_max("4294967295", Some(u32::MAX))]
    #[case::past_u32("4294967296", Some(u32::MAX))]
    #[case::past_i64("99999999999999999999", Some(u32::MAX))]
    fn a_non_negative_parse_follows_the_html_rules(#[case] text: &str, #[case] want: Option<u32>) {
        assert_eq!(parse_non_negative_saturating(text), want);
    }

    #[rstest]
    #[case::in_range("-3x", Some(-3))]
    #[case::above("99999999999999999999", Some(i64::MAX))]
    #[case::below("-99999999999999999999", Some(i64::MIN))]
    #[case::exactly_the_minimum("-9223372036854775808", Some(i64::MIN))]
    #[case::exactly_the_maximum("9223372036854775807", Some(i64::MAX))]
    #[case::no_digits("x", None)]
    fn a_wide_integer_parse_saturates_past_i64(#[case] text: &str, #[case] want: Option<i64>) {
        assert_eq!(parse_wide_integer(text), want);
    }
}
