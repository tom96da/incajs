// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The drawing of a checkbox and a radio button.

use gpui::{
    App, BorderStyle, Bounds, Corners, Div, Edges, Element, ElementId, GlobalElementId, Hsla,
    InspectorElementId, LayoutId, PathBuilder, Pixels, Point, Position, Style, Styled, Window, div,
    point, px, quad, size, transparent_black,
};
use inca_style::spec::{CONTROL_PX, ColorSpec, ToggleKind, ToggleSpec};

use super::style::color_from_spec;

/// The accent of `accent-color: auto`, measured in Chromium 153.
const AUTO_ACCENT: ColorSpec = ColorSpec::opaque(0x00_75ff);
/// The border of an unchecked control, measured in Chromium 153.
const BORDER: ColorSpec = ColorSpec::opaque(0x76_7676);
/// The fill of an unchecked control and the light mark, measured in Chromium 153.
const WHITE: ColorSpec = ColorSpec::opaque(0xff_ffff);
/// The dark mark on a light accent, measured in Chromium 153.
const DARK_MARK: ColorSpec = ColorSpec::opaque(0x3b_3b3b);
/// The least contrast ratio of an accent with white that takes a white mark, measured in
/// Chromium 153.
const MARK_CONTRAST: f32 = 3.0;
/// The outermost 0.2 px of a disabled control, measured in Chromium 153.
const DISABLED_EDGE: ColorSpec = ColorSpec {
    rgb: 0x77_7777,
    alpha: 77,
};
/// The band and the checked fill of a disabled control, measured in Chromium 153.
const DISABLED_BAND: ColorSpec = ColorSpec {
    rgb: 0xc5_c5c5,
    alpha: 196,
};
/// The unchecked fill of a disabled control, measured in Chromium 153.
const DISABLED_FILL: ColorSpec = ColorSpec {
    rgb: 0xf5_f5f5,
    alpha: 173,
};
/// The check mark and the dash of a disabled control, measured in Chromium 153.
const DISABLED_MARK: ColorSpec = ColorSpec {
    rgb: 0xeb_ebeb,
    alpha: 232,
};

/// The in-flow child of a native control that gives its box the content size. It draws nothing.
pub(super) fn sizer() -> Div {
    div().w(px(CONTROL_PX)).h(px(CONTROL_PX))
}

/// One quad of a control.
#[derive(Debug, Clone, Copy, PartialEq)]
struct QuadLook {
    /// From the edge of the square.
    inset: f32,
    fill: Option<Hsla>,
    /// Width and color.
    border: Option<(f32, Hsla)>,
    radius: f32,
}

/// What a control draws over its quads.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mark {
    Check(Hsla),
    Dash(Hsla),
    Dot(Hsla),
}

/// The look of a control: its quads, bottom first, and its mark.
#[derive(Debug, PartialEq)]
struct Look {
    quads: Vec<QuadLook>,
    mark: Option<Mark>,
}

/// The accent a control draws with: `auto` as its blue, a translucent color blended onto white.
fn accent_of(accent: Option<ColorSpec>) -> ColorSpec {
    let ColorSpec { rgb, alpha } = accent.unwrap_or(AUTO_ACCENT);
    let alpha = u32::from(alpha);
    let blend = |shift: u32| {
        let channel = (rgb >> shift) & 0xff;
        ((channel * alpha + 255 * (255 - alpha) + 127) / 255) << shift
    };
    ColorSpec::opaque(blend(16) | blend(8) | blend(0))
}

/// The color of the mark and of the gap of a radio button on the opaque `accent`.
fn mark_color(accent: ColorSpec) -> ColorSpec {
    let linear = |shift: u32| {
        #[allow(clippy::cast_precision_loss)]
        let channel = ((accent.rgb >> shift) & 0xff) as f32 / 255.0;
        if channel <= 0.040_45 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0);
    if 1.05 / (luminance + 0.05) >= MARK_CONTRAST {
        WHITE
    } else {
        DARK_MARK
    }
}

