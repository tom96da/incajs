// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Corners, Element, ElementId, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, LayoutId, Pixels, Window, px, quad, transparent_black, white,
};
use inca_style::spec::{ElementSpec, OutlineSpec, OutlineStyleSpec};

use super::style::color_from_spec;

/// Wraps `element` so that it draws the outline of `spec`, when it draws one.
pub(super) fn outlined(spec: &ElementSpec, element: AnyElement) -> AnyElement {
    match spec.style.outline {
        Some(outline) if outline.style == OutlineStyleSpec::Auto || outline.width > 0.0 => {
            Outlined {
                child: element,
                outline,
                radius: spec.style.corner_radius.unwrap_or(0.0),
                text_color: spec.style.text_color.map(color_from_spec),
                #[allow(clippy::cast_possible_truncation)]
                opacity: spec.style.opacity.map_or(1.0, |opacity| opacity as f32),
            }
            .into_any_element()
        }
        _ => element,
    }
}

/// An element that paints its child and then the outline of the child's border box. It adds no
/// layout node and no hitbox, so the outline takes no space and no pointer input.
struct Outlined {
    child: AnyElement,
    outline: OutlineSpec,
    /// The corner radius of the child's border box, before the offset and the width are added.
    radius: f64,
    /// The text color of the child, the color of an outline that sets none.
    text_color: Option<Hsla>,
    /// The opacity of the child, which its own paint scope applies and this wrapper has to repeat.
    opacity: f32,
}

impl Outlined {
    /// One band of the outline, `width` wide inside the outer edge `bounds`, as opaque as the
    /// child.
    #[allow(clippy::cast_possible_truncation)]
    fn paint_band(
        &self,
        window: &mut Window,
        bounds: Bounds<Pixels>,
        radius: f64,
        width: f64,
        color: Hsla,
        style: BorderStyle,
    ) {
        // The least radius of an automatic outline can exceed half of a small box.
        let half_side = f64::from(f32::from(bounds.size.width.min(bounds.size.height))) / 2.0;
        window.paint_quad(quad(
            bounds,
            Corners::all(px(radius.clamp(0.0, half_side.max(0.0)) as f32)),
            transparent_black(),
            px(width as f32),
            color.opacity(self.opacity),
            style,
        ));
    }
}

