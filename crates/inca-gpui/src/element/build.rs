// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui::prelude::*;
use gpui::{AnyElement, Bounds, ElementId, Pixels, Point, ScrollHandle, SharedString, Size, div};

use super::children::{has_bar, record_children, rendered_children};
use super::input::InputElement;
use super::outline::outlined;
use super::range::{self, RangeElement};
use super::select;
use super::style::{apply_style, clip_scroll_axes, content_max_of, padding_of, reserve_gutter};
use super::textarea::TextAreaElement;
use super::textarea_size::TextAreaSizer;
use super::toggle::{ToggleElement, sizer};
use super::unpainted::painted_if_visible;
use super::wheel::{scroll_anchor, wire_scroll};
use crate::a11y::{A11yFrame, FrameEnd, Links, SilentText, expose};
use crate::event_sink::EventSink;
use crate::pointer::{
    mark_mouse_target, pointer_tracker, root_keys, wire_focus, wire_hover, wire_modifier_keys,
};
use crate::scrollbar::{Scrollbars, gutter_of, scrollbar};
use inca_node::tree::NodeId;
#[cfg(any(test, feature = "test-support"))]
use inca_node::tree::VirtualTree;
#[cfg(any(test, feature = "test-support"))]
use inca_style::StyleCache;
#[cfg(any(test, feature = "test-support"))]
use inca_style::spec::build_spec;
use inca_style::spec::{ElementSpec, ElementTag, LengthSpec};
use std::rc::Rc;

/// The selector `build_element` gives the container with this id.
#[must_use]
fn debug_selector(id: NodeId) -> String {
    format!("node-{id}")
}

/// What the whole walk of a frame builds with.
// Shared between `gpui` closures. No borrow spans a call into the event sink.
#[allow(clippy::disallowed_types)]
#[derive(Clone, Copy)]
struct Walk<'a> {
    track: bool,
    mode: Scrollbars,
    /// Given while assistive technology is active.
    a11y: Option<(&'a A11yFrame<'a>, &'a Rc<std::cell::RefCell<Links>>)>,
}

/// Recursively converts an [`ElementSpec`] into a real `gpui` [`AnyElement`].
///
/// With `a11y`, every container has an id, and every node with a platform node is exposed.
///
/// With `track`, every non-inert, visible container reports itself as the mouse target,
/// which gives it a hitbox, and reports its hover state through `on_hover`,
/// which needs a `gpui` `ElementId` (`.id()`). A scroll container gets an id too, since
/// `gpui` keeps its scroll offset in element state.
///
/// Every container carries the selector [`debug_selector`] names, a no-op
/// outside test builds, so a test can look its computed bounds up by
/// [`NodeId`].
///
/// The top element (`root`) also carries the pointer tracker and the key
/// listeners. A scroll container with a handle reserves the
/// width of its bars as `mode` says and draws them.
fn build_element_inner<E: EventSink + Clone + 'static>(
    spec: &ElementSpec,
    dispatch: &E,
    root: bool,
    walk: Walk,
) -> AnyElement {
    let Walk { track, mode, a11y } = walk;
    match &spec.tag {
        ElementTag::Text(content) => {
            let content = SharedString::from(content);
            match a11y.filter(|(frame, _)| frame.tree.node(spec.id).is_some()) {
                Some((frame, _)) => {
                    let id = ElementId::Integer(u64::from(spec.id));
                    let text = gpui::Text::new(id, content);
                    if frame.tree.is_silenced(spec.id) {
                        painted_if_visible(spec, SilentText(text))
                    } else {
                        painted_if_visible(spec, text)
                    }
                }
                None => painted_if_visible(spec, content),
            }
        }
        ElementTag::Container
        | ElementTag::TextControl { .. }
        | ElementTag::Toggle(_)
        | ElementTag::Range(_)
        | ElementTag::Select(_) => {
            let id = spec.id;
            let handle = spec
                .style
                .is_scroll_container()
                .then(|| dispatch.scroll_handle(id))
                .flatten();
            let element = div().debug_selector(move || debug_selector(id));
            // Before `.id()`: only `Div` has the listener.
            let trailing = usize::from(has_bar(spec, handle.as_ref()));
            let element = record_children(
                element,
                spec,
                handle.clone(),
                dispatch.clone(),
                mode,
                trailing,
            );

            let element = element.when(root, |el| {
                wire_modifier_keys(root_keys(el, dispatch.clone()), dispatch)
            });

            let hover = track && !spec.inert && spec.visible;
            let built = if spec.style.is_scroll_container() || hover || a11y.is_some() {
                let element = element.id(ElementId::Integer(u64::from(id)));
                let element = wire_focus(element, dispatch, id);
                let element = wire_scroll(element, handle.clone(), spec, root, dispatch);
                let element = wire_hover(element, hover.then_some(dispatch), id);
                let mut element =
                    element.when(hover, |el| mark_mouse_target(el, id, dispatch.clone()));
                if let Some((frame, links)) = a11y {
                    element = expose(element, spec, frame, links, dispatch);
                }
                finish_container(element, spec, dispatch, root, walk, handle)
            } else {
                finish_container(
                    wire_focus(element, dispatch, id),
                    spec,
                    dispatch,
                    root,
                    walk,
                    None,
                )
            };
            outlined(spec, built)
        }
    }
}

