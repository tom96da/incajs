// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Corners, Element, ElementId, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, LayoutId, Pixels, Window, px, quad, transparent_black, white,
};
use inca_style::spec::{
    DisplaySpec, ElementSpec, ElementTag, OutlineSpec, OutlineStyleSpec, ToggleKind,
};

use super::style::color_from_spec;

/// Wraps `element` so that it draws the outline of `spec`, when it draws one.
pub(super) fn outlined(spec: &ElementSpec, element: AnyElement) -> AnyElement {
    match spec.style.outline {
        Some(outline)
            if spec.visible
                && spec.style.display != Some(DisplaySpec::None)
                && (outline.style == OutlineStyleSpec::Auto || outline.width > 0.0) =>
        {
            Outlined {
                child: element,
                outline,
                radius: spec.style.corner_radius.unwrap_or(0.0),
                ring: match &spec.tag {
                    ElementTag::Toggle(toggle) => Some(Ring::Toggle(toggle.kind)),
                    ElementTag::Select(select) if select.native => Some(Ring::Select),
                    _ => None,
                },
                text_color: spec.style.text_color.map(color_from_spec),
                #[allow(clippy::cast_possible_truncation)]
                opacity: spec.style.opacity.map_or(1.0, |opacity| opacity as f32),
            }
            .into_any_element()
        }
        _ => element,
    }
}

/// A native control with an automatic outline of its own.
#[derive(Clone, Copy)]
enum Ring {
    Toggle(ToggleKind),
    Select,
}

