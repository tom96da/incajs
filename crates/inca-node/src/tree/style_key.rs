// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The style keys a node's style props are stored under, and the keyword values they take.

use std::borrow::Cow;

/// Defines a keyword enum: its variants, `NAMES` and `from_name`. A variant
/// lists every name it takes, separated by `|`.
macro_rules! keywords {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $($(#[$vmeta:meta])* $variant:ident = $first:literal $(| $more:literal)*,)*
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub enum $name {
            $($(#[$vmeta])* $variant,)*
        }

        impl $name {
            /// Every name a style value of this kind takes, in declaration order.
            pub const NAMES: &[&str] = &[$($first, $($more,)*)*];

            /// The variant `name` stands for. Names compare without ASCII case.
            #[must_use]
            pub fn from_name(name: &str) -> Option<Self> {
                $(
                    if name.eq_ignore_ascii_case($first) $(|| name.eq_ignore_ascii_case($more))* {
                        return Some(Self::$variant);
                    }
                )*
                None
            }
        }
    };
}

keywords! {
    /// The values of `display`.
    pub enum DisplaySpec {
        Flex = "flex",
        Block = "block",
        Grid = "grid",
        None = "none",
    }
}

keywords! {
    /// The values of `visibility`.
    pub enum VisibilitySpec {
        Visible = "visible",
        Hidden = "hidden",
        Collapse = "collapse",
    }
}

keywords! {
    /// The values of `flex-direction`.
    pub enum FlexDirectionSpec {
        Row = "row",
        Column = "column",
        RowReverse = "row-reverse" | "row_reverse",
        ColumnReverse = "column-reverse" | "column_reverse",
    }
}

keywords! {
    /// The values of `align-items` and `justify-content`.
    pub enum AlignSpec {
        Start = "start" | "flex-start",
        End = "end" | "flex-end",
        Center = "center",
        Stretch = "stretch",
    }
}

keywords! {
    /// The values of `overflow`.
    pub enum OverflowSpec {
        Visible = "visible",
        /// Clips without making a scroll container.
        Clip = "clip",
        Hidden = "hidden",
        /// Scrolls, and a scrollbar of this axis can reserve width.
        Scroll = "scroll",
        /// Scrolls, and a scrollbar of this axis draws over the content.
        Auto = "auto",
    }
}

keywords! {
    /// The values of `outline-style`.
    pub enum OutlineStyleSpec {
        None = "none",
        /// The user agent ring.
        Auto = "auto",
        Solid = "solid",
        Dashed = "dashed",
    }
}

keywords! {
    /// The values of `appearance`.
    pub enum AppearanceSpec {
        None = "none",
        /// `auto` and the compatibility names that have its effect.
        Auto = "auto" | "searchfield" | "textarea" | "checkbox" | "radio" | "menulist"
            | "listbox" | "meter" | "progress-bar" | "button",
        Textfield = "textfield",
        MenulistButton = "menulist-button",
        Base = "base",
        BaseSelect = "base-select",
    }
}

/// The value a style key takes. A value the kind does not accept is dropped
/// with a warning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ValueKind {
    /// A px value `>= 0`. A text beyond the largest length applies at it.
    NonNegativePx,
    /// A px value `>= 0`, or `"auto"`. A text beyond the largest length applies at it.
    NonNegativePxOrAuto,
    /// A px value, or `"auto"`. A text beyond the largest length applies at it.
    PxOrAuto,
    /// A px value, negative allowed. A text beyond the largest length applies at it.
    Px,
    /// A px value `>= 0`, limited to the largest font size.
    FontSizePx,
    /// A decimal value `>= 0`. A text beyond the largest flex factor applies at it.
    NonNegativeNumber,
    /// A decimal value or a percentage, clamped to `0..=1` when used.
    Opacity,
    /// A number from `0` to `0xffffff`, or a string: `#rgb`, `#rgba`, `#rrggbb`,
    /// `#rrggbbaa`, `transparent`, `rgb()` or `rgba()`.
    Color,
    /// `"auto"`, or a color as [`ValueKind::Color`] reads it.
    ColorOrAuto,
    /// One to three parts in any order, at most one of each: a px width `>= 0`, an outline style
    /// and a color.
    Outline,
    /// One of the names.
    Keyword(&'static [&'static str]),
    /// One or two of the names separated by whitespace: x, then y.
    KeywordPair(&'static [&'static str]),
}

/// A style key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StyleKey {
    /// The key, in `snake_case`.
    pub key: &'static str,
    /// The CSS names of the same prop, in `snake_case`.
    pub aliases: &'static [&'static str],
    /// The legacy names of the same prop, in `snake_case`. They name the key but never write it.
    pub legacy: &'static [&'static str],
    /// The value the key takes.
    pub kind: ValueKind,
}

/// The style key `key` with its CSS names, its legacy names and the value it takes.
const fn key(
    key: &'static str,
    aliases: &'static [&'static str],
    legacy: &'static [&'static str],
    kind: ValueKind,
) -> StyleKey {
    StyleKey {
        key,
        aliases,
        legacy,
        kind,
    }
}

