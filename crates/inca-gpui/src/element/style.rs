// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui::{
    DefiniteLength, Display, Edges, Fill, FlexDirection, Hsla, Length, Overflow, Pixels, Size,
    StyleRefinement, px, rgba,
};

use inca_style::spec::{
    AlignSpec, ColorSpec, DisplaySpec, FlexDirectionSpec, LengthSpec, OverflowSpec, StyleSpec,
};

// f64 -> f32 for `gpui`'s `Pixels` type: real UI dimensions never carry
// enough precision or magnitude for this narrowing to matter.
#[allow(clippy::cast_possible_truncation)]
fn length_from_spec(spec: LengthSpec) -> Length {
    match spec {
        LengthSpec::Px(n) => px(n as f32).into(),
        LengthSpec::Auto => Length::Auto,
    }
}

fn display_from_spec(spec: DisplaySpec) -> Display {
    match spec {
        DisplaySpec::Flex => Display::Flex,
        DisplaySpec::Block => Display::Block,
        DisplaySpec::Grid => Display::Grid,
        DisplaySpec::None => Display::None,
    }
}

fn flex_direction_from_spec(spec: FlexDirectionSpec) -> FlexDirection {
    match spec {
        FlexDirectionSpec::Row => FlexDirection::Row,
        FlexDirectionSpec::Column => FlexDirection::Column,
        FlexDirectionSpec::RowReverse => FlexDirection::RowReverse,
        FlexDirectionSpec::ColumnReverse => FlexDirection::ColumnReverse,
    }
}

fn justify_from_spec(spec: AlignSpec) -> gpui::JustifyContent {
    match spec {
        AlignSpec::Start => gpui::JustifyContent::Start,
        AlignSpec::End => gpui::JustifyContent::End,
        AlignSpec::Center => gpui::JustifyContent::Center,
        AlignSpec::Stretch => gpui::JustifyContent::Stretch,
    }
}

fn align_from_spec(spec: AlignSpec) -> gpui::AlignItems {
    match spec {
        AlignSpec::Start => gpui::AlignItems::Start,
        AlignSpec::End => gpui::AlignItems::End,
        AlignSpec::Center => gpui::AlignItems::Center,
        AlignSpec::Stretch => gpui::AlignItems::Stretch,
    }
}

/// Maps a `Scroll` axis to `Hidden`. `gpui` then leaves the wheel step to the
/// caller and still keeps the tracked offset, its clamp and its maximum.
pub(super) fn clip_scroll_axes(style: &mut StyleRefinement) {
    for axis in [&mut style.overflow.x, &mut style.overflow.y] {
        if *axis == Some(Overflow::Scroll) {
            *axis = Some(Overflow::Hidden);
        }
    }
}

/// Adds `gutter` to the right and bottom padding of `style`, the padding `spec` sets (0 when it
/// sets none). A side with no gutter keeps its padding.
pub(super) fn reserve_gutter(style: &mut StyleRefinement, spec: &StyleSpec, gutter: Size<Pixels>) {
    let side = |padding: Option<f64>, gutter: Pixels| -> Option<DefiniteLength> {
        #[allow(clippy::cast_possible_truncation)]
        let padding = px(padding.unwrap_or(0.0) as f32);
        (gutter > Pixels::ZERO).then(|| (padding + gutter).into())
    };
    if let Some(right) = side(spec.padding.right, gutter.width) {
        style.padding.right = Some(right);
    }
    if let Some(bottom) = side(spec.padding.bottom, gutter.height) {
        style.padding.bottom = Some(bottom);
    }
}

/// The padding `spec` sets on each side (0 when it sets none) with the strips of `gutter` on
/// the right and the bottom, as [`reserve_gutter`] gives them.
#[allow(clippy::cast_possible_truncation)]
pub(super) fn padding_of(spec: &StyleSpec, gutter: Size<Pixels>) -> Edges<Pixels> {
    let side = |padding: Option<f64>| px(padding.unwrap_or(0.0) as f32);
    Edges {
        top: side(spec.padding.top),
        right: side(spec.padding.right) + gutter.width,
        bottom: side(spec.padding.bottom) + gutter.height,
        left: side(spec.padding.left),
    }
}

/// The largest content box that the maximum size of `spec` leaves inside `padding` and the
/// border, `None` on an axis without a maximum.
#[allow(clippy::cast_possible_truncation)]
pub(super) fn content_max_of(spec: &StyleSpec, padding: &Edges<Pixels>) -> Size<Option<Pixels>> {
    let border = px(spec.border_width.unwrap_or(0.0) as f32 * 2.0);
    let fit = |max: Option<LengthSpec>, inset: Pixels| match max {
        Some(LengthSpec::Px(n)) => Some((px(n as f32) - inset - border).max(Pixels::ZERO)),
        _ => None,
    };
    Size {
        width: fit(spec.max_width, padding.left + padding.right),
        height: fit(spec.max_height, padding.top + padding.bottom),
    }
}

