// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Exact decimal numbers, for the step arithmetic of form controls.

use std::cmp::Ordering;

use num_bigint::BigInt;

use super::value_parse::parse_float;
use crate::tree::shortest_number_text;

/// An exact decimal number, `coefficient × 10^exponent`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decimal {
    /// Without a trailing zero digit, so that one number has one form.
    coefficient: BigInt,
    /// Zero for the number zero.
    exponent: i32,
}

impl Decimal {
    fn new(mut coefficient: BigInt, mut exponent: i32) -> Self {
        if coefficient == BigInt::ZERO {
            return Self::default();
        }
        while &coefficient % 10_u32 == BigInt::ZERO {
            coefficient /= 10_u32;
            exponent += 1;
        }
        Self {
            coefficient,
            exponent,
        }
    }

    /// The decimal of the shortest digits that read back as `number`.
    pub(super) fn shortest(number: f64) -> Option<Self> {
        let text = format!("{number:e}");
        let (mantissa, exponent) = text.split_once('e')?;
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        Some(Self::new(
            format!("{whole}{fraction}").parse().ok()?,
            exponent.parse::<i32>().ok()? - i32::try_from(fraction.len()).ok()?,
        ))
    }

    /// The number of a valid floating-point number: the shortest decimal of its nearest float.
    /// `None` for a text that [`parse_float`] refuses.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        parse_float(text).and_then(Self::shortest)
    }

    /// The exact number of a float with no fraction, `None` for any other.
    #[must_use]
    pub fn from_integer_f64(number: f64) -> Option<Self> {
        // A precision of 0 prints every digit of the float.
        (number.fract() == 0.0)
            .then(|| format!("{number:.0}").parse().ok())
            .flatten()
            .map(|coefficient| Self::new(coefficient, 0))
    }

    /// The nearest float, infinite beyond the float range.
    #[must_use]
    pub fn to_f64(&self) -> f64 {
        format!("{}e{}", self.coefficient, self.exponent)
            .parse()
            .unwrap_or(f64::NAN)
    }

    /// The decimal of the nearest float, or the number itself beyond the float range.
    #[must_use]
    pub fn rounded(&self) -> Self {
        Self::shortest(self.to_f64()).unwrap_or_else(|| self.clone())
    }

    /// The nearest number with at most `digits` significant digits, a halfway one away from zero.
    #[must_use]
    pub fn round_significant(&self, digits: usize) -> Self {
        let length = self.coefficient.magnitude().to_string().len();
        let Some(dropped) = length
            .checked_sub(digits)
            .and_then(|dropped| u32::try_from(dropped).ok())
        else {
            return self.clone();
        };
        let unit = BigInt::from(10).pow(dropped);
        let mut kept = &self.coefficient / &unit;
        let twice = (&self.coefficient % &unit) * 2;
        if twice >= unit {
            kept += 1;
        } else if twice <= -&unit {
            kept -= 1;
        }
        Self::new(kept, self.exponent + i32::try_from(dropped).unwrap_or(0))
    }

    /// The text of the number as a number value writes it, rounded to its nearest float.
    #[must_use]
    pub fn text(&self) -> String {
        shortest_number_text(self.to_f64())
    }

    /// The coefficient of the number written with `exponent`, which is at most its own.
    fn scaled(&self, exponent: i32) -> BigInt {
        &self.coefficient * BigInt::from(10).pow(self.exponent.abs_diff(exponent))
    }

    /// The sum of the two numbers.
    #[must_use]
    pub fn add(&self, other: &Self) -> Self {
        let exponent = self.exponent.min(other.exponent);
        Self::new(self.scaled(exponent) + other.scaled(exponent), exponent)
    }

    /// The number less `other`.
    #[must_use]
    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.mul_int(-1))
    }

    pub(super) fn times(&self, count: &BigInt) -> Self {
        Self::new(&self.coefficient * count, self.exponent)
    }

    /// The product of the two numbers.
    #[must_use]
    pub fn mul(&self, other: &Self) -> Self {
        Self::new(
            &self.coefficient * &other.coefficient,
            self.exponent + other.exponent,
        )
    }

    /// The number divided by ten to the power of `places`.
    pub(super) fn shifted(&self, places: i32) -> Self {
        Self::new(self.coefficient.clone(), self.exponent - places)
    }

    /// The number `count` times.
    #[must_use]
    pub fn mul_int(&self, count: i64) -> Self {
        self.times(&BigInt::from(count))
    }

    /// Half the number.
    #[must_use]
    pub fn half(&self) -> Self {
        Self::new(&self.coefficient * 5, self.exponent - 1)
    }

    /// The whole steps of `width` from `base` to the number, rounded down, and whether the number
    /// lies on a step. `width` is above zero.
    #[must_use]
    pub fn steps_from(&self, base: &Self, width: &Self) -> (BigInt, bool) {
        let exponent = self.exponent.min(base.exponent).min(width.exponent);
        let distance = self.scaled(exponent) - base.scaled(exponent);
        let width = width.scaled(exponent);
        let mut steps = &distance / &width;
        let rest = &distance % &width;
        let exact = rest == BigInt::ZERO;
        if !exact && rest.sign() != width.sign() {
            steps -= 1;
        }
        (steps, exact)
    }
}

