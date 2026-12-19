// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Window,
};
use inca_style::spec::ElementSpec;

/// `element` as it paints for `spec`: unchanged when the node is visible, else left unpainted.
pub(super) fn painted_if_visible(spec: &ElementSpec, element: impl IntoElement) -> AnyElement {
    if spec.visible {
        element.into_any_element()
    } else {
        Unpainted(element.into_any_element()).into_any_element()
    }
}

/// An element that lays out and prepaints its child and never paints it, so the child keeps its
/// box and takes no input that its paint registers.
struct Unpainted(AnyElement);

impl Element for Unpainted {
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
        (self.0.request_layout(window, cx), ())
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
        self.0.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::rc::Rc;

    use gpui::{Size, Styled, TestAppContext, canvas, point, px, size};
    use inca_node::tree::VirtualTree;
    use inca_style::StyleCache;
    use inca_style::set_style;
    use inca_style::spec::build_spec;

    use super::*;
    use crate::tests::*;

    /// `(prepaint bounds, painted)` of a 30x20 canvas that `painted_if_visible` wraps for a node
    /// with `visibility`.
    // State of one test.
    #[allow(clippy::disallowed_types)]
    fn drawn_canvas(cx: &mut TestAppContext, visibility: &str) -> (Option<Size<Pixels>>, bool) {
        let mut tree = VirtualTree::new();
        let node = tree.create_node("div").unwrap();
        set_style(&mut tree, node, "visibility", visibility).unwrap();
        let spec = build_spec(&tree, &StyleCache::new(), node).unwrap();
        let prepainted = Rc::new(std::cell::RefCell::new(None));
        let painted = Rc::new(std::cell::RefCell::new(false));
        let (seen, done) = (Rc::clone(&prepainted), Rc::clone(&painted));
        let element = canvas(
            move |bounds, _, _| *seen.borrow_mut() = Some(bounds.size),
            move |_, (), _, _| *done.borrow_mut() = true,
        )
        .w(px(30.))
        .h(px(20.));
        cx.add_empty_window()
            .draw(point(px(0.), px(0.)), size(px(800.), px(600.)), |_, _| {
                painted_if_visible(&spec, element)
            });
        let size = *prepainted.borrow();
        let painted = *painted.borrow();
        (size, painted)
    }

    #[gpui::test]
    fn an_invisible_element_is_not_painted(cx: &mut TestAppContext) {
        assert!(!drawn_canvas(cx, "hidden").1);
    }

    #[gpui::test]
    fn an_invisible_element_keeps_its_box(cx: &mut TestAppContext) {
        assert_eq!(drawn_canvas(cx, "hidden").0, Some(size(px(30.), px(20.))));
    }

    #[gpui::test]
    fn a_visible_element_is_painted(cx: &mut TestAppContext) {
        assert!(drawn_canvas(cx, "visible").1);
    }

    const PAINTED: [(&str, &str); 5] = [
        ("background", "#ff0000"),
        ("border_width", "2px"),
        ("border_color", "#0000ff"),
        ("outline_style", "solid"),
        ("outline_width", "2px"),
    ];

    fn with_visibility(visibility: &'static str) -> Vec<(&'static str, &'static str)> {
        let mut props = PAINTED.to_vec();
        props.push(("visibility", visibility));
        props
    }

    #[gpui::test]
    fn an_invisible_box_paints_no_background_border_or_outline(cx: &mut TestAppContext) {
        let mut scene = scene_of(cx, tree_of(&with_visibility("hidden")));

        assert_eq!(scene.quads(), []);
    }

    #[gpui::test]
    fn an_invisible_box_keeps_its_size_and_position(cx: &mut TestAppContext) {
        let scene = scene_of(cx, tree_of(&with_visibility("hidden")));

        assert_eq!(
            scene.probe.layouts.borrow()[&1].bounds,
            rect(20., 20., 50., 50.)
        );
    }

    #[gpui::test]
    fn a_visible_child_of_an_invisible_box_paints_with_its_own_colors(cx: &mut TestAppContext) {
        let mut tree = tree_of(&with_visibility("hidden"));
        let child = boxed(&mut tree, Some(1), 10., 10.);
        set_style(&mut tree, child, "visibility", "visible").unwrap();
        set_style(&mut tree, child, "background", "#00ff00").unwrap();
        let mut scene = scene_of(cx, tree);

        assert_eq!(scene.quads(), [(22., 22., 10., 10.)]);
    }

    #[gpui::test]
    fn an_invisible_root_paints_only_its_background(cx: &mut TestAppContext) {
        let mut tree = tree_of(&[]);
        for (key, value) in with_visibility("hidden") {
            set_style(&mut tree, 0, key, value).unwrap();
        }
        let mut scene = scene_of(cx, tree);

        assert_eq!(scene.quads(), [(0., 0., 200., 200.)]);
        assert_eq!(bands(&mut scene), []);
    }

    /// A 100 px wide `textarea` that holds `aaaa` with `aa` selected, under a root.
    fn textarea_scene(cx: &mut TestAppContext, visibility: &str) -> BarScene {
        let props = [("width", num(100.0)), ("visibility", text(visibility))];
        let state = lines_state("aaaa", 1, 3);
        let mut scene = BarScene::with_probe(cx, probe_holding(textarea_tree(&props), state));
        scene.focus();
        scene
    }

    #[gpui::test]
    fn an_invisible_textarea_paints_no_selection_or_caret(cx: &mut TestAppContext) {
        assert_eq!(textarea_scene(cx, "hidden").quads(), []);
    }

    #[gpui::test]
    fn an_invisible_textarea_keeps_its_size(cx: &mut TestAppContext) {
        let visible = textarea_scene(cx, "visible").probe.layouts.borrow()[&TEXTAREA].bounds;
        let hidden = textarea_scene(cx, "hidden").probe.layouts.borrow()[&TEXTAREA].bounds;

        assert_eq!(hidden, visible);
    }

    /// A root that holds an `input` with `visibility`, its size left to the control.
    fn input_bounds(cx: &mut TestAppContext, visibility: &str) -> gpui::Bounds<Pixels> {
        let mut tree = tree_of(&[]);
        let input = tree.create_node("input").unwrap();
        tree.append_child(0, input).unwrap();
        set_style(&mut tree, input, "visibility", visibility).unwrap();
        scene_of(cx, tree).probe.layouts.borrow()[&input].bounds
    }

    #[gpui::test]
    fn an_invisible_input_keeps_its_intrinsic_size(cx: &mut TestAppContext) {
        assert_eq!(input_bounds(cx, "hidden"), input_bounds(cx, "visible"));
    }

    #[gpui::test]
    fn an_invisible_input_paints_no_selection(cx: &mut TestAppContext) {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("input").unwrap();
        set_style(&mut tree, id, "width", 100.0).unwrap();
        set_style(&mut tree, id, "visibility", "hidden").unwrap();
        let probe = probe_of(tree);
        probe.text_controls.borrow_mut().insert(
            id,
            inca_document::TextControlState::with_text("aaaa", 1, 3, &[]),
        );
        let mut scene = BarScene::with_probe(cx, probe);
        let handle = scene.cx.update(|_, cx| cx.focus_handle());
        *scene.probe.focus.borrow_mut() = Some((id, handle.clone()));
        scene.cx.update(|window, cx| handle.focus(window, cx));
        scene.frame();

        assert_eq!(scene.quads(), []);
    }
}
