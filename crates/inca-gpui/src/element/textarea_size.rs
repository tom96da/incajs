// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The intrinsic size of a `textarea` node from its `rows` and `cols`.

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Length, Pixels,
    Size, Style, Window, px,
};

use crate::scrollbar::GUTTER_PX;

/// The in-flow child of a `textarea` container that gives its box the size of `cols` columns and
/// `rows` rows. It draws nothing.
pub(super) struct TextAreaSizer {
    cols: u32,
    rows: u32,
    width_set: bool,
    height_set: bool,
    reserved_width: Pixels,
    max: Size<Option<Pixels>>,
}

impl TextAreaSizer {
    /// A sizer for `(cols, rows)`. An axis that `:style` sets (`width_set`, `height_set`) takes
    /// no size from it. `reserved_width` is the strip of a classic vertical bar that the
    /// container already reserves. `max` is the largest content box the container allows.
    pub(super) fn new(
        (cols, rows): (u32, u32),
        width_set: bool,
        height_set: bool,
        reserved_width: Pixels,
        max: Size<Option<Pixels>>,
    ) -> Self {
        Self {
            cols,
            rows,
            width_set,
            height_set,
            reserved_width,
            max,
        }
    }
}

/// The width of the content box of `cols` columns of `advance` px each: whole columns of the
/// advance rounded up when its fraction is above .5, plus the width of a scrollbar, less the
/// strip `reserved` that a bar already takes.
#[must_use]
fn intrinsic_width(cols: u32, advance: f32, reserved: f32) -> f32 {
    let step = if advance.fract() > 0.5 {
        advance.ceil()
    } else {
        advance
    };
    #[allow(clippy::cast_precision_loss)]
    let columns = (cols as f32 * step).ceil();
    columns + GUTTER_PX - reserved
}

