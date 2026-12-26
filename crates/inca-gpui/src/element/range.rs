// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The drawing of a range slider.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, BorderStyle, Bounds, Corners, DispatchPhase, Div, Edges, Element, ElementId,
    GlobalElementId, InspectorElementId, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    Pixels, Point, Position, Style, Styled, Window, div, point, px, quad, size, transparent_black,
};
use inca_node::tree::NodeId;
use inca_style::spec::{
    ColorSpec, RANGE_HEIGHT_PX, RANGE_WIDTH_PX, RangePointer, RangeSpec, THUMB_SLOT_PX,
};

use super::style::{accent_of, color_from_spec, lacks_contrast};
use crate::pointer::primary_press_canceled;

/// The hover accent of `accent-color: auto`, measured in Chromium 153.
const AUTO_HOVER_ACCENT: ColorSpec = ColorSpec::opaque(0x00_5cc8);
/// The pressed accent of `accent-color: auto`, measured in Chromium 153.
const AUTO_PRESSED_ACCENT: ColorSpec = ColorSpec::opaque(0x37_93ff);
/// How far the hover and pressed accents move the HSL lightness, measured in Chromium 153.
const LIGHTNESS_STEP: f32 = 28.0 / 255.0;
/// The gray that an accent has to contrast with for the light colors, the unfilled part of the
/// track at rest.
const LIGHT_TRACK: u32 = 239;
/// The diameter of the thumb.
const THUMB_PX: f32 = 14.0;
/// The height of the track.
const TRACK_PX: f32 = 8.0;

/// The in-flow child of a range that gives its box the content size. It draws nothing.
pub(super) fn sizer() -> Div {
    div().w(px(RANGE_WIDTH_PX)).h(px(RANGE_HEIGHT_PX))
}

/// `accent` blended, with its HSL lightness moved by `step`, hue and saturation kept.
fn shifted(accent: Option<ColorSpec>, step: f32) -> ColorSpec {
    let rgb = accent_of(accent).rgb;
    let [red, green, blue] = [16, 8, 0].map(|shift| {
        #[allow(clippy::cast_precision_loss)]
        let channel = ((rgb >> shift) & 0xff) as f32 / 255.0;
        channel
    });
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let lightness = f32::midpoint(max, min);
    let chroma = max - min;
    let saturation = if chroma > 0.0 {
        chroma / (1.0 - (2.0 * lightness - 1.0).abs())
    } else {
        0.0
    };
    let moved = (lightness + step).clamp(0.0, 1.0);
    let new_chroma = (1.0 - (2.0 * moved - 1.0).abs()) * saturation;
    let channel = |old: f32| {
        let within = if chroma > 0.0 {
            (old - min) / chroma
        } else {
            0.5
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let byte = ((moved + (within - 0.5) * new_chroma).clamp(0.0, 1.0) * 255.0).round() as u32;
        byte
    };
    ColorSpec::opaque(channel(red) << 16 | channel(green) << 8 | channel(blue))
}

/// The accent of a hovered range, which is darker, or lighter beside the dark colors.
fn hover_accent(accent: Option<ColorSpec>, dark: bool) -> ColorSpec {
    match accent {
        None => AUTO_HOVER_ACCENT,
        Some(_) => shifted(
            accent,
            if dark {
                LIGHTNESS_STEP
            } else {
                -LIGHTNESS_STEP
            },
        ),
    }
}

/// The accent of a pressed range, whose lightness moves the other way from [`hover_accent`].
fn pressed_accent(accent: Option<ColorSpec>, dark: bool) -> ColorSpec {
    match accent {
        None => AUTO_PRESSED_ACCENT,
        Some(_) => shifted(
            accent,
            if dark {
                -LIGHTNESS_STEP
            } else {
                LIGHTNESS_STEP
            },
        ),
    }
}

/// Where the press that a range is drawn pressed by fell, and with which button.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Press {
    /// On the thumb.
    Thumb,
    /// On the track, with the primary button.
    Track,
    /// On the track, with the middle button or a canceled primary press, which leave the thumb.
    #[default]
    MiddleTrack,
}

/// The colors of one part of the track.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Part {
    fill: ColorSpec,
    border: ColorSpec,
}