impl Element for Outlined {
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
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
    }

    #[allow(clippy::cast_possible_truncation)]
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
        let OutlineSpec {
            style,
            width,
            offset,
            color,
        } = self.outline;
        let color = color
            .map(color_from_spec)
            .or(self.text_color)
            .unwrap_or_else(|| window.text_style().color);
        // The style of the child clamps its radius to the box, so the outline follows that.
        let half_side = f64::from(f32::from(bounds.size.width.min(bounds.size.height))) / 2.0;
        let base = self.radius.min(half_side);
        match style {
            OutlineStyleSpec::Auto => {
                let radius = 3.5_f64.max(base + offset + 0.5);
                let outer = bounds.dilate(px((offset + 2.0) as f32));
                self.paint_band(
                    window,
                    outer,
                    radius + 1.0,
                    1.0,
                    white(),
                    BorderStyle::Solid,
                );
                self.paint_band(
                    window,
                    outer.dilate(px(-1.0)),
                    radius,
                    2.0,
                    color,
                    BorderStyle::Solid,
                );
            }
            OutlineStyleSpec::Solid | OutlineStyleSpec::Dashed => {
                let border = if style == OutlineStyleSpec::Dashed {
                    BorderStyle::Dashed
                } else {
                    BorderStyle::Solid
                };
                self.paint_band(
                    window,
                    bounds.dilate(px((offset + width) as f32)),
                    base + offset + width,
                    width,
                    color,
                    border,
                );
            }
            OutlineStyleSpec::None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::float_cmp)]

    use super::*;
    use crate::scrollbar::Scrollbars;
    use crate::tests::*;
    use gpui::{Quad, TestAppContext, rgba};
    use inca_node::tree::VirtualTree;
    use inca_style::set_style;
    use inca_test_macros::gpui_cases;

    /// One painted outline band, in window pixels. The four strips that `gpui` cuts a band into
    /// count as one.
    #[derive(Debug, Clone, Copy, PartialEq)]
    struct Band {
        /// `(x, y, width, height)` of the outer edge.
        bounds: (f32, f32, f32, f32),
        width: f32,
        radius: f32,
        dashed: bool,
        color: Hsla,
    }

    /// The scale factor of the test window, which the quads carry.
    fn scale_of(scene: &mut BarScene) -> f32 {
        scene.cx.update(|window, _| window.scale_factor())
    }

    /// Whether `quad` is a strip of a square solid band, which `gpui` paints filled with the
    /// border color and masked to the strip.
    fn is_plain_strip(quad: &Quad) -> bool {
        quad.border_widths.top.0 == 0.0 && quad.background.as_solid() == Some(quad.border_color)
    }

    fn band_of(quad: &Quad, scale: f32) -> Band {
        let bounds = quad.bounds;
        let mask = quad.content_mask.bounds.size;
        let width = if is_plain_strip(quad) {
            mask.width.min(mask.height).0
        } else {
            quad.border_widths.top.0
        };
        Band {
            bounds: (
                bounds.origin.x.0 / scale,
                bounds.origin.y.0 / scale,
                bounds.size.width.0 / scale,
                bounds.size.height.0 / scale,
            ),
            width: width / scale,
            radius: quad.corner_radii.top_left.0 / scale,
            dashed: quad.border_style == BorderStyle::Dashed,
            color: quad.border_color,
        }
    }

    /// The band strips with their place in the paint sequence.
    fn indexed_band_quads(scene: &mut BarScene) -> Vec<(usize, Quad)> {
        let quads = scene.cx.update(|window, _| window.painted_quads());
        quads
            .into_iter()
            .enumerate()
            .filter(|(_, quad)| {
                (quad.background.is_transparent() && quad.border_widths.top.0 > 0.0)
                    || is_plain_strip(quad)
            })
            .collect()
    }

    fn band_quads(scene: &mut BarScene) -> Vec<Quad> {
        indexed_band_quads(scene)
            .into_iter()
            .map(|(_, quad)| quad)
            .collect()
    }

    fn bands(scene: &mut BarScene) -> Vec<Band> {
        let scale = scale_of(scene);
        let mut bands: Vec<Band> = band_quads(scene)
            .iter()
            .map(|quad| band_of(quad, scale))
            .collect();
        bands.dedup();
        bands
    }

    /// A 200x200 root with padding 20 (node 0) that holds a 50x50 child styled `props` (node 1),
    /// at (20, 20).
    fn tree_of(props: &[(&str, &str)]) -> VirtualTree {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 200., 200.);
        set_style(&mut tree, root, "padding", 20.0).unwrap();
        let child = boxed(&mut tree, Some(root), 50., 50.);
        for (key, value) in props {
            set_style(&mut tree, child, *key, *value).unwrap();
        }
        tree
    }

    fn scene_of(cx: &mut TestAppContext, tree: VirtualTree) -> BarScene {
        BarScene::new(cx, Scrollbars::Overlay, tree)
    }

    fn color(rgb: u32) -> Hsla {
        Hsla::from(rgba((rgb << 8) | 0xff))
    }

    #[gpui::test]
    fn a_solid_outline_paints_one_band_around_the_box_grown_by_offset_and_width(
        cx: &mut TestAppContext,
    ) {
        let props = [
            ("outline_style", "solid"),
            ("outline_width", "2px"),
            ("outline_offset", "3px"),
            ("outline_color", "#ff0000"),
            ("corner_radius", "4px"),
        ];

        let mut scene = scene_of(cx, tree_of(&props));

        assert_eq!(
            bands(&mut scene),
            [Band {
                bounds: (15., 15., 60., 60.),
                width: 2.,
                radius: 9.,
                dashed: false,
                color: color(0xff0000),
            }]
        );
    }

    #[gpui::test]
    fn a_dashed_outline_paints_the_band_with_the_dashed_border_style(cx: &mut TestAppContext) {
        let props = [("outline_style", "dashed"), ("outline_width", "2px")];

        let mut scene = scene_of(cx, tree_of(&props));

        assert!(bands(&mut scene)[0].dashed);
    }

    #[gpui::test]
    fn a_negative_offset_beyond_the_radius_and_width_gives_a_square_corner(
        cx: &mut TestAppContext,
    ) {
        let props = [
            ("outline_style", "solid"),
            ("outline_width", "2px"),
            ("outline_offset", "-10px"),
            ("corner_radius", "2px"),
        ];

        let mut scene = scene_of(cx, tree_of(&props));

        assert_eq!(bands(&mut scene)[0].radius, 0.);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::solid("solid", 27.)]
    #[case::dashed("dashed", 27.)]
    #[case::auto("auto", 26.5)]
    fn a_radius_beyond_the_box_is_clamped_to_the_box(
        cx: &mut TestAppContext,
        style: &str,
        want: f32,
    ) {
        let props = [
            ("outline_style", style),
            ("outline_width", "2px"),
            ("corner_radius", "100px"),
        ];

        let mut scene = scene_of(cx, tree_of(&props));

        assert_eq!(bands(&mut scene)[0].radius, want);
    }

    #[gpui::test]
    fn the_bands_of_an_auto_outline_around_a_tiny_box_keep_their_radius_within_their_box(
        cx: &mut TestAppContext,
    ) {
        let props = [
            ("outline_style", "auto"),
            ("width", "4px"),
            ("height", "4px"),
        ];

        let mut scene = scene_of(cx, tree_of(&props));

        let radii: Vec<f32> = bands(&mut scene).iter().map(|band| band.radius).collect();
        assert_eq!(radii, [4., 3.]);
    }

    #[gpui::test]
    fn an_outline_without_a_color_paints_the_text_color_of_the_element(cx: &mut TestAppContext) {
        let props = [
            ("outline_style", "solid"),
            ("outline_width", "2px"),
            ("text_color", "#008000"),
        ];

        let mut scene = scene_of(cx, tree_of(&props));

        assert_eq!(bands(&mut scene)[0].color, color(0x008000));
    }

    #[gpui::test]
    fn an_outline_without_a_color_paints_the_text_color_it_inherits(cx: &mut TestAppContext) {
        let mut tree = tree_of(&[("outline_style", "solid")]);
        set_style(&mut tree, 0, "text_color", "#008000").unwrap();

        let mut scene = scene_of(cx, tree);

        assert_eq!(bands(&mut scene)[0].color, color(0x008000));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::solid("solid")]
    #[case::auto("auto")]
    fn an_outline_takes_the_opacity_of_its_element(cx: &mut TestAppContext, style: &str) {
        let props = [
            ("outline_style", style),
            ("outline_width", "2px"),
            ("outline_color", "#ff0000"),
            ("opacity", "0.5"),
        ];

        let mut scene = scene_of(cx, tree_of(&props));

        let opacities: Vec<f32> = bands(&mut scene).iter().map(|band| band.color.a).collect();
        assert_ne!(opacities, Vec::<f32>::new());
        assert!(opacities.iter().all(|&opacity| opacity == 0.5));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::solid_without_width("solid", "0px")]
    #[case::dashed_without_width("dashed", "0px")]
    fn an_outline_that_draws_nothing_paints_no_band(
        cx: &mut TestAppContext,
        style: &str,
        width: &str,
    ) {
        let props = [("outline_style", style), ("outline_width", width)];

        let mut scene = scene_of(cx, tree_of(&props));

        assert_eq!(bands(&mut scene), []);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::square("0px", "0px", 3.5)]
    #[case::rounded("8px", "0px", 8.5)]
    #[case::rounded_with_offset("8px", "1px", 9.5)]
    fn an_auto_outline_paints_two_bands_around_the_box(
        cx: &mut TestAppContext,
        radius: &str,
        offset: &str,
        inner_radius: f32,
    ) {
        let props = [
            ("outline_style", "auto"),
            ("outline_color", "#101010"),
            ("outline_offset", offset),
            ("corner_radius", radius),
        ];
        let grow: f32 = offset.trim_end_matches("px").parse().unwrap();

        let mut scene = scene_of(cx, tree_of(&props));

        let side = |by: f32| (20. - by, 20. - by, 50. + 2. * by, 50. + 2. * by);
        assert_eq!(
            bands(&mut scene),
            [
                Band {
                    bounds: side(grow + 2.),
                    width: 1.,
                    radius: inner_radius + 1.,
                    dashed: false,
                    color: color(0xffffff),
                },
                Band {
                    bounds: side(grow + 1.),
                    width: 2.,
                    radius: inner_radius,
                    dashed: false,
                    color: color(0x101010),
                },
            ]
        );
    }

    #[gpui::test]
    fn an_auto_outline_ignores_its_width(cx: &mut TestAppContext) {
        let props = [("outline_style", "auto"), ("outline_width", "6px")];

        let mut scene = scene_of(cx, tree_of(&props));

        let bands = bands(&mut scene);
        assert_eq!(
            (bands[1].bounds, bands[1].width),
            ((19., 19., 52., 52.), 2.)
        );
    }

    #[gpui::test]
    fn an_auto_outline_without_a_color_paints_the_text_color(cx: &mut TestAppContext) {
        let props = [("outline_style", "auto"), ("text_color", "#008000")];

        let mut scene = scene_of(cx, tree_of(&props));

        assert_eq!(bands(&mut scene)[1].color, color(0x008000));
    }

    #[gpui::test]
    fn an_outline_changes_no_recorded_box(cx: &mut TestAppContext) {
        let boxes = |cx: &mut TestAppContext, props: &[(&str, &str)]| {
            let scene = scene_of(cx, tree_of(props));
            let layouts = scene.probe.layouts.borrow();
            layouts[&1]
        };

        let plain = boxes(cx, &[]);
        let outlined = boxes(cx, &[("outline_style", "solid"), ("outline_width", "5px")]);

        assert_eq!(outlined, plain);
    }

    #[gpui::test]
    fn an_outlined_element_with_a_text_child_paints_one_outline(cx: &mut TestAppContext) {
        let props = [("outline_style", "solid"), ("outline_width", "2px")];
        let mut bare = scene_of(cx, tree_of(&props));
        let bare_quads = band_quads(&mut bare).len();
        let mut tree = tree_of(&props);
        let label = tree.create_node("#text").unwrap();
        tree.set_data(label, "hello").unwrap();
        tree.append_child(1, label).unwrap();

        let mut scene = scene_of(cx, tree);

        assert_eq!(band_quads(&mut scene).len(), bare_quads);
    }

    #[gpui::test]
    fn a_press_on_the_ring_outside_the_border_box_reaches_the_node_below(cx: &mut TestAppContext) {
        let props = [("outline_style", "solid"), ("outline_width", "3px")];
        let mut scene = scene_of(cx, tree_of(&props));

        scene.press((18., 18.), gpui::MouseButton::Left);

        assert_eq!(scene.events()[0], ("mousedown".to_owned(), 0));
    }

    /// The right edge of the area the bands of `scene` are clipped to.
    fn clip_right(scene: &mut BarScene) -> f32 {
        let scale = scale_of(scene);
        let right = |quad: &Quad| quad.content_mask.bounds.right().0 / scale;
        band_quads(scene).iter().map(right).fold(0., f32::max)
    }

    #[gpui::test]
    fn the_outline_is_clipped_by_an_ancestor_that_clips(cx: &mut TestAppContext) {
        let mut tree = tree_of(&[("outline_style", "solid"), ("outline_width", "3px")]);
        set_style(&mut tree, 0, "width", 60.0).unwrap();
        set_style(&mut tree, 0, "overflow", "hidden").unwrap();

        let mut scene = scene_of(cx, tree);

        assert_eq!(clip_right(&mut scene), 60.);
    }

    #[gpui::test]
    fn the_outline_is_not_clipped_by_the_overflow_of_its_own_element(cx: &mut TestAppContext) {
        let props = [
            ("outline_style", "solid"),
            ("outline_width", "3px"),
            ("overflow", "hidden"),
        ];

        let mut scene = scene_of(cx, tree_of(&props));

        assert_eq!(clip_right(&mut scene), 73.);
    }

    /// A row of a blue box, a ringed box and a green box, the last two pulled 2px over their
    /// neighbor. Returns the place in the paint sequence of the blue and the green box and the
    /// band strips with theirs.
    fn ring_between_siblings(cx: &mut TestAppContext) -> (usize, usize, Vec<(usize, Quad)>) {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 200., 100.);
        set_style(&mut tree, root, "display", "flex").unwrap();
        set_style(&mut tree, root, "flex_direction", "row").unwrap();
        let before = boxed(&mut tree, Some(root), 50., 50.);
        let ring = boxed(&mut tree, Some(root), 50., 50.);
        let after = boxed(&mut tree, Some(root), 50., 50.);
        set_style(&mut tree, before, "background", "#0000ff").unwrap();
        set_style(&mut tree, after, "background", "#00ff00").unwrap();
        set_style(&mut tree, ring, "margin_left", -2.0).unwrap();
        set_style(&mut tree, after, "margin_left", -2.0).unwrap();
        set_style(&mut tree, ring, "outline_style", "solid").unwrap();
        set_style(&mut tree, ring, "outline_width", "3px").unwrap();

        let mut scene = scene_of(cx, tree);

        let quads = scene.cx.update(|window, _| window.painted_quads());
        let place_of = |rgb: u32| {
            let wanted = Hsla::from(rgba((rgb << 8) | 0xff));
            quads
                .iter()
                .position(|quad| quad.background.as_solid() == Some(wanted))
                .unwrap()
        };
        (
            place_of(0x0000ff),
            place_of(0x00ff00),
            indexed_band_quads(&mut scene),
        )
    }

    #[gpui::test]
    fn a_later_sibling_paints_over_the_ring(cx: &mut TestAppContext) {
        let (_, after, strips) = ring_between_siblings(cx);

        let right = strips.iter().max_by(|(_, a), (_, b)| {
            a.content_mask
                .bounds
                .right()
                .0
                .total_cmp(&b.content_mask.bounds.right().0)
        });

        assert!(right.unwrap().0 < after);
    }

    #[gpui::test]
    fn an_earlier_sibling_does_not_paint_over_the_ring(cx: &mut TestAppContext) {
        let (before, _, strips) = ring_between_siblings(cx);

        let left = strips.iter().min_by(|(_, a), (_, b)| {
            a.content_mask
                .bounds
                .left()
                .0
                .total_cmp(&b.content_mask.bounds.left().0)
        });

        assert!(before < left.unwrap().0);
    }
}