/// Every style key, in `snake_case`, with its CSS names, its legacy names and
/// the value it takes.
pub const STYLE_KEYS: &[StyleKey] = &[
    key("display", &[], &[], ValueKind::Keyword(DisplaySpec::NAMES)),
    key(
        "visibility",
        &[],
        &[],
        ValueKind::Keyword(VisibilitySpec::NAMES),
    ),
    key(
        "flex_direction",
        &[],
        &[],
        ValueKind::Keyword(FlexDirectionSpec::NAMES),
    ),
    key(
        "justify_content",
        &[],
        &[],
        ValueKind::Keyword(AlignSpec::NAMES),
    ),
    key(
        "align_items",
        &[],
        &[],
        ValueKind::Keyword(AlignSpec::NAMES),
    ),
    key("gap", &[], &[], ValueKind::NonNegativePx),
    key("width", &[], &[], ValueKind::NonNegativePxOrAuto),
    key("height", &[], &[], ValueKind::NonNegativePxOrAuto),
    key("border_width", &[], &[], ValueKind::NonNegativePx),
    key("background", &["background_color"], &[], ValueKind::Color),
    key("border_color", &[], &[], ValueKind::Color),
    key(
        "corner_radius",
        &["border_radius"],
        &[],
        ValueKind::NonNegativePx,
    ),
    key("text_color", &["color"], &[], ValueKind::Color),
    key("text_size", &["font_size"], &[], ValueKind::FontSizePx),
    key(
        "overflow",
        &[],
        &[],
        ValueKind::KeywordPair(OverflowSpec::NAMES),
    ),
    key(
        "overflow_x",
        &[],
        &[],
        ValueKind::Keyword(OverflowSpec::NAMES),
    ),
    key(
        "overflow_y",
        &[],
        &[],
        ValueKind::Keyword(OverflowSpec::NAMES),
    ),
    key("flex_grow", &[], &[], ValueKind::NonNegativeNumber),
    key("flex_shrink", &[], &[], ValueKind::NonNegativeNumber),
    key("opacity", &[], &[], ValueKind::Opacity),
    key("min_width", &[], &[], ValueKind::NonNegativePxOrAuto),
    key("min_height", &[], &[], ValueKind::NonNegativePxOrAuto),
    key("max_width", &[], &[], ValueKind::NonNegativePxOrAuto),
    key("max_height", &[], &[], ValueKind::NonNegativePxOrAuto),
    key("padding", &[], &[], ValueKind::NonNegativePx),
    key("padding_x", &[], &[], ValueKind::NonNegativePx),
    key("padding_y", &[], &[], ValueKind::NonNegativePx),
    key("padding_top", &[], &[], ValueKind::NonNegativePx),
    key("padding_right", &[], &[], ValueKind::NonNegativePx),
    key("padding_bottom", &[], &[], ValueKind::NonNegativePx),
    key("padding_left", &[], &[], ValueKind::NonNegativePx),
    key("margin", &[], &[], ValueKind::PxOrAuto),
    key("margin_x", &[], &[], ValueKind::PxOrAuto),
    key("margin_y", &[], &[], ValueKind::PxOrAuto),
    key("margin_top", &[], &[], ValueKind::PxOrAuto),
    key("margin_right", &[], &[], ValueKind::PxOrAuto),
    key("margin_bottom", &[], &[], ValueKind::PxOrAuto),
    key("margin_left", &[], &[], ValueKind::PxOrAuto),
    key("outline", &[], &[], ValueKind::Outline),
    key(
        "outline_style",
        &[],
        &[],
        ValueKind::Keyword(OutlineStyleSpec::NAMES),
    ),
    key("outline_width", &[], &[], ValueKind::NonNegativePx),
    key("outline_color", &[], &[], ValueKind::ColorOrAuto),
    key("outline_offset", &[], &[], ValueKind::Px),
    key(
        "appearance",
        &[],
        &["_webkit_appearance", "webkit_appearance"],
        ValueKind::Keyword(AppearanceSpec::NAMES),
    ),
    key("accent_color", &[], &[], ValueKind::ColorOrAuto),
];

/// The `snake_case` form of a style key. `key` may be `camelCase`, `kebab-case` or
/// `snake_case`, and a CSS or legacy name listed in [`STYLE_KEYS`] names its key.
/// A key that is already in `snake_case` comes back borrowed.
#[must_use]
pub fn style_key(key: &str) -> Cow<'_, str> {
    let snake = if key.bytes().any(|b| b.is_ascii_uppercase() || b == b'-') {
        let mut out = String::with_capacity(key.len() + 2);
        for c in key.chars() {
            match c {
                '-' => out.push('_'),
                c if c.is_ascii_uppercase() => {
                    out.push('_');
                    out.push(c.to_ascii_lowercase());
                }
                c => out.push(c),
            }
        }
        Cow::Owned(out)
    } else {
        Cow::Borrowed(key)
    };
    match STYLE_KEYS
        .iter()
        .find(|entry| entry.aliases.contains(&&*snake) || entry.legacy.contains(&&*snake))
    {
        Some(entry) => Cow::Borrowed(entry.key),
        None => snake,
    }
}