/// An element that paints its child and then the outline of the child's border box. It adds no
/// layout node and no hitbox, so the outline takes no space and no pointer input.
struct Outlined {
    child: AnyElement,
    outline: OutlineSpec,
    /// The corner radius of the child's border box, before the offset and the width are added.
    radius: f64,
    /// The child when it is a native control, whose automatic outline follows the drawn control.
    ring: Option<Ring>,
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
            OutlineStyleSpec::Auto if matches!(self.ring, Some(Ring::Select)) => {
                let outer = bounds.dilate(px(offset as f32));
                self.paint_band(window, outer, 0.0, 2.0, color, BorderStyle::Solid);
            }
            OutlineStyleSpec::Auto => {
                // The radii of the halo and of the dark band, fitted to Chromium 153.
                let (halo, dark) = if let Some(Ring::Toggle(kind)) = self.ring {
                    let long_side = bounds.size.width.max(bounds.size.height);
                    let control = match kind {
                        ToggleKind::Checkbox => 2.0,
                        ToggleKind::Radio => f64::from(f32::from(long_side)) / 2.0,
                    };
                    (control + 1.0, control + 1.0)
                } else {
                    let radius = 3.5_f64.max(base + offset + 0.5);
                    (radius + 1.0, radius)
                };
                let outer = bounds.dilate(px((offset + 2.0) as f32));
                self.paint_band(window, outer, halo, 1.0, white(), BorderStyle::Solid);
                self.paint_band(
                    window,
                    outer.dilate(px(-1.0)),
                    dark,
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
                // A square corner stays square however far the outline lies from the box.
                let radius = if base > 0.0 {
                    base + offset + width
                } else {
                    0.0
                };
                self.paint_band(
                    window,
                    bounds.dilate(px((offset + width) as f32)),
                    radius,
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
    use crate::tests::*;
    use gpui::{Quad, TestAppContext, rgba};
    use inca_node::tree::{NodeId, VirtualTree};
    use inca_style::set_style;
    use inca_test_macros::gpui_cases;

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

    #[gpui_cases]
    #[gpui::test]
    #[case::solid("solid")]
    #[case::dashed("dashed")]
    fn an_outline_around_a_square_box_has_square_corners(cx: &mut TestAppContext, style: &str) {
        let props = [
            ("outline_style", style),
            ("outline_width", "2px"),
            ("outline_offset", "3px"),
        ];

        let mut scene = scene_of(cx, tree_of(&props));

        assert_eq!(bands(&mut scene)[0].radius, 0.);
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
    #[case::at_the_box("0px", 0.)]
    #[case::offset("3px", 3.)]
    fn the_automatic_ring_of_a_native_select_is_a_2px_square_band(
        cx: &mut TestAppContext,
        offset: &str,
        grow: f32,
    ) {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 200., 200.);
        let select = tree.create_node("select").unwrap();
        tree.append_child(root, select).unwrap();
        for (key, value) in [
            ("outline_style", "auto"),
            ("outline_color", "#ff0000"),
            ("outline_offset", offset),
        ] {
            set_style(&mut tree, select, key, value).unwrap();
        }

        let mut scene = scene_of(cx, tree);

        let frame = scene.probe.layouts.borrow()[&select].bounds;
        let ring = bands(&mut scene).pop().unwrap();
        assert_eq!(
            ring,
            Band {
                bounds: (
                    -grow,
                    -grow,
                    f32::from(frame.size.width) + 2. * grow,
                    f32::from(frame.size.height) + 2. * grow
                ),
                width: 2.,
                radius: 0.,
                dashed: false,
                color: color(0xff0000),
            }
        );
    }

    #[gpui::test]
    fn a_select_without_appearance_takes_the_generic_auto_ring(cx: &mut TestAppContext) {
        let props = [("appearance", "none"), ("outline_style", "auto")];
        let tree = select_page(&[], &props, &LABELS);

        let mut scene = scene_of(cx, tree);

        let widths: Vec<f32> = bands(&mut scene).iter().map(|band| band.width).collect();
        assert_eq!(widths, [1., 2.]);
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

    #[gpui_cases]
    #[gpui::test]
    #[case::solid_on_the_top_element(0, "solid")]
    #[case::auto_on_the_top_element(0, "auto")]
    #[case::solid_on_a_child(1, "solid")]
    fn an_element_with_display_none_paints_no_outline(
        cx: &mut TestAppContext,
        node: NodeId,
        style: &str,
    ) {
        let mut tree = tree_of(&[]);
        set_style(&mut tree, node, "outline_style", style).unwrap();
        set_style(&mut tree, node, "outline_width", "2px").unwrap();
        set_style(&mut tree, node, "display", "none").unwrap();

        let mut scene = scene_of(cx, tree);

        assert_eq!(bands(&mut scene), []);
    }

    /// A root with padding 20 that holds an `input` of `input_type` (node 1) styled `props`.
    fn toggle_tree(input_type: &str, checked: bool, props: &[(&str, &str)]) -> VirtualTree {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 200., 200.);
        set_style(&mut tree, root, "padding", 20.0).unwrap();
        let id = tree.create_node("input").unwrap();
        tree.set_attribute(id, "type", input_type).unwrap();
        if checked {
            tree.set_attribute(id, "checked", "").unwrap();
        }
        tree.append_child(root, id).unwrap();
        for (key, value) in props {
            set_style(&mut tree, id, *key, *value).unwrap();
        }
        tree
    }

    /// The radii of the halo and of the dark band of an `auto` outline.
    #[gpui_cases]
    #[gpui::test]
    #[case::checkbox("checkbox", ("13px", "13px"), "2px", [3., 3.])]
    #[case::checkbox_far_out("checkbox", ("13px", "13px"), "5px", [3., 3.])]
    #[case::wide_checkbox("checkbox", ("40px", "13px"), "2px", [3., 3.])]
    #[case::radio("radio", ("13px", "13px"), "2px", [7.5, 7.5])]
    #[case::radio_far_out("radio", ("13px", "13px"), "5px", [7.5, 7.5])]
    #[case::wide_radio("radio", ("40px", "13px"), "2px", [10.5, 9.5])]
    #[case::tall_radio("radio", ("13px", "40px"), "2px", [10.5, 9.5])]
    #[case::wide_radio_far_out("radio", ("40px", "13px"), "5px", [13.5, 12.5])]
    #[case::tall_radio_far_out("radio", ("13px", "40px"), "5px", [13.5, 12.5])]
    #[case::large_radio("radio", ("30px", "30px"), "2px", [16., 16.])]
    #[case::large_radio_far_out("radio", ("30px", "30px"), "5px", [16., 16.])]
    #[case::slightly_wide_radio("radio", ("16px", "13px"), "2px", [9., 9.])]
    #[case::large_wide_radio("radio", ("30px", "20px"), "2px", [14., 13.])]
    fn the_auto_ring_of_a_toggle_follows_the_drawn_control(
        cx: &mut TestAppContext,
        input_type: &str,
        (width, height): (&str, &str),
        offset: &str,
        want: [f32; 2],
    ) {
        let props = [
            ("outline_style", "auto"),
            ("outline_offset", offset),
            ("width", width),
            ("height", height),
        ];

        let mut scene = scene_of(cx, toggle_tree(input_type, false, &props));

        let radii: Vec<f32> = bands(&mut scene).iter().map(|band| band.radius).collect();
        assert_eq!(radii, want);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::checkbox("checkbox", false)]
    #[case::checked_checkbox("checkbox", true)]
    #[case::radio("radio", false)]
    #[case::checked_radio("radio", true)]
    fn a_solid_outline_around_a_toggle_is_square(
        cx: &mut TestAppContext,
        input_type: &str,
        checked: bool,
    ) {
        let props = [
            ("outline_style", "solid"),
            ("outline_width", "2px"),
            ("outline_offset", "2px"),
        ];

        let mut scene = scene_of(cx, toggle_tree(input_type, checked, &props));

        let radii: Vec<f32> = bands(&mut scene).iter().map(|band| band.radius).collect();
        assert_eq!(radii, [0.]);
    }
}
