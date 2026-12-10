// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::color::{as_color, rgb_text};
use super::number::non_negative_px;
use super::parse::ColorSpec;
use cssparser::{ParseError, Parser, Token};
use inca_node::tree::{AttributeValue, OutlineStyleSpec};

/// The outline of an element, resolved from the outline keys. Absent from
/// [`StyleSpec`](super::StyleSpec) when the style is `none`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutlineSpec {
    /// Never [`OutlineStyleSpec::None`].
    pub style: OutlineStyleSpec,
    /// Px `>= 0`. The `auto` style ignores it.
    pub width: f64,
    /// Px, negative allowed.
    pub offset: f64,
    /// `None` is `auto`, which draws as the text color.
    pub color: Option<ColorSpec>,
}

/// The width of an outline that sets none.
const INITIAL_OUTLINE_WIDTH: f64 = 3.0;

/// The parts of an `outline` value. An absent part takes its initial value.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(super) struct OutlineParts {
    width: Option<f64>,
    style: Option<OutlineStyleSpec>,
    color: Option<ColorSpec>,
}

impl OutlineParts {
    /// The canonical text: `width style color`, without the initial parts, or `none` when every
    /// part is initial.
    pub(super) fn css_text(self) -> String {
        let mut words = Vec::new();
        if let Some(width) = self.width.filter(|w| *w != INITIAL_OUTLINE_WIDTH) {
            words.push(format!(
                "{}px",
                inca_node::tree::shortest_number_text(width)
            ));
        }
        let style = match self.style {
            Some(OutlineStyleSpec::Auto) => Some("auto"),
            Some(OutlineStyleSpec::Solid) => Some("solid"),
            Some(OutlineStyleSpec::Dashed) => Some("dashed"),
            Some(OutlineStyleSpec::None) | None => None,
        };
        words.extend(style.map(str::to_owned));
        words.extend(self.color.map(rgb_text));
        if words.is_empty() {
            "none".to_owned()
        } else {
            words.join(" ")
        }
    }
}

/// Reads an `outline` value. A number is a width. A text holds one to three parts in any order,
/// at most one of each, and a function such as `rgb(1, 2, 3)` is one part.
pub(super) fn outline_parts_from(value: &AttributeValue) -> Option<OutlineParts> {
    let AttributeValue::String(text) = value else {
        return non_negative_px(value).map(|width| OutlineParts {
            width: Some(width),
            ..OutlineParts::default()
        });
    };
    let mut parser = Parser::new(text);
    let mut parts = OutlineParts::default();
    while !parser.is_exhausted() {
        let start = parser.position();
        if matches!(parser.next().ok()?, Token::Function(_)) {
            parser
                .parse_nested_block(|inner| {
                    while inner.next().is_ok() {}
                    Ok::<(), ParseError<()>>(())
                })
                .ok()?;
        }
        let part = AttributeValue::String(parser.slice_from(start).trim_ascii().to_owned());
        if let Some(width) = non_negative_px(&part) {
            parts.width.replace(width).is_none().then_some(())?;
        } else if let Some(style) = part.as_str().and_then(OutlineStyleSpec::from_name) {
            parts.style.replace(style).is_none().then_some(())?;
        } else {
            let color = as_color(&part)?;
            parts.color.replace(color).is_none().then_some(())?;
        }
    }
    (parts != OutlineParts::default()).then_some(parts)
}

/// The value of `outline-color`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum OutlineColor {
    Auto,
    Color(ColorSpec),
}

/// Reads `"auto"` or a color.
pub(super) fn outline_color_from(value: &AttributeValue) -> Option<OutlineColor> {
    match value {
        AttributeValue::String(s) if s.trim_ascii().eq_ignore_ascii_case("auto") => {
            Some(OutlineColor::Auto)
        }
        _ => as_color(value).map(OutlineColor::Color),
    }
}

/// The outline keys, resolved once every prop has been read.
#[derive(Default)]
pub(super) struct Outlines {
    /// `outline`.
    pub(super) all: Option<OutlineParts>,
    pub(super) style: Option<OutlineStyleSpec>,
    pub(super) width: Option<f64>,
    pub(super) color: Option<OutlineColor>,
    pub(super) offset: Option<f64>,
}