/// The style key that the CSS property `name` stands for, `None` for a name no CSS property has. A
/// name ignores ASCII case, is written with hyphens and, when vendor-prefixed, starts with one.
#[must_use]
pub fn css_style_key(name: &str) -> Option<&'static str> {
    if name.contains('_') {
        return None;
    }
    let snake = name.to_ascii_lowercase().replace('-', "_");
    STYLE_KEYS
        .iter()
        .find(|entry| {
            entry.key == snake
                || entry.aliases.contains(&snake.as_str())
                || (snake.starts_with('_') && entry.legacy.contains(&snake.as_str()))
        })
        .map(|entry| entry.key)
}

/// The CSS name of the style key `key`: its first CSS alias, or the key itself, in `kebab-case`.
#[must_use]
pub fn css_name(key: &str) -> String {
    let name = STYLE_KEYS
        .iter()
        .find(|entry| entry.key == key)
        .and_then(|entry| entry.aliases.first().copied())
        .unwrap_or(key);
    name.replace('_', "-")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::host_key("flex_direction")]
    #[case::css_name("color")]
    #[case::css_name_snake("font_size")]
    #[case::css_name_camel("backgroundColor")]
    fn style_key_borrows_a_key_that_needs_no_new_text(#[case] key: &str) {
        assert!(matches!(style_key(key), Cow::Borrowed(_)), "{key}");
    }

    #[rstest]
    #[case::camel("flexDirection", "flex_direction")]
    #[case::kebab("flex-direction", "flex_direction")]
    #[case::leading_capital("FlexDirection", "_flex_direction")]
    #[case::double_dash("--x", "__x")]
    #[case::dash_before_capital("flex-Direction", "flex__direction")]
    #[case::empty("", "")]
    #[case::multibyte_before_capital("é-Z", "é__z")]
    #[case::multibyte_only("幅", "幅")]
    #[case::css_color("color", "text_color")]
    #[case::css_background_color("backgroundColor", "background")]
    #[case::css_kebab("border-radius", "corner_radius")]
    #[case::css_snake("font_size", "text_size")]
    #[case::vendor_prefix("-webkit-x", "_webkit_x")]
    fn a_style_key_normalizes_to_snake_case_in_every_edge_case(
        #[case] key: &str,
        #[case] want: &str,
    ) {
        assert_eq!(style_key(key), want, "{key}");
    }

    #[test]
    fn a_css_name_reads_back_as_its_key() {
        for entry in STYLE_KEYS {
            assert_eq!(style_key(&css_name(entry.key)), entry.key, "{}", entry.key);
        }
    }

    #[rstest]
    #[case::alias_for_color("text_color", "color")]
    #[case::alias_for_radius("corner_radius", "border-radius")]
    #[case::first_alias("background", "background-color")]
    #[case::kebab_case("flex_direction", "flex-direction")]
    #[case::legacy_name_left_out("appearance", "appearance")]
    fn css_name_writes_the_css_spelling(#[case] key: &str, #[case] expected: &str) {
        assert_eq!(css_name(key), expected);
    }

    #[rstest]
    #[case::dashed("-webkit-appearance")]
    #[case::capital("WebkitAppearance")]
    #[case::camel("webkitAppearance")]
    fn a_legacy_name_names_its_key(#[case] name: &str) {
        assert_eq!(style_key(name), "appearance");
    }

    #[rstest]
    #[case::any_ascii_case("Flex-DIRECTION", Some("flex_direction"))]
    #[case::alias("color", Some("text_color"))]
    #[case::dashed_legacy_name("-webkit-appearance", Some("appearance"))]
    #[case::legacy_name_without_its_dash("webkit-appearance", None)]
    #[case::camel_legacy_name("webkitAppearance", None)]
    #[case::underscore("flex_direction", None)]
    #[case::unknown("foo", None)]
    fn a_css_name_names_the_key_of_its_property(#[case] name: &str, #[case] want: Option<&str>) {
        assert_eq!(css_style_key(name), want, "{name}");
    }

    #[rstest]
    #[case::visible("visible", Some(VisibilitySpec::Visible))]
    #[case::hidden_in_capitals("HIDDEN", Some(VisibilitySpec::Hidden))]
    #[case::collapse_in_mixed_case("Collapse", Some(VisibilitySpec::Collapse))]
    #[case::unknown("nope", None)]
    fn visibility_reads_its_three_names_in_any_ascii_case(
        #[case] name: &str,
        #[case] want: Option<VisibilitySpec>,
    ) {
        assert_eq!(VisibilitySpec::from_name(name), want);
    }

    #[test]
    fn every_listed_alias_maps_to_its_key() {
        for entry in STYLE_KEYS {
            for alias in entry.aliases {
                assert!(
                    STYLE_KEYS.iter().all(|k| k.key != *alias),
                    "{alias} is also a key"
                );
                assert_eq!(style_key(alias), entry.key, "{alias}");
            }
        }
    }
}