/// The colors of a range.
#[derive(Debug, PartialEq)]
struct Look {
    /// The unfilled and the filled part, `None` when no track is drawn.
    track: Option<[Part; 2]>,
    thumb: ColorSpec,
}

fn gray(level: u32) -> ColorSpec {
    ColorSpec::opaque(level * 0x01_0101)
}

/// Half of each channel of `a` and `b`, truncated.
fn half(a: ColorSpec, b: ColorSpec) -> ColorSpec {
    let channel =
        |shift: u32| u32::midpoint((a.rgb >> shift) & 0xff, (b.rgb >> shift) & 0xff) << shift;
    ColorSpec::opaque(channel(16) | channel(8) | channel(0))
}

/// The look of the range of `spec`, with the pointer inside the circle of the thumb or not
/// (`over_thumb`), and `press` where the press fell.
fn look(spec: &RangeSpec, over_thumb: bool, press: Press) -> Look {
    let track = |unfilled: Part, filled: Part| spec.track.then_some([unfilled, filled]);
    let part = |fill, border| Part { fill, border };
    if spec.disabled {
        return Look {
            track: track(part(gray(250), gray(210)), part(gray(203), gray(177))),
            thumb: gray(203),
        };
    }
    let accent = accent_of(spec.accent);
    let dark = lacks_contrast(accent, gray(LIGHT_TRACK));
    // The filled part, the thumb, the gray mixed into the filled border, the unfilled part and its
    // border, and both borders of the dark colors.
    let (fill, thumb, mix, unfilled, unfilled_border, dark_border) = match spec.pointer {
        RangePointer::Pressing { hovered } => {
            let pressed = pressed_accent(spec.accent, dark);
            let thumb = match press {
                Press::Thumb => pressed,
                Press::Track if hovered => hover_accent(spec.accent, dark),
                Press::MiddleTrack if hovered && over_thumb => hover_accent(spec.accent, dark),
                Press::Track | Press::MiddleTrack => accent,
            };
            (pressed, thumb, 142, 245, 193, 110)
        }
        RangePointer::Hovering => {
            let hover = hover_accent(spec.accent, dark);
            let thumb = if over_thumb { hover } else { accent };
            (hover, thumb, 80, 229, 154, 172)
        }
        RangePointer::Away => (accent, accent, 118, LIGHT_TRACK, 178, 133),
    };
    let (unfilled, border) = if dark {
        (part(gray(59), gray(dark_border)), gray(dark_border))
    } else {
        (
            part(gray(unfilled), gray(unfilled_border)),
            half(fill, gray(mix)),
        )
    };
    Look {
        track: track(unfilled, part(fill, border)),
        thumb,
    }
}

/// The boxes of a range drawn in `content`.
#[derive(Debug, PartialEq)]
struct Geometry {
    track: Bounds<Pixels>,
    /// From the minimum end of the track to the center of the thumb.
    filled: Bounds<Pixels>,
    thumb: Bounds<Pixels>,
}

fn geometry(content: Bounds<Pixels>, position: f32, rtl: bool) -> Geometry {
    let travel = (content.size.width - px(THUMB_SLOT_PX)).max(Pixels::ZERO);
    let along = px(THUMB_SLOT_PX / 2.0) + travel * position;
    let x = if rtl {
        content.right() - along
    } else {
        content.left() + along
    };
    let y = content.center().y;
    let track = Bounds::new(
        point(content.left() + px(1.0), y - px(TRACK_PX / 2.0)),
        size(
            (content.size.width - px(2.0)).max(Pixels::ZERO),
            px(TRACK_PX),
        ),
    );
    let (from, to) = if rtl {
        (x, track.right())
    } else {
        (track.left(), x)
    };
    Geometry {
        track,
        filled: Bounds::new(
            point(from, track.top()),
            size((to - from).max(Pixels::ZERO), px(TRACK_PX)),
        ),
        thumb: Bounds::new(
            point(x - px(THUMB_PX / 2.0), y - px(THUMB_PX / 2.0)),
            size(px(THUMB_PX), px(THUMB_PX)),
        ),
    }
}