/// The look of the control of `spec` in a square of `side` px.
fn look(spec: &ToggleSpec, side: f32) -> Look {
    let radio = spec.kind == ToggleKind::Radio;
    let filled = spec.indeterminate || spec.checked;
    // A corner radius beyond half of the side makes the arcs of two corners cross.
    let radius = match (radio, filled) {
        (true, _) => side / 2.0,
        (false, true) => 2.0,
        (false, false) => 2.5,
    }
    .clamp(0.0, (side / 2.0).max(0.0));
    let plain = |fill, border| QuadLook {
        inset: 0.0,
        fill,
        border,
        radius,
    };
    let mark = |color: ColorSpec| {
        let color = color_from_spec(color);
        if spec.indeterminate {
            Mark::Dash(color)
        } else {
            Mark::Check(color)
        }
    };
    if spec.disabled {
        let band = |inset: f32, width, color| QuadLook {
            inset,
            fill: None,
            border: Some((width, color_from_spec(color))),
            radius: (radius - inset).max(0.0),
        };
        let interior = if filled && !radio {
            DISABLED_BAND
        } else {
            DISABLED_FILL
        };
        return Look {
            quads: vec![
                band(0.0, 0.2, DISABLED_EDGE),
                band(0.2, 0.8, DISABLED_BAND),
                QuadLook {
                    inset: 1.0,
                    fill: Some(color_from_spec(interior)),
                    border: None,
                    radius: (radius - 1.0).max(0.0),
                },
            ],
            mark: filled.then(|| {
                if radio {
                    Mark::Dot(color_from_spec(DISABLED_BAND))
                } else {
                    mark(DISABLED_MARK)
                }
            }),
        };
    }
    if !filled {
        let border = (1.0, color_from_spec(BORDER));
        return Look {
            quads: vec![plain(Some(color_from_spec(WHITE)), Some(border))],
            mark: None,
        };
    }
    let accent = accent_of(spec.accent);
    let color = color_from_spec(accent);
    if radio {
        let gap = color_from_spec(mark_color(accent));
        Look {
            quads: vec![plain(Some(gap), Some((1.0, color)))],
            mark: Some(Mark::Dot(color)),
        }
    } else {
        Look {
            quads: vec![plain(Some(color), None)],
            mark: Some(mark(mark_color(accent))),
        }
    }
}

/// The centered square of the smaller side of `bounds`.
fn square(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let side = bounds.size.width.min(bounds.size.height);
    let origin = bounds.origin
        + point(
            (bounds.size.width - side) / 2.0,
            (bounds.size.height - side) / 2.0,
        );
    Bounds::new(origin, size(side, side))
}

/// The three points of the check mark in `square`.
fn check_points(square: Bounds<Pixels>) -> [Point<Pixels>; 3] {
    let side = square.size.width;
    [(0.2, 0.5), (0.4, 0.7), (0.8, 0.2)].map(|(x, y)| square.origin + point(side * x, side * y))
}

/// The stroke width of the check mark in `square`.
fn check_width(square: Bounds<Pixels>) -> Pixels {
    square.size.width * 0.16
}

/// The bar of the indeterminate dash in `square`.
fn dash(square: Bounds<Pixels>) -> Bounds<Pixels> {
    let unit = square.size.width / CONTROL_PX;
    Bounds::new(
        square.origin + point(unit * 2.5, unit * 5.5),
        size(unit * 8.0, unit * 2.0),
    )
}

/// The box of the dot of a radio button in `square`.
fn dot(square: Bounds<Pixels>) -> Bounds<Pixels> {
    let side = square.size.width;
    Bounds::new(
        square.origin + point(side * 0.2, side * 0.2),
        size(side * 0.6, side * 0.6),
    )
}