/// Applies `spec`'s style and children to a container, whichever kind of
/// element it turned out to be. The top element (`root`) also carries the
/// pointer tracker, as its first child. A scroll
/// container carries its scroll anchor after the tracker and before the
/// children, and its bar element after the children when it has a `handle` and
/// an axis that scrolls.
fn finish_container<E>(
    mut element: E,
    spec: &ElementSpec,
    dispatch: &(impl EventSink + Clone + 'static),
    root: bool,
    walk: Walk,
    handle: Option<ScrollHandle>,
) -> AnyElement
where
    E: Styled + ParentElement + IntoElement + 'static,
{
    let Walk { track, mode, .. } = walk;
    apply_style(element.style(), &spec.style, spec.visible, root);
    // The pointer tracker and the root's listener apply the wheel step of a tracked container.
    if handle.is_some() {
        clip_scroll_axes(element.style());
    }
    let bar = has_bar(spec, handle.as_ref());
    let gutter = if bar {
        gutter_of(spec.style.scroll_keyword_axes(), mode)
    } else {
        Size::default()
    };
    if bar {
        reserve_gutter(element.style(), &spec.style, gutter);
    }
    if root {
        element = element.child(pointer_tracker(spec.id, dispatch.clone()));
    }
    if spec.style.is_scroll_container() {
        element = element.child(scroll_anchor(&spec.style));
    }
    if let ElementTag::TextControl {
        placeholder,
        editable,
        text,
        password,
        size,
    } = &spec.tag
    {
        element = match size {
            None => element.child(painted_if_visible(
                spec,
                InputElement::new(
                    spec.id,
                    placeholder.clone().into(),
                    *editable,
                    *text,
                    *password,
                    dispatch.clone(),
                ),
            )),
            Some(size) => {
                let width_set = matches!(spec.style.width, Some(LengthSpec::Px(_)));
                let height_set = matches!(spec.style.height, Some(LengthSpec::Px(_)));
                let padding = padding_of(&spec.style, gutter);
                element
                    .child(TextAreaSizer::new(
                        *size,
                        width_set,
                        height_set,
                        gutter.width,
                        content_max_of(&spec.style, &padding),
                    ))
                    .child(painted_if_visible(
                        spec,
                        TextAreaElement::new(
                            spec.id,
                            placeholder.clone().into(),
                            *editable,
                            padding,
                            gutter.height,
                            dispatch.clone(),
                        ),
                    ))
            }
        };
    }
    if let ElementTag::Toggle(toggle) = spec.tag {
        element = element
            .child(sizer())
            .child(painted_if_visible(spec, ToggleElement::new(toggle)));
    }
    if let ElementTag::Range(range) = spec.tag {
        let padding = padding_of(&spec.style, gutter);
        element = element.child(range::sizer()).child(painted_if_visible(
            spec,
            RangeElement::new(spec.id, range, padding),
        ));
    }
    if let ElementTag::Select(select) = &spec.tag {
        element = select::contents(element, spec, select, dispatch, mode);
    }
    for child in rendered_children(spec) {
        element = element.child(build_element_inner(child, dispatch, false, walk));
    }
    if let Some(handle) = handle.filter(|_| bar) {
        element = element.child(scrollbar(spec, handle, mode, dispatch.clone(), track, root));
    }
    match &spec.tag {
        ElementTag::Select(select) if select.fit_width => select::fitted(element, spec, select),
        _ => element.into_any_element(),
    }
}

/// The laid-out box of a node, as the last drawn frame placed it.
///
/// `bounds` is the border box in window coordinates, after the scrolling of every ancestor.
/// A node inside a scrolled container is therefore reported where it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodeLayout {
    /// The border box.
    pub bounds: Bounds<Pixels>,
    /// The border width, the same on all four sides. 0 when the node has no
    /// border and for text.
    pub border: Pixels,
    /// The scroll offset (positive) the parent applied to `bounds`. Adding it
    /// back gives the box as laid out before scrolling.
    pub scroll: Point<Pixels>,
    /// The strip each bar that reserves width takes inside the border: `width` for the vertical
    /// bar and `height` for the horizontal bar. 0 on an axis with no such bar.
    /// [`NodeLayout::client_rect`] leaves the strips out.
    pub gutter: Size<Pixels>,
}