impl Outlines {
    /// A longhand beats the shorthand. No outline when the style is unset or `none`.
    pub(super) fn resolve(self) -> Option<OutlineSpec> {
        let all = self.all.unwrap_or_default();
        let style = self
            .style
            .or(all.style)
            .filter(|style| *style != OutlineStyleSpec::None)?;
        Some(OutlineSpec {
            style,
            width: self.width.or(all.width).unwrap_or(INITIAL_OUTLINE_WIDTH),
            offset: self.offset.unwrap_or(0.0),
            color: match self.color {
                Some(OutlineColor::Auto) => None,
                Some(OutlineColor::Color(color)) => Some(color),
                None => all.color,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::*;
    use rstest::rstest;

    fn outline_of(props: &[(&str, AttributeValue)]) -> Option<OutlineSpec> {
        style_of(props).outline
    }

    fn solid(width: f64, color: Option<ColorSpec>) -> OutlineSpec {
        OutlineSpec {
            style: OutlineStyleSpec::Solid,
            width,
            offset: 0.0,
            color,
        }
    }

    #[rstest]
    #[case::solid("solid", OutlineStyleSpec::Solid)]
    #[case::dashed("DASHED", OutlineStyleSpec::Dashed)]
    #[case::auto("auto", OutlineStyleSpec::Auto)]
    fn outline_style_reads_its_keywords(#[case] written: &str, #[case] want: OutlineStyleSpec) {
        let outline = outline_of(&[("outline_style", text(written))]).unwrap();

        assert_eq!(outline.style, want);
    }

    #[test]
    fn outline_longhands_read_width_color_and_offset() {
        let props = [
            ("outline_style", text("solid")),
            ("outline_width", text("2px")),
            ("outline_color", text("#ff0000")),
            ("outline_offset", num(-4.0)),
        ];

        assert_eq!(
            outline_of(&props),
            Some(OutlineSpec {
                style: OutlineStyleSpec::Solid,
                width: 2.0,
                offset: -4.0,
                color: Some(ColorSpec::opaque(0xff0000)),
            })
        );
    }

    #[test]
    fn outline_color_auto_is_no_color_and_the_initial_color() {
        let auto = [
            ("outline_style", text("solid")),
            ("outline_color", text("AUTO")),
        ];
        let initial = [("outline_style", text("solid"))];

        assert_eq!(outline_of(&auto), Some(solid(3.0, None)));
        assert_eq!(outline_of(&initial), Some(solid(3.0, None)));
    }

    #[rstest]
    #[case::none("outline_style", text("none"))]
    #[case::width_alone("outline_width", num(2.0))]
    #[case::offset_alone("outline_offset", num(2.0))]
    fn an_outline_with_no_visible_style_is_absent(
        #[case] key: &str,
        #[case] value: AttributeValue,
    ) {
        assert_eq!(outline_of(&[(key, value)]), None);
    }

    #[rstest]
    #[case::style_dotted("outline_style", text("dotted"), "unsupported value")]
    #[case::style_number("outline_style", num(1.0), "unsupported value")]
    #[case::width_negative("outline_width", num(-1.0), "unsupported value")]
    #[case::width_keyword("outline_width", text("thin"), "unsupported value")]
    #[case::offset_text("outline_offset", text("far"), "unsupported value")]
    #[case::offset_nan("outline_offset", num(f64::NAN), "unsupported value")]
    #[case::color_bad("outline_color", text("nope"), "invalid color")]
    #[case::color_negative("outline_color", num(-1.0), "invalid color")]
    #[case::shorthand_empty_parts("outline", text(" "), "unsupported value")]
    #[case::shorthand_bool("outline", AttributeValue::Bool(true), "unsupported value")]
    fn an_outline_key_with_a_wrong_shape_warns_and_drops(
        #[case] key: &str,
        #[case] value: AttributeValue,
        #[case] what: &str,
    ) {
        let (_, warnings) = style_and_warnings(&[(key, value)]);

        assert_eq!(warnings, [format!("ignoring {what} for style key `{key}`")]);
    }

    #[test]
    fn a_dropped_outline_value_leaves_the_initial_one() {
        let props = [
            ("outline_style", text("solid")),
            ("outline_width", num(-1.0)),
            ("outline_offset", text("far")),
            ("outline_color", text("nope")),
        ];

        assert_eq!(outline_of(&props), Some(solid(3.0, None)));
    }

    #[rstest]
    #[case::style_only("solid", Some(solid(3.0, None)))]
    #[case::style_and_width("dashed 5px", Some(OutlineSpec {
        style: OutlineStyleSpec::Dashed,
        width: 5.0,
        offset: 0.0,
        color: None,
    }))]
    #[case::color_style_width(
        "#00f solid 2px",
        Some(solid(2.0, Some(ColorSpec::opaque(0x0000ff))))
    )]
    #[case::function_color(
        "rgb(1, 2, 3) 2px solid",
        Some(solid(2.0, Some(ColorSpec::opaque(0x010203))))
    )]
    #[case::style_then_function_color(
        "solid rgb(1 2 3)",
        Some(solid(3.0, Some(ColorSpec::opaque(0x010203))))
    )]
    #[case::zero_width("0 solid", Some(solid(0.0, None)))]
    fn outline_reads_one_to_three_parts_in_any_order(
        #[case] written: &str,
        #[case] want: Option<OutlineSpec>,
    ) {
        assert_eq!(outline_of(&[("outline", text(written))]), want);
    }

    #[test]
    fn a_numeric_outline_is_a_width() {
        let props = [("outline", num(4.0)), ("outline_style", text("solid"))];

        assert_eq!(outline_of(&props), Some(solid(4.0, None)));
    }

    #[rstest]
    #[case::two_widths("2px 3px solid")]
    #[case::two_styles("solid dashed")]
    #[case::two_colors("#fff #000 solid")]
    #[case::unknown_part("solid wavy")]
    #[case::four_parts("1px solid #fff solid")]
    #[case::unsupported_style("dotted 2px")]
    #[case::negative_width("-1px solid")]
    fn an_outline_with_a_bad_part_warns_and_drops(#[case] written: &str) {
        let (style, warnings) = style_and_warnings(&[("outline", text(written))]);

        assert_eq!(style.outline, None);
        assert_eq!(
            warnings,
            ["ignoring unsupported value for style key `outline`"]
        );
    }

    #[rstest]
    #[case::before(&["outline", "outline_width"])]
    #[case::after(&["outline_width", "outline"])]
    fn an_outline_longhand_beats_the_shorthand_in_any_order_of_the_props(#[case] order: &[&str]) {
        let value = |key: &str| match key {
            "outline" => text("2px solid #00f"),
            _ => num(7.0),
        };
        let props: Vec<_> = order.iter().map(|key| (*key, value(key))).collect();

        assert_eq!(
            outline_of(&props),
            Some(solid(7.0, Some(ColorSpec::opaque(0x0000ff))))
        );
    }
}