/// Whether `at` is inside the circle that fills `thumb`.
fn in_circle(thumb: Bounds<Pixels>, at: Point<Pixels>) -> bool {
    let from = at - thumb.center();
    f32::from(from.x).hypot(f32::from(from.y)) <= THUMB_PX / 2.0
}

fn paint_part(window: &mut Window, bounds: Bounds<Pixels>, corners: Corners<Pixels>, part: Part) {
    window.paint_quad(quad(
        bounds,
        corners,
        color_from_spec(part.fill),
        px(1.0),
        color_from_spec(part.border),
        BorderStyle::Solid,
    ));
}

/// Draws the slider of a range over its container's box.
pub(super) struct RangeElement {
    id: NodeId,
    spec: RangeSpec,
    padding: Edges<Pixels>,
}

impl RangeElement {
    pub(super) fn new(id: NodeId, spec: RangeSpec, padding: Edges<Pixels>) -> Self {
        Self { id, spec, padding }
    }
}

impl Element for RangeElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::Integer(u64::from(self.id)))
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
                top: self.padding.top.into(),
                right: self.padding.right.into(),
                bottom: self.padding.bottom.into(),
                left: self.padding.left.into(),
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
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let press = id.map_or_else(Rc::default, |id| {
            window.with_element_state(id, |state: Option<Rc<Cell<Press>>>, _| {
                let state = state.unwrap_or_default();
                (Rc::clone(&state), state)
            })
        });
        let boxes = geometry(bounds, self.spec.position, self.spec.rtl);
        let thumb = boxes.thumb;
        let over_thumb = in_circle(thumb, window.mouse_position());
        let fell = match press.get() {
            Press::Track if primary_press_canceled(cx) => Press::MiddleTrack,
            fell => fell,
        };
        let look = look(&self.spec, over_thumb, fell);
        if let Some([unfilled, filled]) = look.track {
            let round = px(TRACK_PX / 2.0);
            let (left, right) = if self.spec.rtl {
                (px(0.0), round)
            } else {
                (round, px(0.0))
            };
            paint_part(window, boxes.track, Corners::all(round), unfilled);
            let corners = Corners {
                top_left: left,
                top_right: right,
                bottom_right: right,
                bottom_left: left,
            };
            paint_part(window, boxes.filled, corners, filled);
        }
        window.paint_quad(quad(
            thumb,
            Corners::all(px(THUMB_PX / 2.0)),
            color_from_spec(look.thumb),
            px(0.0),
            transparent_black(),
            BorderStyle::Solid,
        ));

        // The edge of the thumb is no change of the pointer state that the window redraws for.
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, _| {
            if phase == DispatchPhase::Capture && in_circle(thumb, event.position) != over_thumb {
                window.refresh();
            }
        });
        // A second button leaves the record of the press that is held.
        let pressing = matches!(self.spec.pointer, RangePointer::Pressing { .. });
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, _| {
            if phase != DispatchPhase::Capture || pressing {
                return;
            }
            let on_track = match event.button {
                MouseButton::Left => Press::Track,
                MouseButton::Middle => Press::MiddleTrack,
                _ => return,
            };
            let next = if in_circle(thumb, event.position) {
                Press::Thumb
            } else {
                on_track
            };
            if press.replace(next) != next {
                window.refresh();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::{Modifiers, TestAppContext};
    use inca_node::tree::VirtualTree;
    use inca_style::{set_style, set_style_text};
    use inca_test_macros::gpui_cases;
    use rstest::rstest;

    use super::*;
    use crate::tests::*;

    const RANGE: RangeSpec = RangeSpec {
        position: 0.5,
        disabled: false,
        accent: None,
        rtl: false,
        track: true,
        pointer: RangePointer::Away,
    };
    const HOVERED: RangeSpec = RangeSpec {
        pointer: RangePointer::Hovering,
        ..RANGE
    };
    const PRESSED: RangeSpec = RangeSpec {
        pointer: RangePointer::Pressing { hovered: true },
        ..RANGE
    };

    const RED: Option<ColorSpec> = Some(ColorSpec::opaque(0xff_0000));
    const YELLOW: Option<ColorSpec> = Some(ColorSpec::opaque(0xff_ff00));
    const HALF_RED: Option<ColorSpec> = Some(ColorSpec {
        rgb: 0xff_0000,
        alpha: 128,
    });
    const HALF_BLUE: Option<ColorSpec> = Some(ColorSpec {
        rgb: 0x00_00ff,
        alpha: 128,
    });

    /// A look as `(unfilled, unfilled border, filled, filled border, thumb)`.
    fn colors(spec: RangeSpec, over_thumb: bool, press: Press) -> [u32; 5] {
        let look = look(&spec, over_thumb, press);
        let [unfilled, filled] = look.track.unwrap();
        [
            unfilled.fill,
            unfilled.border,
            filled.fill,
            filled.border,
            look.thumb,
        ]
        .map(|color| color.rgb)
    }

    #[rstest]
    #[case::auto(None, [0xef_efef, 0xb2_b2b2, 0x00_75ff, 0x3b_75ba, 0x00_75ff])]
    #[case::red(RED, [0xef_efef, 0xb2_b2b2, 0xff_0000, 0xba_3b3b, 0xff_0000])]
    #[case::yellow(YELLOW, [0x3b_3b3b, 0x85_8585, 0xff_ff00, 0x85_8585, 0xff_ff00])]
    #[case::half_red(HALF_RED, [0x3b_3b3b, 0x85_8585, 0xff_7f7f, 0x85_8585, 0xff_7f7f])]
    fn a_range_at_rest_takes_the_colors_of_its_accent(
        #[case] accent: Option<ColorSpec>,
        #[case] want: [u32; 5],
    ) {
        assert_eq!(
            colors(RangeSpec { accent, ..RANGE }, true, Press::Thumb),
            want
        );
    }

    #[rstest]
    #[case::auto(None)]
    #[case::accent(RED)]
    fn a_disabled_range_is_gray_under_the_pointer(#[case] accent: Option<ColorSpec>) {
        let spec = RangeSpec {
            disabled: true,
            accent,
            ..PRESSED
        };

        assert_eq!(
            colors(spec, true, Press::Thumb),
            [0xfa_fafa, 0xd2_d2d2, 0xcb_cbcb, 0xb1_b1b1, 0xcb_cbcb]
        );
    }

    #[rstest]
    #[case::auto(None, [0xe5_e5e5, 0x9a_9a9a, 0x00_5cc8, 0x28_568c])]
    #[case::red(RED, [0xe5_e5e5, 0x9a_9a9a, 0xc7_0000, 0x8b_2828])]
    #[case::blue_gray(Some(ColorSpec::opaque(0x33_6699)), [0xe5_e5e5, 0x9a_9a9a, 0x25_4a6f, 0x3a_4d5f])]
    #[case::gray(Some(ColorSpec::opaque(0x80_8080)), [0xe5_e5e5, 0x9a_9a9a, 0x64_6464, 0x5a_5a5a])]
    #[case::clamped(Some(ColorSpec::opaque(0x20_0000)), [0xe5_e5e5, 0x9a_9a9a, 0x00_0000, 0x28_2828])]
    #[case::yellow(YELLOW, [0x3b_3b3b, 0xac_acac, 0xff_ff38, 0xac_acac])]
    #[case::half_red(HALF_RED, [0x3b_3b3b, 0xac_acac, 0xff_b7b7, 0xac_acac])]
    #[case::pink(Some(ColorSpec::opaque(0xff_c0cb)), [0x3b_3b3b, 0xac_acac, 0xff_f8f9, 0xac_acac])]
    #[case::green(Some(ColorSpec::opaque(0x00_ff80)), [0x3b_3b3b, 0xac_acac, 0x38_ff9c, 0xac_acac])]
    #[case::half_blue(HALF_BLUE, [0x3b_3b3b, 0xac_acac, 0xb7_b7ff, 0xac_acac])]
    fn a_hovered_range_takes_the_hover_colors(
        #[case] accent: Option<ColorSpec>,
        #[case] want: [u32; 4],
    ) {
        let spec = RangeSpec { accent, ..HOVERED };

        let [unfilled, border, filled, filled_border, thumb] = colors(spec, true, Press::Track);

        assert_eq!([unfilled, border, filled, filled_border], want);
        assert_eq!(thumb, filled);
    }

    #[rstest]
    #[case::beside_the_thumb(HOVERED, false)]
    #[case::not_hovered(RANGE, true)]
    #[case::unhovered_track_press(RangeSpec { pointer: RangePointer::Pressing { hovered: false }, ..RANGE }, false)]
    fn the_thumb_keeps_the_accent_unless_the_hovered_input_is_under_it(
        #[case] spec: RangeSpec,
        #[case] over_thumb: bool,
    ) {
        assert_eq!(colors(spec, over_thumb, Press::Track)[4], 0x00_75ff);
    }

    #[rstest]
    #[case::auto(None, [0xf5_f5f5, 0xc1_c1c1, 0x37_93ff, 0x62_90c6], 0x00_5cc8)]
    #[case::red(RED, [0xf5_f5f5, 0xc1_c1c1, 0xff_3838, 0xc6_6363], 0xc7_0000)]
    #[case::yellow(YELLOW, [0x3b_3b3b, 0x6e_6e6e, 0xc7_c700, 0x6e_6e6e], 0xff_ff38)]
    #[case::half_blue(HALF_BLUE, [0x3b_3b3b, 0x6e_6e6e, 0x47_47ff, 0x6e_6e6e], 0xb7_b7ff)]
    fn a_pressed_range_takes_a_thumb_color_from_where_the_press_fell(
        #[case] accent: Option<ColorSpec>,
        #[case] want: [u32; 4],
        #[case] track_press: u32,
    ) {
        let spec = RangeSpec { accent, ..PRESSED };
        // The pointer is past an end of the track.
        let [unfilled, border, filled, filled_border, on_thumb] = colors(spec, false, Press::Thumb);

        assert_eq!([unfilled, border, filled, filled_border], want);
        assert_eq!(on_thumb, filled);
        assert_eq!(colors(spec, false, Press::Track)[4], track_press);
    }

    #[rstest]
    #[case::off_the_thumb(None, true, false, 0x00_75ff)]
    #[case::onto_the_thumb(None, true, true, 0x00_5cc8)]
    #[case::onto_a_covered_thumb(None, false, true, 0x00_75ff)]
    #[case::yellow_off_the_thumb(YELLOW, true, false, 0xff_ff00)]
    #[case::yellow_onto_the_thumb(YELLOW, true, true, 0xff_ff38)]
    fn a_middle_press_on_the_track_gives_the_thumb_its_unpressed_accent(
        #[case] accent: Option<ColorSpec>,
        #[case] hovered: bool,
        #[case] over_thumb: bool,
        #[case] want: u32,
    ) {
        let spec = RangeSpec {
            accent,
            pointer: RangePointer::Pressing { hovered },
            ..RANGE
        };

        assert_eq!(colors(spec, over_thumb, Press::MiddleTrack)[4], want);
    }

    #[rstest]
    #[case::rest_light(RANGE, 0x8a_8a8a, 0xef_efef)]
    #[case::rest_dark(RANGE, 0x8b_8b8b, 0x3b_3b3b)]
    #[case::hovered_light(HOVERED, 0x8a_8a8a, 0xe5_e5e5)]
    #[case::hovered_dark(HOVERED, 0x8b_8b8b, 0x3b_3b3b)]
    #[case::pressed_light(PRESSED, 0x8a_8a8a, 0xf5_f5f5)]
    #[case::pressed_dark(PRESSED, 0x8b_8b8b, 0x3b_3b3b)]
    fn the_accent_picks_the_dark_colors_below_a_contrast_of_3_with_the_track(
        #[case] spec: RangeSpec,
        #[case] accent: u32,
        #[case] unfilled: u32,
    ) {
        let spec = RangeSpec {
            accent: Some(ColorSpec::opaque(accent)),
            ..spec
        };

        assert_eq!(colors(spec, false, Press::Track)[0], unfilled);
    }

    #[test]
    fn a_range_with_no_track_draws_the_thumb_alone() {
        let spec = RangeSpec {
            track: false,
            ..HOVERED
        };

        assert_eq!(
            look(&spec, true, Press::Track),
            Look {
                track: None,
                thumb: AUTO_HOVER_ACCENT
            }
        );
    }

    #[rstest]
    #[case::minimum(0.0, false, 28.0)]
    #[case::middle(0.5, false, 120.0)]
    #[case::maximum(1.0, false, 212.0)]
    #[case::rtl_minimum(0.0, true, 212.0)]
    #[case::rtl_maximum(1.0, true, 28.0)]
    fn the_thumb_travels_between_8_px_from_each_edge(
        #[case] position: f32,
        #[case] rtl: bool,
        #[case] center: f32,
    ) {
        let boxes = geometry(rect(20., 0., 200., 16.), position, rtl);

        assert_eq!(boxes.thumb, rect(center - 7., 1., 14., 14.));
        assert_eq!(boxes.track, rect(21., 4., 198., 8.));
        let filled = if rtl {
            rect(center, 4., 219. - center, 8.)
        } else {
            rect(21., 4., center - 21., 8.)
        };
        assert_eq!(boxes.filled, filled);
    }

    /// A 300 px root styled `root` that holds a range styled `props` (node 1).
    fn range_tree(root: &[(&str, &str)], props: &[(&str, &str)]) -> VirtualTree {
        let mut tree = VirtualTree::new();
        let top = boxed(&mut tree, None, 300., 100.);
        for (key, value) in root {
            set_style(&mut tree, top, *key, *value).unwrap();
        }
        let id = tree.create_node("input").unwrap();
        tree.set_attribute(id, "type", "range").unwrap();
        tree.append_child(top, id).unwrap();
        for (key, value) in props {
            set_style(&mut tree, id, *key, *value).unwrap();
        }
        tree
    }

    fn box_of_range(scene: &mut BarScene) -> Bounds<Pixels> {
        scene.probe.layouts.borrow()[&1].bounds
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::block(&[], (129., 16.))]
    #[case::flex_row(&[("display", "flex"), ("align_items", "flex-start")], (129., 16.))]
    #[case::grid(&[("display", "grid"), ("align_items", "flex-start")], (296., 16.))]
    fn a_range_takes_the_size_its_parent_gives_it(
        cx: &mut TestAppContext,
        root: &[(&str, &str)],
        want: (f32, f32),
    ) {
        let mut scene = scene_of(cx, range_tree(root, &[]));

        let size = box_of_range(&mut scene).size;

        assert_eq!((f32::from(size.width), f32::from(size.height)), want);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::native("auto", vec![(3., 6., 127., 8.), (3., 6., 63.5, 8.), (59.5, 3., 14., 14.)])]
    #[case::none("none", vec![(59.5, 3., 14., 14.)])]
    #[case::inside_the_padding("none; padding-top: 5px; padding-left: 10px", vec![(64.5, 8., 14., 14.)])]
    fn a_range_paints_its_parts(
        cx: &mut TestAppContext,
        appearance: &str,
        want: Vec<(f32, f32, f32, f32)>,
    ) {
        let mut tree = range_tree(&[], &[]);
        set_style_text(&mut tree, 1, &format!("appearance: {appearance}")).unwrap();
        let mut scene = scene_of(cx, tree);

        let mut quads = scene.quads();
        // `gpui` cuts a bordered quad into strips that share its bounds.
        quads.dedup();

        assert_eq!(quads, want);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::ltr("ltr", [[4., 4., 4., 4.], [4., 0., 0., 4.]])]
    #[case::rtl("rtl", [[4., 4., 4., 4.], [0., 4., 4., 0.]])]
    fn the_filled_part_is_rounded_at_the_minimum_end_only(
        cx: &mut TestAppContext,
        direction: &str,
        want: [[f32; 4]; 2],
    ) {
        let mut tree = range_tree(&[], &[]);
        tree.set_attribute(1, "dir", direction).unwrap();
        let mut scene = scene_of(cx, tree);

        let got = scene.cx.update(|window, _| {
            let scale = window.scale_factor();
            let mut quads = window.painted_quads();
            // Some of the strips that `gpui` cuts a bordered quad into carry no radius.
            quads.retain(|quad| quad.corner_radii != gpui::Corners::default());
            quads.dedup_by_key(|quad| quad.bounds);
            [0, 1].map(|part| {
                let radii = quads[part].corner_radii;
                [
                    radii.top_left,
                    radii.top_right,
                    radii.bottom_right,
                    radii.bottom_left,
                ]
                .map(|radius| radius.as_f32() / scale)
            })
        });

        assert_eq!(got, want);
    }

    /// The background of the thumb in the last frame.
    fn thumb_color(scene: &mut BarScene) -> Option<gpui::Hsla> {
        scene.cx.update(|window, _| {
            window
                .painted_quads()
                .last()
                .and_then(|quad| quad.background.as_solid())
        })
    }

    #[gpui::test]
    fn crossing_the_edge_of_the_thumb_redraws(cx: &mut TestAppContext) {
        let mut scene = scene_of(cx, range_tree(&[], &[]));
        scene.probe.tree.borrow_mut().set_hover_path(&[1, 0]);
        scene.cx.update(|window, _| window.refresh());
        scene.frame();
        let beside = point(px(10.), px(10.));
        scene
            .cx
            .simulate_mouse_move(beside, None, Modifiers::default());
        scene.cx.run_until_parked();
        assert_eq!(
            thumb_color(&mut scene),
            Some(color_from_spec(accent_of(None)))
        );

        scene
            .cx
            .simulate_mouse_move(point(px(66.), px(10.)), None, Modifiers::default());
        scene.cx.run_until_parked();

        assert_eq!(
            thumb_color(&mut scene),
            Some(color_from_spec(AUTO_HOVER_ACCENT))
        );
    }

    /// One step of a press sequence on the range of [`range_tree`], whose thumb is around x 66.
    #[derive(Debug, Clone, Copy)]
    enum Step {
        /// A press of the button at this x, after which the input is on the pressed path.
        Press(MouseButton, f32),
        /// The pressed path is cleared.
        Release,
        /// The input is on the hover path.
        Hover,
        /// A listener canceled the primary press.
        Cancel,
    }

    use Step::{Cancel, Hover, Press as At, Release};

    #[gpui_cases]
    #[gpui::test]
    #[case::on_the_thumb(&[At(MouseButton::Left, 66.)], AUTO_PRESSED_ACCENT)]
    #[case::on_the_track(&[Hover, At(MouseButton::Left, 10.)], AUTO_HOVER_ACCENT)]
    #[case::canceled_on_the_track(&[Hover, At(MouseButton::Left, 10.), Cancel], accent_of(None))]
    #[case::middle_on_the_thumb(&[At(MouseButton::Middle, 66.)], AUTO_PRESSED_ACCENT)]
    #[case::middle_on_the_track(&[At(MouseButton::Middle, 10.)], accent_of(None))]
    #[case::middle_on_the_track_after_an_ended_press(
        &[At(MouseButton::Left, 66.), Release, At(MouseButton::Middle, 10.)],
        accent_of(None)
    )]
    #[case::middle_while_the_primary_one_is_held(
        &[Hover, At(MouseButton::Left, 10.), At(MouseButton::Middle, 66.)],
        AUTO_HOVER_ACCENT
    )]
    #[case::right(&[At(MouseButton::Right, 66.)], accent_of(None))]
    fn a_pressed_thumb_keeps_the_color_of_where_the_press_fell(
        cx: &mut TestAppContext,
        steps: &[Step],
        want: ColorSpec,
    ) {
        let mut scene = scene_of(cx, range_tree(&[], &[]));

        for &step in steps {
            match step {
                At(button, x) => {
                    let at = point(px(x), px(10.));
                    scene
                        .cx
                        .simulate_mouse_down(at, button, Modifiers::default());
                    scene.probe.tree.borrow_mut().set_active_path(&[1, 0]);
                }
                Release => {
                    scene.probe.tree.borrow_mut().set_active_path(&[]);
                }
                Hover => {
                    scene.probe.tree.borrow_mut().set_hover_path(&[1, 0]);
                }
                Cancel => {
                    scene
                        .cx
                        .update(|_, cx| crate::set_primary_press_canceled(cx, true));
                }
            }
            scene.cx.update(|window, _| window.refresh());
            scene.frame();
        }
        scene
            .cx
            .simulate_mouse_move(point(px(280.), px(90.)), None, Modifiers::default());
        scene.cx.run_until_parked();

        assert_eq!(thumb_color(&mut scene), Some(color_from_spec(want)));
    }
}