impl From<i64> for Decimal {
    fn from(number: i64) -> Self {
        Self::new(number.into(), 0)
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        let exponent = self.exponent.min(other.exponent);
        self.scaled(exponent).cmp(&other.scaled(exponent))
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use rstest::rstest;

    fn decimal(text: &str) -> Decimal {
        Decimal::parse(text).unwrap()
    }

    #[rstest]
    #[case::integer("1", 1, 0)]
    #[case::negative("-1.5", -15, -1)]
    #[case::leading_point(".5", 5, -1)]
    #[case::exponent("1e3", 1, 3)]
    #[case::signed_exponent("1E-3", 1, -3)]
    #[case::one_tenth("0.1", 1, -1)]
    #[case::digits_beyond_a_float("0.10000000000000000001", 1, -1)]
    fn a_valid_float_text_is_its_shortest_decimal(
        #[case] text: &str,
        #[case] coefficient: i64,
        #[case] exponent: i32,
    ) {
        assert_eq!(decimal(text), Decimal::new(coefficient.into(), exponent));
    }

    #[rstest]
    #[case::trailing_point("1.")]
    #[case::plus_sign("+1")]
    #[case::bare_exponent("1e")]
    #[case::whitespace(" 1")]
    #[case::not_finite("1e999")]
    fn a_text_that_is_no_finite_float_is_no_decimal(#[case] text: &str) {
        assert_eq!(Decimal::parse(text), None);
    }

    #[rstest]
    #[case::sum_of_tenths("0.2", "0.1", "0.3")]
    #[case::beyond_the_digits_of_a_large_float("1e21", "1", "1e21")]
    #[case::beyond_the_digits_of_a_small_float("0.1", "1e-20", "0.1")]
    fn a_computed_decimal_rounds_to_its_nearest_float(
        #[case] left: &str,
        #[case] right: &str,
        #[case] want: &str,
    ) {
        assert_eq!(decimal(left).add(&decimal(right)).rounded(), decimal(want));
    }

    #[rstest]
    #[case::zero(0.0, "0")]
    #[case::one(1.0, "1")]
    #[case::minus_one(-1.0, "-1")]
    #[case::two_to_the_53(9_007_199_254_740_992.0, "9007199254740992")]
    #[case::minus_two_to_the_53(-9_007_199_254_740_992.0, "-9007199254740992")]
    #[case::last_date(8.64e15, "8640000000000000")]
    fn an_integer_float_gives_its_exact_decimal(#[case] number: f64, #[case] want: &str) {
        assert_eq!(
            Decimal::from_integer_f64(number),
            Some(Decimal::new(want.parse().unwrap(), 0))
        );
    }

    #[rstest]
    #[case::sum_of_tenths("0.2", "0.1", "0.3")]
    #[case::trailing_zero("1.50", "1", "2.5")]
    #[case::no_negative_zero("-1", "1", "0")]
    #[case::exponent_from_21_places("1e21", "0", "1e+21")]
    #[case::exponent_below_a_millionth("1e-7", "0", "1e-7")]
    #[case::a_millionth("0.000001", "0", "0.000001")]
    fn the_text_of_a_decimal_is_the_text_of_its_number(
        #[case] left: &str,
        #[case] right: &str,
        #[case] want: &str,
    ) {
        assert_eq!(decimal(left).add(&decimal(right)).text(), want);
    }
}