/// Fills `bounds` as a pill: the corner radius is half its height.
fn paint_round(window: &mut Window, bounds: Bounds<Pixels>, color: Hsla) {
    window.paint_quad(quad(
        bounds,
        Corners::all(bounds.size.height / 2.0),
        color,
        px(0.),
        transparent_black(),
        BorderStyle::Solid,
    ));
}

/// Draws the control of a checkbox or radio button over its container's box.
pub(super) struct ToggleElement {
    spec: ToggleSpec,
}

impl ToggleElement {
    pub(super) fn new(spec: ToggleSpec) -> Self {
        Self { spec }
    }
}

impl Element for ToggleElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        // Inset on all sides, since a percentage height does not resolve under an `auto` height.
        let style = Style {
            position: Position::Absolute,
            inset: Edges {
                top: px(0.).into(),
                right: px(0.).into(),
                bottom: px(0.).into(),
                left: px(0.).into(),
            },
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        _: &mut App,
    ) {
        let square = square(bounds);
        let look = look(&self.spec, f32::from(square.size.width));
        for part in look.quads {
            let (width, color) = part.border.unwrap_or((0.0, transparent_black()));
            window.paint_quad(quad(
                square.dilate(px(-part.inset)),
                Corners::all(px(part.radius)),
                part.fill.unwrap_or_else(transparent_black),
                px(width),
                color,
                BorderStyle::Solid,
            ));
        }
        match look.mark {
            Some(Mark::Check(color)) => {
                let [start, corner, end] = check_points(square);
                let mut path = PathBuilder::stroke(check_width(square));
                path.move_to(start);
                path.line_to(corner);
                path.line_to(end);
                // A square of no size gives no path.
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
            Some(Mark::Dash(color)) => paint_round(window, dash(square), color),
            Some(Mark::Dot(color)) => paint_round(window, dot(square), color),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::float_cmp)]

    use gpui::TestAppContext;
    use inca_node::tree::{NodeId, VirtualTree};
    use inca_style::set_style;
    use inca_test_macros::gpui_cases;
    use rstest::rstest;

    use super::*;
    use crate::tests::*;

    const CHECKBOX: ToggleSpec = ToggleSpec {
        kind: ToggleKind::Checkbox,
        checked: false,
        indeterminate: false,
        disabled: false,
        accent: None,
    };
    const RADIO: ToggleSpec = ToggleSpec {
        kind: ToggleKind::Radio,
        ..CHECKBOX
    };
    const CHECKED: ToggleSpec = ToggleSpec {
        checked: true,
        ..CHECKBOX
    };
    const MIXED: ToggleSpec = ToggleSpec {
        indeterminate: true,
        ..CHECKBOX
    };
    const YELLOW: ColorSpec = ColorSpec::opaque(0xff_ff00);

    fn hsla(color: ColorSpec) -> Hsla {
        color_from_spec(color)
    }

    fn solid(rgb: u32) -> Hsla {
        hsla(ColorSpec::opaque(rgb))
    }

    #[rstest]
    #[case::auto(None, 0x00_75ff)]
    #[case::half_red(Some(ColorSpec { rgb: 0xff_0000, alpha: 128 }), 0xff_7f7f)]
    #[case::transparent(Some(ColorSpec { rgb: 0, alpha: 0 }), 0xff_ffff)]
    fn the_accent_is_opaque(#[case] accent: Option<ColorSpec>, #[case] want: u32) {
        assert_eq!(accent_of(accent), ColorSpec::opaque(want));
    }

    #[rstest]
    #[case::auto(0x00_75ff, WHITE)]
    #[case::gray(0x80_8080, WHITE)]
    #[case::black(0x00_0000, WHITE)]
    #[case::at_the_threshold(0x94_9494, WHITE)]
    #[case::below_the_threshold(0x95_9595, DARK_MARK)]
    #[case::yellow(0xff_ff00, DARK_MARK)]
    #[case::pink(0xff_7f7f, DARK_MARK)]
    #[case::white(0xff_ffff, DARK_MARK)]
    fn the_mark_is_white_at_a_contrast_of_3(#[case] accent: u32, #[case] want: ColorSpec) {
        assert_eq!(mark_color(ColorSpec::opaque(accent)), want);
    }

    fn quad_of(fill: Option<u32>, border: Option<u32>, radius: f32) -> QuadLook {
        QuadLook {
            inset: 0.0,
            fill: fill.map(solid),
            border: border.map(|rgb| (1.0, solid(rgb))),
            radius,
        }
    }

    #[rstest]
    #[case::unchecked(CHECKBOX, quad_of(Some(0xff_ffff), Some(0x76_7676), 2.5), None)]
    #[case::checked(
        CHECKED,
        quad_of(Some(0x00_75ff), None, 2.0),
        Some(Mark::Check(solid(0xff_ffff)))
    )]
    #[case::indeterminate(
        MIXED,
        quad_of(Some(0x00_75ff), None, 2.0),
        Some(Mark::Dash(solid(0xff_ffff)))
    )]
    #[case::indeterminate_and_checked(
        ToggleSpec { checked: true, ..MIXED },
        quad_of(Some(0x00_75ff), None, 2.0),
        Some(Mark::Dash(solid(0xff_ffff)))
    )]
    #[case::unchecked_radio(RADIO, quad_of(Some(0xff_ffff), Some(0x76_7676), 6.5), None)]
    #[case::checked_radio(
        ToggleSpec { checked: true, ..RADIO },
        quad_of(Some(0xff_ffff), Some(0x00_75ff), 6.5),
        Some(Mark::Dot(solid(0x00_75ff)))
    )]
    #[case::unchecked_with_an_accent(
        ToggleSpec { accent: Some(YELLOW), ..CHECKBOX },
        quad_of(Some(0xff_ffff), Some(0x76_7676), 2.5),
        None
    )]
    #[case::indeterminate_on_a_light_accent(
        ToggleSpec { accent: Some(YELLOW), ..MIXED },
        quad_of(Some(0xff_ff00), None, 2.0),
        Some(Mark::Dash(solid(0x3b_3b3b)))
    )]
    #[case::checked_indeterminate_on_a_light_accent(
        ToggleSpec { checked: true, accent: Some(YELLOW), ..MIXED },
        quad_of(Some(0xff_ff00), None, 2.0),
        Some(Mark::Dash(solid(0x3b_3b3b)))
    )]
    #[case::indeterminate_on_gray(
        ToggleSpec { accent: Some(ColorSpec::opaque(0x80_8080)), ..MIXED },
        quad_of(Some(0x80_8080), None, 2.0),
        Some(Mark::Dash(solid(0xff_ffff)))
    )]
    #[case::checked_radio_on_a_light_accent(
        ToggleSpec { checked: true, accent: Some(YELLOW), ..RADIO },
        quad_of(Some(0x3b_3b3b), Some(0xff_ff00), 6.5),
        Some(Mark::Dot(solid(0xff_ff00)))
    )]
    fn an_enabled_control_looks_like_its_state(
        #[case] spec: ToggleSpec,
        #[case] quad: QuadLook,
        #[case] mark: Option<Mark>,
    ) {
        assert_eq!(
            look(&spec, 13.0),
            Look {
                quads: vec![quad],
                mark
            }
        );
    }

    #[rstest]
    #[case::unchecked(CHECKBOX, DISABLED_FILL, None, 2.5)]
    #[case::checked(CHECKED, DISABLED_BAND, Some(Mark::Check(hsla(DISABLED_MARK))), 2.0)]
    #[case::indeterminate(MIXED, DISABLED_BAND, Some(Mark::Dash(hsla(DISABLED_MARK))), 2.0)]
    #[case::unchecked_radio(RADIO, DISABLED_FILL, None, 6.5)]
    #[case::checked_radio(
        ToggleSpec { checked: true, ..RADIO },
        DISABLED_FILL,
        Some(Mark::Dot(hsla(DISABLED_BAND))),
        6.5
    )]
    fn a_disabled_control_is_gray_whatever_its_accent(
        #[case] spec: ToggleSpec,
        #[case] interior: ColorSpec,
        #[case] mark: Option<Mark>,
        #[case] radius: f32,
    ) {
        let spec = ToggleSpec {
            disabled: true,
            accent: Some(YELLOW),
            ..spec
        };
        let band = |inset, width, color, radius| QuadLook {
            inset,
            fill: None,
            border: Some((width, hsla(color))),
            radius,
        };

        assert_eq!(
            look(&spec, 13.0),
            Look {
                quads: vec![
                    band(0.0, 0.2, DISABLED_EDGE, radius),
                    band(0.2, 0.8, DISABLED_BAND, radius - 0.2),
                    QuadLook {
                        inset: 1.0,
                        fill: Some(hsla(interior)),
                        border: None,
                        radius: radius - 1.0,
                    },
                ],
                mark,
            }
        );
    }

    #[test]
    fn a_disabled_radio_button_under_two_pixels_has_no_negative_corner_radius() {
        let spec = ToggleSpec {
            disabled: true,
            ..RADIO
        };

        let radii: Vec<f32> = look(&spec, 1.0)
            .quads
            .iter()
            .map(|quad| quad.radius)
            .collect();

        assert!(radii.iter().all(|radius| *radius >= 0.0));
        assert_eq!(radii[2], 0.0);
    }

    #[rstest]
    #[case::unchecked(CHECKBOX, 2.5)]
    #[case::checked(CHECKED, 2.0)]
    fn the_corner_radius_of_a_checkbox_does_not_scale(
        #[case] spec: ToggleSpec,
        #[case] radius: f32,
    ) {
        assert_eq!(look(&spec, 26.0).quads[0].radius, radius);
    }

    #[rstest]
    #[case::under_the_radius(CHECKBOX, 1.0, 0.5)]
    #[case::at_the_radius(CHECKBOX, 5.0, 2.5)]
    #[case::no_size(CHECKBOX, 0.0, 0.0)]
    fn the_corner_radius_of_a_checkbox_is_at_most_half_its_side(
        #[case] spec: ToggleSpec,
        #[case] side: f32,
        #[case] radius: f32,
    ) {
        assert_eq!(look(&spec, side).quads[0].radius, radius);
    }

    #[test]
    fn no_quad_of_a_disabled_checkbox_has_a_corner_radius_beyond_half_its_side() {
        let spec = ToggleSpec {
            disabled: true,
            ..CHECKBOX
        };
        let side = 3.0;

        let beyond = look(&spec, side)
            .quads
            .iter()
            .filter(|quad| quad.radius > (side - 2.0 * quad.inset).max(0.0) / 2.0)
            .count();

        assert_eq!(beyond, 0);
    }

    /// `bounds` in hundredths of a pixel.
    fn hundredths(bounds: Bounds<Pixels>) -> [f32; 4] {
        [
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.width,
            bounds.size.height,
        ]
        .map(|length| (f32::from(length) * 100.0).round())
    }

    #[rstest]
    #[case::square((26., 26.), [0., 0., 2600., 2600.])]
    #[case::wide((40., 13.), [1350., 0., 1300., 1300.])]
    #[case::tall((13., 40.), [0., 1350., 1300., 1300.])]
    fn the_drawn_square_is_the_smaller_side_centered(
        #[case] (width, height): (f32, f32),
        #[case] want: [f32; 4],
    ) {
        assert_eq!(hundredths(square(rect(0., 0., width, height))), want);
    }

    #[rstest]
    #[case::at_13(13., [260., 650., 520., 910., 1040., 260.], 208.)]
    #[case::at_26(26., [520., 1300., 1040., 1820., 2080., 520.], 416.)]
    fn the_check_mark_scales_with_the_square(
        #[case] side: f32,
        #[case] points: [f32; 6],
        #[case] width: f32,
    ) {
        let square = rect(0., 0., side, side);
        let got: Vec<f32> = check_points(square)
            .iter()
            .flat_map(|at| [at.x, at.y])
            .map(|length| (f32::from(length) * 100.0).round())
            .collect();

        assert_eq!(got, points);
        assert_eq!((f32::from(check_width(square)) * 100.0).round(), width);
    }

    #[rstest]
    #[case::at_13(13., [260., 260., 780., 780.])]
    #[case::at_26(26., [520., 520., 1560., 1560.])]
    fn the_dot_scales_with_the_square(#[case] side: f32, #[case] want: [f32; 4]) {
        assert_eq!(hundredths(dot(rect(0., 0., side, side))), want);
    }

    #[rstest]
    #[case::at_13(13., [250., 550., 800., 200.])]
    #[case::at_26(26., [500., 1100., 1600., 400.])]
    fn the_dash_scales_with_the_square(#[case] side: f32, #[case] want: [f32; 4]) {
        assert_eq!(hundredths(dash(rect(0., 0., side, side))), want);
    }

    /// A tree whose root holds a box styled `parent_props` (node 1), which holds a checkbox styled
    /// `props` (node 2). The root takes the window's size, so the box keeps its own height.
    fn checkbox_tree(parent_props: &[(&str, &str)], props: &[(&str, &str)]) -> VirtualTree {
        let mut tree = VirtualTree::new();
        let root = tree.create_node("div").unwrap();
        let parent = tree.create_node("div").unwrap();
        tree.append_child(root, parent).unwrap();
        for (key, value) in parent_props {
            set_style(&mut tree, parent, *key, *value).unwrap();
        }
        let id = tree.create_node("input").unwrap();
        tree.set_attribute(id, "type", "checkbox").unwrap();
        tree.append_child(parent, id).unwrap();
        for (key, value) in props {
            set_style(&mut tree, id, *key, *value).unwrap();
        }
        tree
    }

    type Rects = Vec<(f32, f32, f32, f32)>;

    /// The box of the checkbox as `(x, y, width, height)`, and the quads painted.
    fn drawn(cx: &mut TestAppContext, tree: VirtualTree) -> ([f32; 4], Rects) {
        let mut scene = scene_of(cx, tree);
        let bounds = scene.probe.layouts.borrow()[&CHILD].bounds;
        let bounds = [
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.width,
            bounds.size.height,
        ]
        .map(f32::from);
        // `gpui` cuts a bordered quad into strips that share its bounds.
        let mut quads = scene.quads();
        quads.dedup();
        (bounds, quads)
    }

    const CHILD: NodeId = 2;

    const COLUMN: [(&str, &str); 3] = [
        ("width", "60px"),
        ("display", "flex"),
        ("flex_direction", "column"),
    ];

    #[gpui_cases]
    #[gpui::test]
    #[case::block(&[("width", "200px")], &[], [4., 3., 13., 13.])]
    #[case::block_without_minimum(&[("width", "200px")], &[("min_height", "0px")], [4., 3., 13., 13.])]
    #[case::stretching_column(&COLUMN, &[], [4., 3., 53., 13.])]
    #[case::grid(&[("width", "60px"), ("display", "grid")], &[], [4., 3., 53., 13.])]
    #[case::centering_column(
        &[("width", "60px"), ("display", "flex"), ("flex_direction", "column"), ("align_items", "center")],
        &[],
        [24., 3., 13., 13.]
    )]
    #[case::tall_grid(
        &[("width", "60px"), ("height", "126px"), ("display", "grid")],
        &[],
        [4., 3., 53., 120.]
    )]
    #[case::max_width(&[("width", "200px")], &[("max_width", "5px")], [4., 3., 5., 13.])]
    #[case::max_height(&[("width", "200px")], &[("max_height", "5px")], [4., 3., 13., 5.])]
    #[case::max_below_width(
        &[("width", "200px")],
        &[("width", "30px"), ("max_width", "8px")],
        [4., 3., 8., 13.]
    )]
    fn a_checkbox_takes_the_size_its_parent_gives_it(
        cx: &mut TestAppContext,
        root: &[(&str, &str)],
        props: &[(&str, &str)],
        want: [f32; 4],
    ) {
        assert_eq!(drawn(cx, checkbox_tree(root, props)).0, want);
    }

    #[gpui::test]
    fn a_stretched_checkbox_draws_a_centered_square(cx: &mut TestAppContext) {
        let root = [("width", "60px"), ("height", "126px"), ("display", "grid")];

        let (_, quads) = drawn(cx, checkbox_tree(&root, &[]));

        assert_eq!(quads, [(4., 36.5, 53., 53.)]);
    }

    /// A 60 px flex row of a checkbox styled `props` and a 200 x 144 box, which make the row
    /// shrink its items.
    fn row_tree(props: &[(&str, &str)]) -> VirtualTree {
        let mut tree = checkbox_tree(&[("width", "60px"), ("display", "flex")], props);
        boxed(&mut tree, Some(1), 200., 144.);
        tree
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::no_size(&[], (13., 138.))]
    #[case::larger_width(&[("width", "30px")], (13., 138.))]
    #[case::smaller_width(&[("width", "5px")], (5., 138.))]
    #[case::max_width(&[("max_width", "5px")], (5., 138.))]
    #[case::max_height(&[("max_height", "5px")], (13., 5.))]
    #[case::max_below_width(&[("width", "30px"), ("max_width", "8px")], (8., 138.))]
    fn a_flex_row_never_squeezes_a_checkbox(
        cx: &mut TestAppContext,
        props: &[(&str, &str)],
        want: (f32, f32),
    ) {
        let [_, _, width, height] = drawn(cx, row_tree(props)).0;

        assert_eq!((width, height), want);
    }

    #[gpui::test]
    fn an_author_minimum_of_0_lets_a_flex_row_squeeze_a_checkbox(cx: &mut TestAppContext) {
        let [_, _, width, _] = drawn(cx, row_tree(&[("min_width", "0px")])).0;

        assert!(width < 13., "{width}");
    }

    #[gpui::test]
    fn a_checkbox_stretched_by_a_row_draws_13_px(cx: &mut TestAppContext) {
        let (_, quads) = drawn(cx, row_tree(&[]));

        assert_eq!(quads, [(4., 65.5, 13., 13.)]);
    }

    #[gpui::test]
    fn a_plain_box_has_no_default_size(cx: &mut TestAppContext) {
        let tree = checkbox_tree(&[("width", "200px")], &[("appearance", "none")]);

        assert_eq!(drawn(cx, tree).0, [4., 3., 193., 0.]);
    }

    #[gpui::test]
    fn a_checkbox_is_not_a_text_control(cx: &mut TestAppContext) {
        let mut scene = scene_of(cx, checkbox_tree(&[("padding", "20px")], &[]));
        let handle = scene.cx.update(|_, cx| cx.focus_handle());
        *scene.probe.focus.borrow_mut() = Some((CHILD, handle.clone()));
        scene.cx.update(|window, cx| handle.focus(window, cx));
        scene.frame();

        scene.cx.simulate_input("a");

        assert_eq!(
            scene.probe.layouts.borrow()[&CHILD].bounds,
            rect(24., 23., 13., 13.)
        );
        assert!(scene.probe.layouts_of_text_controls.borrow().is_empty());
        assert!(scene.probe.requests.borrow().is_empty());
    }

    #[gpui::test]
    fn an_invisible_checkbox_keeps_its_box_and_paints_nothing(cx: &mut TestAppContext) {
        let tree = checkbox_tree(&[("width", "200px")], &[("visibility", "hidden")]);

        assert_eq!(drawn(cx, tree), ([4., 3., 13., 13.], Vec::new()));
    }
}