fn overflow_from_spec(spec: OverflowSpec) -> Overflow {
    match spec {
        OverflowSpec::Visible => Overflow::Visible,
        OverflowSpec::Clip => Overflow::Clip,
        OverflowSpec::Hidden => Overflow::Hidden,
        OverflowSpec::Scroll | OverflowSpec::Auto => Overflow::Scroll,
    }
}

pub(super) fn color_from_spec(color: ColorSpec) -> Hsla {
    Hsla::from(rgba((color.rgb << 8) | u32::from(color.alpha)))
}

/// The accent of `accent-color: auto`, measured in Chromium 153.
const AUTO_ACCENT: ColorSpec = ColorSpec::opaque(0x00_75ff);
/// The least contrast ratio that keeps the light colors beside an accent, measured in
/// Chromium 153.
const MIN_CONTRAST: f32 = 3.0;

/// The accent a control draws with: `auto` as its blue, a translucent color blended onto white.
pub(super) fn accent_of(accent: Option<ColorSpec>) -> ColorSpec {
    let ColorSpec { rgb, alpha } = accent.unwrap_or(AUTO_ACCENT);
    let alpha = u32::from(alpha);
    let blend = |shift: u32| {
        let channel = (rgb >> shift) & 0xff;
        ((channel * alpha + 255 * (255 - alpha) + 127) / 255) << shift
    };
    ColorSpec::opaque(blend(16) | blend(8) | blend(0))
}