impl Element for TextAreaSizer {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let system = window.text_system();
        let advance = system
            .ch_advance(system.resolve_font(&text_style.font()), font_size)
            .map_or(0.0, f32::from);
        let width = if self.width_set {
            0.0
        } else {
            intrinsic_width(self.cols, advance, f32::from(self.reserved_width))
        };
        #[allow(clippy::cast_precision_loss)]
        let height = if self.height_set {
            Pixels::ZERO
        } else {
            window.line_height() * self.rows as f32
        };
        let style = Style {
            size: Size {
                width: px(width).into(),
                height: height.into(),
            },
            // A percentage of the container does not resolve under a block parent.
            max_size: Size {
                width: self.max.width.map_or(Length::Auto, Into::into),
                height: self.max.height.map_or(Length::Auto, Into::into),
            },
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::unwrap_used)]

    use super::*;
    use crate::Scrollbars;
    use crate::tests::*;
    use gpui::TestAppContext;
    use inca_node::tree::AttributeValue;
    use inca_test_macros::gpui_cases;
    use rstest::rstest;

    /// The `(width, height)` of a `textarea` with `attributes` and the style `props` that a frame
    /// in `mode` drew.
    fn box_of(
        cx: &mut TestAppContext,
        mode: Scrollbars,
        props: &[(&str, AttributeValue)],
        attributes: &[(&str, &str)],
    ) -> (f32, f32) {
        let mut tree = textarea_tree(props);
        for (name, value) in attributes {
            tree.set_attribute(TEXTAREA, *name, *value).unwrap();
        }
        let scene = BarScene::new(cx, mode, tree);
        let size = scene.probe.layouts.borrow()[&TEXTAREA].bounds.size;
        (f32::from(size.width), f32::from(size.height))
    }

    #[gpui::test]
    fn a_textarea_without_a_style_size_takes_20_columns_and_2_rows(cx: &mut TestAppContext) {
        let got = box_of(cx, Scrollbars::Overlay, &[], &[]);
        assert_eq!(got, (135., 32.));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::rows("rows", "5", (135., 80.))]
    #[case::cols("cols", "40", (255., 32.))]
    #[case::zero_rows("rows", "0", (135., 32.))]
    fn a_textarea_takes_its_size_from_the_attribute(
        cx: &mut TestAppContext,
        name: &str,
        value: &str,
        want: (f32, f32),
    ) {
        assert_eq!(box_of(cx, Scrollbars::Overlay, &[], &[(name, value)]), want);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::width("width", 100.0, (100., 32.))]
    #[case::height("height", 50.0, (135., 50.))]
    fn a_style_size_wins_over_the_attribute_on_its_axis(
        cx: &mut TestAppContext,
        key: &str,
        px_value: f64,
        want: (f32, f32),
    ) {
        let got = box_of(cx, Scrollbars::Overlay, &[(key, num(px_value))], &[]);
        assert_eq!(got, want);
    }

    #[gpui::test]
    fn a_style_size_on_both_axes_adds_no_scroll_range(cx: &mut TestAppContext) {
        let props = [("width", num(100.0)), ("height", num(50.0))];
        let scene = BarScene::new(cx, Scrollbars::Overlay, textarea_tree(&props));
        let range = scene.handle(TEXTAREA).max_offset();
        let size = scene.probe.layouts.borrow()[&TEXTAREA].bounds.size;
        assert_eq!(
            (range.x, range.y, size.width, size.height),
            (px(0.), px(0.), px(100.), px(50.))
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::max_height_in_flex(&[("max_height", num(16.0))], true, Scrollbars::Overlay, (135., 16.))]
    #[case::max_width_in_flex(&[("max_width", num(50.0))], true, Scrollbars::Overlay, (50., 32.))]
    #[case::max_height_in_block(&[("max_height", num(16.0))], false, Scrollbars::Overlay, (800., 16.))]
    #[case::max_width_in_block(&[("max_width", num(50.0))], false, Scrollbars::Overlay, (50., 32.))]
    #[case::padding_inside_the_height(
        &[("max_height", num(24.0)), ("padding", num(4.0))], true, Scrollbars::Overlay, (143., 24.)
    )]
    #[case::padding_inside_the_width(
        &[("max_width", num(50.0)), ("padding", num(4.0))], true, Scrollbars::Overlay, (50., 40.)
    )]
    #[case::border_inside_the_height(
        &[("max_height", num(20.0)), ("border_width", num(2.0))], true, Scrollbars::Overlay,
        (139., 20.)
    )]
    #[case::bar_gutter_inside_the_width(
        &[("max_width", num(60.0)), ("overflow_y", text("scroll"))], true, Scrollbars::Classic,
        (60., 32.)
    )]
    #[case::padding_beyond_the_maximum_leaves_no_content(
        &[("max_width", num(10.0)), ("padding", num(8.0))], true, Scrollbars::Overlay, (16., 48.)
    )]
    fn a_maximum_that_shrinks_the_box_adds_no_scroll_range(
        cx: &mut TestAppContext,
        props: &[(&str, AttributeValue)],
        flex: bool,
        mode: Scrollbars,
        want: (f32, f32),
    ) {
        let tree = textarea_tree_under(flex, props);
        let scene = BarScene::new(cx, mode, tree);
        let range = scene.handle(TEXTAREA).max_offset();
        let size = scene.probe.layouts.borrow()[&TEXTAREA].bounds.size;
        assert_eq!(
            (
                f32::from(size.width),
                f32::from(size.height),
                range.x,
                range.y
            ),
            (want.0, want.1, px(0.), px(0.))
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::overlay_bars(Scrollbars::Overlay, "auto")]
    #[case::classic_bars_on_auto(Scrollbars::Classic, "auto")]
    #[case::classic_bars_on_scroll(Scrollbars::Classic, "scroll")]
    fn a_textarea_is_20_columns_and_a_bar_wide_whatever_the_bar_reserves(
        cx: &mut TestAppContext,
        mode: Scrollbars,
        overflow: &str,
    ) {
        let got = box_of(cx, mode, &[("overflow_y", text(overflow))], &[]);
        assert_eq!(got.0, 135.);
    }

    #[rstest]
    #[case::whole_advance(20, 8.0, 0.0, 175.0)]
    #[case::fraction_above_half_rounds_the_advance_up(20, 9.640_625, 0.0, 215.0)]
    #[case::fraction_above_half_at_10_columns(10, 7.828_125, 0.0, 95.0)]
    #[case::fraction_below_half_rounds_the_product_up(20, 15.0 * 1233.0 / 2048.0, 0.0, 196.0)]
    #[case::fraction_below_half_at_19_px(20, 19.0 * 1233.0 / 2048.0, 0.0, 244.0)]
    #[case::just_below_the_threshold(20, 20.75 * 1233.0 / 2048.0, 0.0, 265.0)]
    #[case::just_above_the_threshold(20, 25.75 * 1233.0 / 2048.0, 0.0, 335.0)]
    #[case::exactly_a_half(20, 12.5, 0.0, 265.0)]
    #[case::less_the_reserved_strip(20, 8.0, 15.0, 160.0)]
    fn intrinsic_width_gives_the_box_width_of_the_columns(
        #[case] cols: u32,
        #[case] advance: f32,
        #[case] reserved: f32,
        #[case] want: f32,
    ) {
        assert_eq!(intrinsic_width(cols, advance, reserved), want);
    }
}