/// Recursively converts an [`ElementSpec`] into a real `gpui` [`AnyElement`]. Input on the
/// containers dispatches through `dispatch` (any type implementing this crate's [`EventSink`]
/// trait). A scroll container draws its scrollbars as `mode` says. `a11y` is given while
/// assistive technology is active.
// Shared between `gpui` closures. No borrow spans a call into the event sink.
#[allow(clippy::disallowed_types)]
#[must_use]
pub fn build_element<E: EventSink + Clone + 'static>(
    spec: &ElementSpec,
    dispatch: &E,
    mode: Scrollbars,
    a11y: Option<&A11yFrame>,
) -> AnyElement {
    let walk = Walk {
        track: dispatch.tracks_pointer(),
        mode,
        a11y: None,
    };
    let Some(frame) = a11y else {
        return build_element_inner(spec, dispatch, true, walk);
    };
    let links = Rc::new(std::cell::RefCell::new(Links::new(spec, frame.tree)));
    let walk = Walk {
        a11y: Some((frame, &links)),
        ..walk
    };
    FrameEnd {
        child: build_element_inner(spec, dispatch, true, walk),
        ids: Rc::clone(&frame.ids),
        links,
    }
    .into_any_element()
}

/// Composes [`build_spec`] and [`build_element`]: builds `root` and its whole subtree from
/// `tree` into a real `gpui` element. `None` if `root` doesn't resolve.
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub fn render_tree<E: EventSink + Clone + 'static>(
    tree: &VirtualTree,
    cache: &StyleCache,
    root: NodeId,
    dispatch: &E,
    mode: Scrollbars,
    a11y: Option<&A11yFrame>,
) -> Option<AnyElement> {
    dispatch.clear_layout();
    build_spec(tree, cache, root).map(|spec| build_element(&spec, dispatch, mode, a11y))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::{num as n, text as s, *};
    use gpui::{
        Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
    };
    use inca_node::AttributeValue;
    use inca_style::set_style;
    use inca_test_macros::gpui_cases;

    fn row() -> [(&'static str, AttributeValue); 4] {
        [
            ("display", s("flex")),
            ("flex_direction", s("row")),
            ("width", n(200.)),
            ("height", n(50.)),
        ]
    }

    /// How far a wheel `delta` over a 100x100 container with `props`
    /// moves its 300x300 child, without a dispatcher.
    fn content_shift(
        cx: &mut TestAppContext,
        props: &[(&str, &str)],
        delta: Point<Pixels>,
    ) -> Point<Pixels> {
        let mut tree = VirtualTree::new();
        let root = tree.create_node("div").unwrap();
        let child = tree.create_node("div").unwrap();
        set_style(&mut tree, root, "width", 100.0).unwrap();
        set_style(&mut tree, root, "height", 100.0).unwrap();
        for (key, value) in props {
            set_style(&mut tree, root, *key, *value).unwrap();
        }
        set_style(&mut tree, child, "width", 300.0).unwrap();
        set_style(&mut tree, child, "height", 300.0).unwrap();
        tree.append_child(root, child).unwrap();

        let window = cx.add_window(|_, _| ProbeView(probe_of(tree)));
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.simulate_event(ScrollEvent {
            position: point(px(10.), px(10.)),
            delta: ScrollDelta::Pixels(delta),
            ..Default::default()
        });
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
        let container = cx.debug_bounds("node-0").unwrap();
        let content = cx.debug_bounds("node-1").unwrap();
        content.origin - container.origin
    }

    /// Draws an outer and an inner scroll container at `scale`, scrolled
    /// by `outer` and `inner`, and returns the leaf's recorded y.
    fn nested_leaf_y(cx: &mut TestAppContext, scale: f32, outer: f32, inner: f32) -> Pixels {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 100., 100.);
        set_style(&mut tree, root, "overflow_y", "scroll").unwrap();
        let mid = boxed(&mut tree, Some(root), 100., 300.);
        set_style(&mut tree, mid, "overflow_y", "scroll").unwrap();
        let leaf = boxed(&mut tree, Some(mid), 100., 600.);
        let (probe, window) = mounted(cx, tree);
        cx.simulate_window_scale_factor_change(window, scale);
        frame(cx, window);
        probe.handles.borrow()[&root].set_offset(point(px(0.), px(outer)));
        probe.handles.borrow()[&mid].set_offset(point(px(0.), px(inner)));
        frame(cx, window);
        probe.layouts.borrow()[&leaf].bounds.origin.y
    }

    #[gpui::test]
    fn container_with_fixed_size_lays_out_at_that_size(cx: &mut TestAppContext) {
        let mut tree = VirtualTree::new();
        let root = tree.create_node("div").unwrap();
        set_style(&mut tree, root, "width", 120.0).unwrap();
        set_style(&mut tree, root, "height", 80.0).unwrap();

        let cx = cx.add_empty_window();
        draw(cx, &tree, &probe());

        let bounds = cx
            .debug_bounds("node-0")
            .expect("the top element should be tagged with a debug selector");
        assert_eq!(bounds.size.width, px(120.0));
        assert_eq!(bounds.size.height, px(80.0));
    }

    #[gpui::test]
    fn text_leaf_renders_without_panicking(cx: &mut TestAppContext) {
        let mut tree = VirtualTree::new();
        let root = tree.create_node("#text").unwrap();
        tree.set_data(root, "hello").unwrap();

        let cx = cx.add_empty_window();
        draw(cx, &tree, &probe());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::input("input", false)]
    #[case::textarea("textarea", true)]
    fn a_text_control_builds_the_element_its_tag_size_says(
        cx: &mut TestAppContext,
        tag: &str,
        multiline: bool,
    ) {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 200., 100.);
        let control = tree.create_node(tag).unwrap();
        tree.append_child(root, control).unwrap();
        let probe = probe_of(tree);
        probe
            .text_controls
            .borrow_mut()
            .insert(control, lines_state("", 0, 0));
        let scene = BarScene::with_probe(cx, probe);
        let drawn = scene.probe.layouts_of_text_controls.borrow()[&control].multiline;
        assert_eq!(drawn, multiline);
    }

    #[gpui::test]
    fn padding_insets_the_child(cx: &mut TestAppContext) {
        let bounds = layout(
            cx,
            &[("width", n(200.)), ("height", n(100.)), ("padding", n(10.))],
            &[&[("width", n(50.)), ("height", n(30.))]],
        );
        assert_eq!(bounds[1].origin - bounds[0].origin, point(px(10.), px(10.)));
        assert_eq!(bounds[0].size, size(px(200.), px(100.)));
    }

    #[gpui::test]
    fn padding_grows_a_container_sized_by_its_content(cx: &mut TestAppContext) {
        let bounds = layout(
            cx,
            &[("padding_top", n(4.)), ("padding_bottom", n(6.))],
            &[&[("height", n(30.))]],
        );
        assert_eq!(bounds[0].size.height, px(40.));
    }

    #[gpui::test]
    fn a_negative_margin_pulls_the_child_out(cx: &mut TestAppContext) {
        let bounds = layout(
            cx,
            &[("width", n(200.)), ("height", n(100.))],
            &[&[
                ("width", n(50.)),
                ("height", n(30.)),
                ("margin_left", n(-5.)),
            ]],
        );
        assert_eq!(bounds[1].origin.x - bounds[0].origin.x, px(-5.));
    }

    #[gpui::test]
    fn margin_offsets_the_child(cx: &mut TestAppContext) {
        let bounds = layout(
            cx,
            &[("width", n(200.)), ("height", n(100.))],
            &[&[
                ("width", n(50.)),
                ("height", n(30.)),
                ("margin", n(2.)),
                ("margin_left", n(7.)),
                ("margin_top", n(3.)),
            ]],
        );
        assert_eq!(bounds[1].origin - bounds[0].origin, point(px(7.), px(3.)));
    }

    #[gpui::test]
    fn an_auto_margin_takes_the_free_space(cx: &mut TestAppContext) {
        let row = [
            ("display", s("flex")),
            ("flex_direction", s("row")),
            ("width", n(200.)),
            ("height", n(100.)),
        ];
        let pushed = layout(
            cx,
            &row,
            &[&[
                ("width", n(50.)),
                ("height", n(30.)),
                ("margin_left", s("auto")),
            ]],
        );
        assert_eq!(pushed[1].origin.x - pushed[0].origin.x, px(150.));
        let centered = layout(
            cx,
            &row,
            &[&[
                ("width", n(50.)),
                ("height", n(30.)),
                ("margin_x", s("auto")),
            ]],
        );
        assert_eq!(centered[1].origin.x - centered[0].origin.x, px(75.));
    }

    #[gpui::test]
    fn min_width_widens_and_min_height_heightens(cx: &mut TestAppContext) {
        let bounds = layout(
            cx,
            &[
                ("width", n(50.)),
                ("height", n(20.)),
                ("min_width", n(80.)),
                ("min_height", n(35.)),
            ],
            &[],
        );
        assert_eq!(bounds[0].size, size(px(80.), px(35.)));
    }

    #[gpui::test]
    fn max_width_narrows_and_max_height_shortens(cx: &mut TestAppContext) {
        let bounds = layout(
            cx,
            &[
                ("width", n(200.)),
                ("height", n(100.)),
                ("max_width", n(120.)),
                ("max_height", n(60.)),
            ],
            &[],
        );
        assert_eq!(bounds[0].size, size(px(120.), px(60.)));
    }

    #[gpui::test]
    fn flex_grow_fills_the_remaining_space(cx: &mut TestAppContext) {
        let bounds = layout(
            cx,
            &row(),
            &[
                &[("width", n(50.)), ("flex_grow", n(1.))],
                &[("width", n(50.))],
            ],
        );
        assert_eq!(bounds[1].size.width, px(150.));
        assert_eq!(bounds[2].size.width, px(50.));
        assert_eq!(bounds[2].origin.x - bounds[0].origin.x, px(150.));
    }

    #[gpui::test]
    fn two_flex_grow_siblings_beyond_the_limit_share_the_space_equally(cx: &mut TestAppContext) {
        let grow = [("flex_grow", s("1e999"))];
        let bounds = layout(cx, &row(), &[&grow, &grow]);
        assert_eq!(bounds[1].size.width, px(100.));
        assert_eq!(bounds[2].size.width, px(100.));
    }

    #[gpui::test]
    fn two_flex_shrink_siblings_beyond_the_limit_shrink_equally(cx: &mut TestAppContext) {
        let shrink = [("width", n(150.)), ("flex_shrink", s("1e999"))];
        let bounds = layout(cx, &row(), &[&shrink, &shrink]);
        assert_eq!(bounds[1].size.width, px(100.));
        assert_eq!(bounds[2].size.width, px(100.));
    }

    #[gpui::test]
    fn a_width_and_padding_beyond_the_length_limit_stay_finite(cx: &mut TestAppContext) {
        let huge = s("1e999px");
        let bounds = layout(
            cx,
            &[("display", s("flex"))],
            &[&[
                ("width", huge.clone()),
                ("padding_left", huge.clone()),
                ("padding_right", huge),
            ]],
        );
        assert_eq!(bounds[1].size.width, px(67_108_856.));
    }

    #[gpui::test]
    fn an_x_only_container_scrolls_along_x_without_a_dispatcher(cx: &mut TestAppContext) {
        let shift = content_shift(
            cx,
            &[("overflow_x", "scroll"), ("overflow_y", "hidden")],
            point(px(-50.), px(0.)),
        );
        assert_eq!(shift, point(px(-50.), px(0.)));
    }

    #[gpui::test]
    fn a_scroll_container_scrolls_without_a_dispatcher(cx: &mut TestAppContext) {
        let shift = content_shift(cx, &[("overflow_y", "scroll")], point(px(0.), px(-50.)));
        assert_eq!(shift, point(px(0.), px(-50.)));
    }

    #[gpui::test]
    fn the_parents_scroll_offset_moves_the_children(cx: &mut TestAppContext) {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 100., 100.);
        set_style(&mut tree, root, "overflow_y", "scroll").unwrap();
        let first = boxed(&mut tree, Some(root), 100., 300.);
        let second = boxed(&mut tree, Some(root), 100., 20.);
        let (probe, window) = mounted(cx, tree);
        frame(cx, window);
        assert_eq!(
            probe.layouts.borrow()[&first].bounds,
            rect(0., 0., 100., 300.)
        );
        probe.handles.borrow()[&root].set_offset(point(px(0.), px(-50.)));
        frame(cx, window);
        let layouts = probe.layouts.borrow();
        assert_eq!(layouts[&first].bounds, rect(0., -50., 100., 300.));
        assert_eq!(layouts[&second].bounds, rect(0., 250., 100., 20.));
    }

    #[gpui::test]
    fn a_hidden_container_ignores_the_wheel(cx: &mut TestAppContext) {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 100., 100.);
        set_style(&mut tree, root, "overflow_x", "hidden").unwrap();
        set_style(&mut tree, root, "overflow_y", "hidden").unwrap();
        let _child = boxed(&mut tree, Some(root), 100., 300.);
        let (probe, window) = mounted(cx, tree);
        frame(cx, window);
        let mut vcx = VisualTestContext::from_window(window, cx);
        vcx.simulate_event(ScrollEvent {
            position: point(px(10.), px(10.)),
            delta: ScrollDelta::Pixels(point(px(0.), px(-50.))),
            ..Default::default()
        });
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        let handle = probe.handles.borrow()[&root].clone();
        assert_eq!(handle.offset(), point(px(0.), px(0.)));
    }

    #[gpui::test]
    fn a_hidden_container_moves_its_content_by_a_script_offset(cx: &mut TestAppContext) {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 100., 100.);
        set_style(&mut tree, root, "overflow_x", "hidden").unwrap();
        set_style(&mut tree, root, "overflow_y", "hidden").unwrap();
        let child = boxed(&mut tree, Some(root), 100., 300.);
        let (probe, window) = mounted(cx, tree);
        frame(cx, window);
        let mut vcx = VisualTestContext::from_window(window, cx);
        let handle = probe.handles.borrow()[&root].clone();
        handle.set_offset(point(px(0.), px(-50.)));
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(handle.max_offset().y, px(200.));
        assert_eq!(
            probe.layouts.borrow()[&child].bounds,
            rect(0., -50., 100., 300.)
        );
    }

    #[gpui::test]
    fn a_bordered_scroll_range_ends_at_the_padding(cx: &mut TestAppContext) {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 400., 400.);
        let scroller = boxed(&mut tree, Some(root), 120., 100.);
        set_style(&mut tree, scroller, "padding", 10.0).unwrap();
        set_style(&mut tree, scroller, "border_width", 3.0).unwrap();
        set_style(&mut tree, scroller, "overflow", "scroll").unwrap();
        for _ in 0..2 {
            let child = boxed(&mut tree, Some(scroller), 300., 120.);
            set_style(&mut tree, child, "flex_shrink", 0.0).unwrap();
        }
        let (probe, window) = mounted(cx, tree);
        frame(cx, window);
        let handle = probe.handles.borrow()[&scroller].clone();
        assert_eq!(handle.max_offset(), point(px(206.), px(166.)));
    }

    #[gpui::test]
    fn the_scroll_range_holds_the_start_margins_of_the_first_child(cx: &mut TestAppContext) {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 400., 400.);
        let scroller = boxed(&mut tree, Some(root), 120., 100.);
        set_style(&mut tree, scroller, "padding", 10.0).unwrap();
        set_style(&mut tree, scroller, "overflow", "scroll").unwrap();
        let child = boxed(&mut tree, Some(scroller), 300., 240.);
        set_style(&mut tree, child, "margin_top", 7.0).unwrap();
        set_style(&mut tree, child, "margin_left", 7.0).unwrap();
        let (probe, window) = mounted(cx, tree);
        frame(cx, window);
        let handle = probe.handles.borrow()[&scroller].clone();
        assert_eq!(handle.max_offset(), point(px(207.), px(167.)));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::below_half(-50.4, -50.5)]
    #[case::quarter(-50.25, -50.)]
    #[case::three_quarters(-50.75, -50.5)]
    fn a_fractional_scroll_offset_is_snapped_to_the_device_pixel(
        cx: &mut TestAppContext,
        offset: f32,
        drawn: f32,
    ) {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 100., 100.);
        set_style(&mut tree, root, "overflow_y", "scroll").unwrap();
        let child = boxed(&mut tree, Some(root), 100., 300.);
        let (probe, window) = mounted(cx, tree);
        // The test window has a scale factor of 2, so the grid is 0.5px.
        frame(cx, window);
        probe.handles.borrow()[&root].set_offset(point(px(0.), px(offset)));
        frame(cx, window);
        assert_eq!(
            probe.layouts.borrow()[&child].bounds,
            rect(0., drawn, 100., 300.)
        );
    }

    #[gpui::test]
    fn nested_fractional_offsets_are_snapped_as_one_sum(cx: &mut TestAppContext) {
        // Drawn at the snap of the summed offset.
        assert_eq!(nested_leaf_y(cx, 2., -10.3, -10.3), px(-20.5));
        assert_eq!(nested_leaf_y(cx, 1., -10.3, -10.3), px(-21.));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::rounds_down(-50.4, -50.)]
    #[case::rounds_up(-50.6, -51.)]
    fn a_fractional_scroll_offset_snaps_to_whole_pixels_at_scale_one(
        cx: &mut TestAppContext,
        offset: f32,
        drawn: f32,
    ) {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 100., 100.);
        set_style(&mut tree, root, "overflow_y", "scroll").unwrap();
        let child = boxed(&mut tree, Some(root), 100., 300.);
        let (probe, window) = mounted(cx, tree);
        cx.simulate_window_scale_factor_change(window, 1.);
        frame(cx, window);
        probe.handles.borrow()[&root].set_offset(point(px(0.), px(offset)));
        frame(cx, window);
        assert_eq!(
            probe.layouts.borrow()[&child].bounds,
            rect(0., drawn, 100., 300.)
        );
    }

    #[gpui::test]
    fn a_container_without_a_dispatcher_reserves_no_strip(cx: &mut TestAppContext) {
        let mut tree = VirtualTree::new();
        let root = boxed(&mut tree, None, 100., 100.);
        set_style(&mut tree, root, "overflow", "scroll").unwrap();
        let child = tree.create_node("div").unwrap();
        set_style(&mut tree, child, "height", 30.0).unwrap();
        tree.append_child(root, child).unwrap();
        let window = cx.add_window(|_, _| ProbeView(probe_of(tree)));
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        assert_eq!(cx.debug_bounds("node-1").unwrap().size.width, px(100.));
    }
}