/// Whether the opaque `accent` on `under` has too little contrast, so a control takes its dark
/// colors beside it.
pub(super) fn lacks_contrast(accent: ColorSpec, under: ColorSpec) -> bool {
    let luminance = |color: ColorSpec| {
        let linear = |shift: u32| {
            #[allow(clippy::cast_precision_loss)]
            let channel = ((color.rgb >> shift) & 0xff) as f32 / 255.0;
            if channel <= 0.040_45 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
    };
    (luminance(under) + 0.05) / (luminance(accent) + 0.05) < MIN_CONTRAST
}

/// Sets `slot` from `value` when the spec carries one. An absent value leaves `slot` as it is.
fn overlay<S, T>(slot: &mut Option<T>, value: Option<S>, make: impl FnOnce(S) -> T) {
    if let Some(value) = value {
        *slot = Some(make(value));
    }
}

/// Applies a [`StyleSpec`] onto a real `gpui` [`StyleRefinement`], by direct
/// field assignment, which carries the arbitrary numbers a spec holds.
/// `gpui`'s named Tailwind-scale builder methods (`.gap_3()`, `.size_8()`)
/// cover fixed steps only. A field the spec leaves unset
/// keeps the value `style` already has. A box that is not `visible` gets no border color and,
/// unless it is the `root`, no background.
#[allow(clippy::cast_possible_truncation)]
pub(super) fn apply_style(
    style: &mut StyleRefinement,
    spec: &StyleSpec,
    visible: bool,
    root: bool,
) {
    overlay(&mut style.display, spec.display, display_from_spec);
    overlay(
        &mut style.flex_direction,
        spec.flex_direction,
        flex_direction_from_spec,
    );
    overlay(
        &mut style.justify_content,
        spec.justify_content,
        justify_from_spec,
    );
    overlay(&mut style.align_items, spec.align_items, align_from_spec);
    let gap = spec.gap.map(|n| px(n as f32));
    overlay(&mut style.gap.width, gap, Into::into);
    overlay(&mut style.gap.height, gap, Into::into);
    overlay(&mut style.size.width, spec.width, length_from_spec);
    overlay(&mut style.size.height, spec.height, length_from_spec);
    let border_width = spec.border_width.map(|n| px(n as f32));
    overlay(&mut style.border_widths.top, border_width, Into::into);
    overlay(&mut style.border_widths.right, border_width, Into::into);
    overlay(&mut style.border_widths.bottom, border_width, Into::into);
    overlay(&mut style.border_widths.left, border_width, Into::into);
    // The root paints the canvas, so it keeps its background while it is invisible.
    if visible || root {
        overlay(&mut style.background, spec.background, |color| {
            Fill::from(color_from_spec(color))
        });
    }
    if visible {
        overlay(&mut style.border_color, spec.border_color, color_from_spec);
    }
    let radius = spec.corner_radius.map(|n| px(n as f32));
    overlay(&mut style.corner_radii.top_left, radius, Into::into);
    overlay(&mut style.corner_radii.top_right, radius, Into::into);
    overlay(&mut style.corner_radii.bottom_right, radius, Into::into);
    overlay(&mut style.corner_radii.bottom_left, radius, Into::into);
    overlay(&mut style.text.color, spec.text_color, color_from_spec);
    overlay(&mut style.text.font_size, spec.text_size, |size| {
        px(size as f32).into()
    });
    overlay(&mut style.overflow.x, spec.overflow_x, overflow_from_spec);
    overlay(&mut style.overflow.y, spec.overflow_y, overflow_from_spec);
    let padding = |n: f64| px(n as f32).into();
    overlay(&mut style.padding.top, spec.padding.top, padding);
    overlay(&mut style.padding.right, spec.padding.right, padding);
    overlay(&mut style.padding.bottom, spec.padding.bottom, padding);
    overlay(&mut style.padding.left, spec.padding.left, padding);
    overlay(&mut style.margin.top, spec.margin.top, length_from_spec);
    overlay(&mut style.margin.right, spec.margin.right, length_from_spec);
    overlay(
        &mut style.margin.bottom,
        spec.margin.bottom,
        length_from_spec,
    );
    overlay(&mut style.margin.left, spec.margin.left, length_from_spec);
    overlay(&mut style.flex_grow, spec.flex_grow, |n| n as f32);
    overlay(&mut style.flex_shrink, spec.flex_shrink, |n| n as f32);
    overlay(&mut style.opacity, spec.opacity, |n| n as f32);
    overlay(&mut style.min_size.width, spec.min_width, length_from_spec);
    overlay(
        &mut style.min_size.height,
        spec.min_height,
        length_from_spec,
    );
    overlay(&mut style.max_size.width, spec.max_width, length_from_spec);
    overlay(
        &mut style.max_size.height,
        spec.max_height,
        length_from_spec,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use inca_node::AttributeValue;
    use rstest::rstest;

    #[rstest]
    #[case::auto(None, 0x00_75ff)]
    #[case::half_red(Some(ColorSpec { rgb: 0xff_0000, alpha: 128 }), 0xff_7f7f)]
    #[case::transparent(Some(ColorSpec { rgb: 0, alpha: 0 }), 0xff_ffff)]
    fn the_accent_is_opaque(#[case] accent: Option<ColorSpec>, #[case] want: u32) {
        assert_eq!(accent_of(accent), ColorSpec::opaque(want));
    }

    #[test]
    fn box_keys_reach_the_gpui_refinement() {
        let style = style_of(&[
            ("padding_right", num(1.0)),
            ("padding_bottom", num(2.0)),
            ("padding_left", num(3.0)),
            ("margin_top", num(-2.0)),
            ("margin_right", text("auto")),
            ("margin_bottom", num(4.0)),
            ("margin_left", num(-5.0)),
            ("flex_grow", num(2.0)),
            ("flex_shrink", num(0.5)),
            ("opacity", num(0.5)),
            ("min_width", num(10.0)),
            ("max_height", num(20.0)),
        ]);
        let mut refinement = StyleRefinement::default();
        apply_style(&mut refinement, &style, true, false);
        assert_eq!(refinement.padding.top, None);
        assert_eq!(refinement.padding.right, Some(px(1.).into()));
        assert_eq!(refinement.padding.bottom, Some(px(2.).into()));
        assert_eq!(refinement.padding.left, Some(px(3.).into()));
        assert_eq!(refinement.margin.top, Some(px(-2.).into()));
        assert_eq!(refinement.margin.right, Some(Length::Auto));
        assert_eq!(refinement.margin.bottom, Some(px(4.).into()));
        assert_eq!(refinement.margin.left, Some(px(-5.).into()));
        assert_eq!(refinement.flex_grow, Some(2.0));
        assert_eq!(refinement.flex_shrink, Some(0.5));
        assert_eq!(refinement.opacity, Some(0.5));
        assert_eq!(refinement.min_size.width, Some(px(10.).into()));
        assert_eq!(refinement.max_size.height, Some(px(20.).into()));
        assert_eq!(refinement.min_size.height, None);
    }

    fn refine(props: &[(&str, AttributeValue)]) -> StyleRefinement {
        let mut refinement = StyleRefinement::default();
        apply_style(&mut refinement, &style_of(props), true, false);
        refinement
    }

    #[rstest]
    #[case::start("start", gpui::JustifyContent::Start)]
    #[case::end("end", gpui::JustifyContent::End)]
    #[case::center("center", gpui::JustifyContent::Center)]
    #[case::stretch("stretch", gpui::JustifyContent::Stretch)]
    fn justify_content_reaches_the_gpui_refinement(
        #[case] keyword: &str,
        #[case] expected: gpui::JustifyContent,
    ) {
        let refinement = refine(&[("justify_content", text(keyword))]);

        assert_eq!(refinement.justify_content, Some(expected));
    }

    #[rstest]
    #[case::row("row", FlexDirection::Row)]
    #[case::column("column", FlexDirection::Column)]
    #[case::row_reverse("row-reverse", FlexDirection::RowReverse)]
    #[case::column_reverse("column-reverse", FlexDirection::ColumnReverse)]
    fn flex_direction_reaches_the_gpui_refinement(
        #[case] keyword: &str,
        #[case] expected: FlexDirection,
    ) {
        let refinement = refine(&[("flex_direction", text(keyword))]);

        assert_eq!(refinement.flex_direction, Some(expected));
    }

    #[test]
    fn a_gap_reaches_both_axes_of_the_gpui_refinement() {
        let refinement = refine(&[("gap", num(7.0))]);

        assert_eq!(refinement.gap.width, Some(px(7.).into()));
        assert_eq!(refinement.gap.height, Some(px(7.).into()));
    }

    #[test]
    fn a_size_reaches_the_gpui_refinement() {
        let refinement = refine(&[("width", num(120.0)), ("height", text("auto"))]);

        assert_eq!(refinement.size.width, Some(px(120.).into()));
        assert_eq!(refinement.size.height, Some(Length::Auto));
    }

    #[test]
    fn the_length_limit_reaches_the_gpui_refinement_exactly() {
        let refinement = refine(&[("width", text("1e999px"))]);

        assert_eq!(refinement.size.width, Some(px(33_554_428.).into()));
    }

    #[test]
    fn the_font_limit_reaches_the_gpui_refinement() {
        let refinement = refine(&[("text_size", text("1e999px"))]);

        assert_eq!(refinement.text.font_size, Some(px(2048.).into()));
    }

    #[test]
    fn the_flex_limit_reaches_the_gpui_refinement_finite() {
        let refinement = refine(&[("flex_grow", text("1e300"))]);

        assert_eq!(refinement.flex_grow, Some(1e18_f32));
    }

    #[test]
    fn a_percentage_opacity_reaches_the_gpui_refinement() {
        let refinement = refine(&[("opacity", text("50%"))]);

        assert_eq!(refinement.opacity, Some(0.5));
    }

    #[test]
    fn color_keys_reach_the_gpui_refinement() {
        let mut style = StyleRefinement::default();
        apply_style(
            &mut style,
            &style_of(&[
                ("background", text("#33669980")),
                ("border_color", num(f64::from(0x0033_6699))),
                ("text_color", text("rgb(51 102 153 / 50%)")),
            ]),
            true,
            false,
        );

        assert_eq!(
            style.background,
            Some(gpui::Fill::from(gpui::Hsla::from(gpui::rgba(0x3366_9980))))
        );
        assert_eq!(style.border_color, Some(gpui::rgba(0x3366_99ff).into()));
        assert_eq!(style.text.color, Some(gpui::rgba(0x3366_9980).into()));
    }

    #[test]
    fn clip_overflow_reaches_the_gpui_refinement_as_clip() {
        let mut refinement = StyleRefinement::default();
        apply_style(
            &mut refinement,
            &style_of(&[("overflow", text("clip"))]),
            true,
            false,
        );
        assert_eq!(refinement.overflow.x, Some(gpui::Overflow::Clip));
        assert_eq!(refinement.overflow.y, Some(gpui::Overflow::Clip));
    }

    #[test]
    fn applying_a_style_keeps_the_values_the_spec_leaves_unset() {
        let mut style = StyleRefinement::default();
        apply_style(
            &mut style,
            &style_of(&[("display", "flex".into()), ("width", num(120.0))]),
            true,
            false,
        );
        apply_style(&mut style, &style_of(&[("height", num(40.0))]), true, false);

        assert_eq!(style.display, Some(gpui::Display::Flex));
        assert_eq!(style.size.width, Some(Length::from(px(120.0))));
        assert_eq!(style.size.height, Some(Length::from(px(40.0))));
    }

    #[test]
    fn a_gutter_adds_to_the_padding_of_its_side() {
        let spec = style_of(&[("padding_right", num(3.0)), ("padding_bottom", num(2.0))]);
        let mut refinement = StyleRefinement::default();
        reserve_gutter(&mut refinement, &spec, gpui::size(px(15.), px(0.)));
        assert_eq!(refinement.padding.right, Some(px(18.).into()));
        assert_eq!(refinement.padding.bottom, None);
    }

    #[test]
    fn a_gutter_becomes_the_padding_of_a_side_with_none() {
        let mut refinement = StyleRefinement::default();
        reserve_gutter(&mut refinement, &style_of(&[]), gpui::size(px(0.), px(15.)));
        assert_eq!(refinement.padding.bottom, Some(px(15.).into()));
    }
}
