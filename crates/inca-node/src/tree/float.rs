// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The HTML rules for parsing floating-point number values.

/// Parses a number attribute value, such as the `value` of a `progress`: optional leading ASCII
/// whitespace, an optional sign, digits with an optional fraction and exponent. Trailing
/// characters are ignored. Returns `None` when the digits are missing or the number is not finite.
#[must_use]
pub fn parse_float_value(value: &str) -> Option<f64> {
    let value = value.trim_ascii_start();
    let bytes = value.as_bytes();
    let digits_from = |start: usize| {
        bytes
            .iter()
            .skip(start)
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let mut end = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let whole = digits_from(end);
    end += whole;
    if bytes.get(end) == Some(&b'.') {
        let fraction = digits_from(end + 1);
        if whole == 0 && fraction == 0 {
            return None;
        }
        end += 1 + fraction;
    } else if whole == 0 {
        return None;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let exponent = digits_from(end + 1 + sign);
        if exponent > 0 {
            end += 1 + sign + exponent;
        }
    }
    // Adding zero turns -0 into 0, which the rules leave out of their results.
    value[..end]
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
        .map(|number| number + 0.0)
}

#[cfg(test)]
mod tests {
    use super::parse_float_value;
    use rstest::rstest;

    #[rstest]
    #[case::space_exponent_and_tail(" 1.5e1x", Some(15.0))]
    #[case::no_whole(".5", Some(0.5))]
    #[case::sign_alone("-", None)]
    #[case::empty("", None)]
    #[case::point_alone(".e1", None)]
    #[case::point_without_fraction("1.e2", Some(100.0))]
    #[case::exponent_without_digits("2e+", Some(2.0))]
    #[case::plus_and_negative_exponent("+5e-1", Some(0.5))]
    #[case::not_finite("1e999", None)]
    fn a_number_value_is_read_up_to_its_end(#[case] text: &str, #[case] want: Option<f64>) {
        assert_eq!(parse_float_value(text), want);
    }

    #[test]
    fn a_negative_zero_is_read_as_zero() {
        assert!(parse_float_value("-0").is_some_and(f64::is_sign_positive));
    }
}
