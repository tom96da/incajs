// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The popup of a `select`. The sizes and colors are measured in Chromium 153.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, DispatchPhase, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, MouseDownEvent, MouseUpEvent, Pixels, Position, ScrollHandle,
    Style, Window, div, point, px, rgb, size,
};
use inca_node::tree::NodeId;
use inca_style::spec::{PopupSpec, WheelAxes};

use super::popup_rows::RowHeights;
use super::wheel::PopupScrolled;
use crate::event_sink::{EventSink, mouse_down_payload, mouse_up_payload};
use crate::pointer::{restored_down, restored_up};
use crate::scrollbar::{Scrollbars, gutter_of, popup_scrollbar};

/// The rows a popup shows at once.
const MAX_ROWS: usize = 20;

/// The frame of a popup and its fill.
const FRAME: u32 = 0x76_7676;
const FILL: u32 = 0xef_efef;

/// The scroll position that shows the span from `start` to `end` in a view of `view` height,
/// moving from `scroll` by the least distance.
fn scrolled_to(scroll: Pixels, start: Pixels, end: Pixels, view: Pixels) -> Pixels {
    if start < scroll {
        start
    } else if end > scroll + view {
        end - view
    } else {
        scroll
    }
}

/// The popup of a `select`, over an absolute box that covers its border box.
pub(super) struct Popup<E> {
    pub(super) select: NodeId,
    pub(super) spec: PopupSpec,
    pub(super) border: Pixels,
    pub(super) mode: Scrollbars,
    pub(super) dispatch: E,
}

/// What a popup keeps from one frame to the next.
#[derive(Default)]
struct Shown {
    handle: ScrollHandle,
    /// The highlight that the view was last scrolled for.
    seen: Rc<Cell<Option<NodeId>>>,
    view: Pixels,
    /// The highlighted option and where its row started.
    row: Option<(NodeId, Pixels)>,
}

impl<E: EventSink + Clone + 'static> Popup<E> {
    /// The frame, at least `width` and at most `widest`, the rows in a column that `handle`
    /// scrolls to `view` height, and their scrollbar. Every mouse input over it stops here.
    fn list(
        &self,
        handle: &ScrollHandle,
        width: Pixels,
        widest: Pixels,
        view: Pixels,
        heights: RowHeights,
        seen: &Rc<Cell<Option<NodeId>>>,
    ) -> AnyElement {
        let total = heights.total(&self.spec.rows);
        let select = self.select;
        let wheel = handle.clone();
        let overflows = total > view;
        let axes = WheelAxes {
            x: false,
            y: overflows,
        };
        let strip = gutter_of(axes, self.mode).width;
        let bar = overflows.then(|| popup_scrollbar::<E>(select, handle.clone(), self.mode));
        let mut frame = div();
        // Every button, the Back and Forward ones included.
        frame
            .interactivity()
            .on_any_mouse_up(|_, _, cx| cx.stop_propagation());
        frame
            .debug_selector(move || format!("popup-{select}"))
            .occlude()
            .border_1()
            .border_color(rgb(FRAME))
            .bg(rgb(FILL))
            // A minimum width wins over a maximum one.
            .min_w(width.min(widest))
            .max_w(widest)
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .on_mouse_move(|_, _, cx| cx.stop_propagation())
            .on_scroll(move |event, window, cx| {
                let delta = event.delta.pixel_delta(window.line_height()).y;
                let y = (wheel.offset().y + delta)
                    .min(Pixels::ZERO)
                    .max((view - total).min(Pixels::ZERO));
                wheel.set_offset(point(Pixels::ZERO, y));
                // A popup with no bar would leave the id behind.
                if total > view {
                    cx.default_global::<PopupScrolled>().0.insert(select);
                }
                window.refresh();
                cx.stop_propagation();
            })
            .child(
                div()
                    .id(ElementId::NamedInteger("select-rows".into(), select.into()))
                    .flex()
                    .flex_col()
                    .h(view)
                    .pr(strip)
                    .overflow_hidden()
                    .track_scroll(handle)
                    .children(
                        self.spec
                            .rows
                            .iter()
                            .map(|row| self.row(row, heights.of(row), seen)),
                    ),
            )
            .children(bar)
            .into_any_element()
    }
}

impl<E: EventSink + Clone + 'static> Element for Popup<E> {
    type RequestLayoutState = ();
    /// The box of the drawn list.
    type PrepaintState = Bounds<Pixels>;

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::NamedInteger(
            "select-popup".into(),
            self.select.into(),
        ))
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
        let mut style = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        let out = -self.border;
        style.inset.top = out.into();
        style.inset.right = out.into();
        style.inset.bottom = out.into();
        style.inset.left = out.into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Bounds<Pixels> {
        let id = id.expect("an element with an id gets a global id");
        let rows = &self.spec.rows;
        let heights = RowHeights::new(window);
        let total = heights.total(rows);
        let most = heights.total(&rows[..rows.len().min(MAX_ROWS)]);
        let viewport = window.viewport_size();
        let frame = px(2.0);
        let below = viewport.height - bounds.bottom() - frame;
        let above = bounds.top() - frame;
        let opens_above = most > below && above > below;
        let view = most
            .min(if opens_above { above } else { below })
            .max(Pixels::ZERO);

        let highlighted = self.spec.highlighted;
        // `seen` is the last highlight shown, or the one the pointer is on, which scrolls nothing
        // while the view keeps its height. A highlight whose row moved is scrolled to again.
        let (handle, seen) = window.with_element_state(id, |state, _| {
            let Shown {
                handle,
                seen,
                view: last_view,
                row: last_row,
            } = state.unwrap_or_default();
            let mut scroll = -handle.offset().y;
            let row = rows
                .iter()
                .position(|row| Some(row.id) == highlighted)
                .map(|index| (index, heights.total(&rows[..index])));
            let at = highlighted.zip(row.map(|(_, start)| start));
            let moved = last_row
                .zip(at)
                .is_some_and(|((was, from), (id, to))| was == id && from != to);
            if (seen.get() != highlighted || last_view != view || moved)
                && let Some((index, start)) = row
            {
                scroll = scrolled_to(scroll, start, start + heights.of(&rows[index]), view);
            }
            seen.set(highlighted);
            let scroll = scroll.min(total - view).max(Pixels::ZERO);
            handle.set_offset(point(Pixels::ZERO, -scroll));
            let shown = Shown {
                handle: handle.clone(),
                seen: seen.clone(),
                view,
                row: at,
            };
            ((handle, seen), shown)
        });

        let mut end = Pixels::ZERO;
        let shown = rows
            .iter()
            .take_while(|row| {
                end += heights.of(row);
                end <= view
            })
            .count();
        self.dispatch.popup_rows(self.select, shown);

        let mut list = self.list(
            &handle,
            bounds.size.width,
            viewport.width,
            view,
            heights,
            &seen,
        );
        let drawn = list.layout_as_root(
            size(AvailableSpace::MinContent, AvailableSpace::MinContent),
            window,
            cx,
        );
        let y = if opens_above {
            bounds.top() - drawn.height
        } else {
            bounds.bottom()
        };
        let origin = point(
            bounds
                .left()
                .min(viewport.width - drawn.width)
                .max(Pixels::ZERO),
            y.min(viewport.height - drawn.height).max(Pixels::ZERO),
        );
        window.defer_draw(list, origin, 1, None);
        Bounds::new(origin, drawn)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        list: &mut Bounds<Pixels>,
        window: &mut Window,
        _: &mut App,
    ) {
        let (list, dispatch) = (*list, self.dispatch.clone());
        // Capture phase and no hit test: the frame and the bar stop the press and the release,
        // and the bar's hit box hides the frame's.
        let pressed = dispatch.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && list.contains(&event.position) {
                let event = restored_down(event, cx);
                pressed.popup_pressed(&mouse_down_payload(&event), window, cx);
            }
        });
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && list.contains(&event.position) {
                let event = restored_up(event, cx);
                dispatch.popup_released(&mouse_up_payload(&event), window, cx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::unwrap_used)]

    use gpui::{TestAppContext, px};
    use inca_node::tree::NodeId;
    use inca_style::set_style;
    use inca_test_macros::gpui_cases;

    use crate::Scrollbars;
    use crate::pointer::mouse_target;
    use crate::tests::*;

    #[gpui::test]
    fn a_popup_opens_below_the_select_out_of_flow(cx: &mut TestAppContext) {
        let sibling = |open_it: bool| {
            let mut tree = select_page(&[("height", "20px")], &[], &LABELS);
            let next = tree.create_node("div").unwrap();
            set_style(&mut tree, next, "height", "10px").unwrap();
            tree.append_child(0, next).unwrap();
            if open_it {
                open_popup(&mut tree, None);
            }
            (tree, next)
        };
        let (closed_tree, next) = sibling(false);
        let closed = scene_of(cx, closed_tree).probe.layouts.borrow()[&next].bounds;
        let mut opened = scene_of(cx, sibling(true).0);
        let frame = select_box(&opened);
        let popup = drawn(&mut opened, "popup-1").unwrap();

        assert_eq!(opened.probe.layouts.borrow()[&next].bounds, closed);
        assert_eq!(popup.origin, frame.bottom_left());
        // Two rows of 26px and the frame, past the 20px root.
        assert_eq!(popup.size.height, px(54.));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::wider_than_its_labels("300px", &["a"], true)]
    #[case::narrower_than_a_label("40px", &["a much longer label"], false)]
    fn a_popup_is_as_wide_as_the_select_or_its_widest_row(
        cx: &mut TestAppContext,
        width: &str,
        labels: &[&str],
        same: bool,
    ) {
        let mut tree = select_page(&[], &[("width", width)], labels);
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);
        let frame = select_box(&scene);
        let popup = drawn(&mut scene, "popup-1").unwrap();

        assert_eq!(popup.left(), frame.left());
        assert_eq!(popup.size.width == frame.size.width, same);
        assert!(popup.size.width >= frame.size.width);
    }

    /// An open popup of 40 options, the `highlighted`th of which is highlighted.
    fn long(cx: &mut TestAppContext, top: &str, highlighted: NodeId) -> BarScene {
        let labels = ["o"; 40];
        let mut tree = select_page(&[("padding_top", top)], &[], &labels);
        open_popup(&mut tree, Some(2 + highlighted));
        scene_of(cx, tree)
    }

    #[gpui::test]
    fn a_long_popup_shows_its_highlighted_row_among_20(cx: &mut TestAppContext) {
        let mut scene = long(cx, "0px", 30);
        let popup = drawn(&mut scene, "popup-1").unwrap();
        let row = drawn(&mut scene, "popup-row-32").unwrap();

        assert_eq!(popup.size.height, px(522.));
        assert_eq!(row.bottom(), popup.bottom() - px(1.));
        assert_eq!(scene.probe.popups.borrow().last(), Some(&("rows", 20)));
    }

    #[gpui::test]
    fn a_popup_with_more_room_above_opens_above(cx: &mut TestAppContext) {
        let height = cx
            .add_empty_window()
            .update(|window, _| window.viewport_size().height);
        let top = format!("{}px", f32::from(height) - 40.);
        let mut scene = long(cx, &top, 0);
        let frame = select_box(&scene);
        let popup = drawn(&mut scene, "popup-1").unwrap();

        assert_eq!(popup.bottom(), frame.top());
    }

    #[gpui::test]
    fn the_wheel_over_a_popup_scrolls_the_popup_alone(cx: &mut TestAppContext) {
        let mut scene = long(cx, "0px", 0);
        let popup = drawn(&mut scene, "popup-1").unwrap();
        let first = drawn(&mut scene, "popup-row-2").unwrap();
        let at = (f32::from(popup.center().x), f32::from(popup.center().y));

        scene.wheel(at, -48.);

        let scrolled = drawn(&mut scene, "popup-row-2").unwrap();
        assert_eq!(first.top() - scrolled.top(), px(48.));
        assert_eq!(scene.events(), []);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::over_the_popup(true, 1)]
    #[case::outside(false, 0)]
    fn a_press_is_reported_to_the_popup_only_over_it(
        cx: &mut TestAppContext,
        over: bool,
        want: usize,
    ) {
        let mut tree = select_page(&[], &[], &LABELS);
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);
        let popup = drawn(&mut scene, "popup-1").unwrap();
        let x = if over {
            popup.left() + px(0.5)
        } else {
            popup.right() + px(50.)
        };

        scene.press(
            (f32::from(x), f32::from(popup.center().y)),
            gpui::MouseButton::Left,
        );

        let popups = scene.probe.popups.borrow();
        assert_eq!(
            popups.iter().filter(|call| call.0 == "pressed").count(),
            want
        );
    }

    #[gpui::test]
    fn a_popup_at_the_end_of_the_window_stays_inside_it(cx: &mut TestAppContext) {
        let width = cx
            .add_empty_window()
            .update(|window, _| window.viewport_size().width);
        let left = format!("{}px", f32::from(width) - 40.);
        let mut tree = select_page(&[("padding_left", &left)], &[], &["a much longer label"]);
        set_style(&mut tree, 1, "width", "20px").unwrap();
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);
        let popup = drawn(&mut scene, "popup-1").unwrap();

        assert_eq!(popup.right(), width);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::overlay(Scrollbars::Overlay, 0.)]
    #[case::classic(Scrollbars::Classic, 15.)]
    fn dragging_the_thumb_of_a_popup_only_scrolls_it(
        cx: &mut TestAppContext,
        mode: Scrollbars,
        strip: f32,
    ) {
        let mut tree = select_page(&[], &[], &["o"; 40]);
        open_popup(&mut tree, None);
        let mut scene = BarScene::new(cx, mode, tree);
        let popup = drawn(&mut scene, "popup-1").unwrap();
        let first = drawn(&mut scene, "popup-row-2").unwrap();
        // 1px of frame on each side.
        assert_eq!(popup.right() - first.right(), px(1. + strip));
        let at = (f32::from(popup.right()) - 5., f32::from(popup.top()) + 10.);

        scene.move_to(at);
        scene.press(at, gpui::MouseButton::Left);
        assert_eq!(scene.cx.update(|_, cx| mouse_target(cx)), None);
        scene.drag_to((at.0, at.1 + 100.));
        scene.frame();
        let scrolled = drawn(&mut scene, "popup-row-2").unwrap();
        let row = drawn(&mut scene, "popup-row-12").unwrap().center();
        let over_row = (f32::from(row.x), f32::from(row.y));
        scene.drag_to(over_row);
        scene.release(over_row, gpui::MouseButton::Left);

        assert!(scrolled.top() < first.top() - px(100.));
        let popups = scene.probe.popups.borrow();
        assert!(popups.iter().all(|call| call.0 != "choose"));
        assert_eq!(scene.events(), []);
        assert_eq!(*scene.probe.bars.borrow(), []);
    }

    #[gpui::test]
    fn a_release_on_the_bar_of_a_popup_reaches_no_node(cx: &mut TestAppContext) {
        let mut tree = select_page(&[], &[], &["o"; 40]);
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);
        let popup = drawn(&mut scene, "popup-1").unwrap();
        let row = drawn(&mut scene, "popup-row-3").unwrap().center();
        let bar = (f32::from(popup.right()) - 5., f32::from(row.y));

        let frame = select_box(&scene).center();

        // The press of the drag from the `select` that opened the popup.
        scene.press(
            (f32::from(frame.x), f32::from(frame.y)),
            gpui::MouseButton::Left,
        );
        let pressed = scene.events();
        scene.release(bar, gpui::MouseButton::Left);

        assert_eq!(scene.events(), pressed);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::plain_select("visible")]
    #[case::select_with_a_bar_of_its_own("auto")]
    fn the_wheel_over_a_popup_shows_its_hidden_thumb_again(
        cx: &mut TestAppContext,
        overflow: &str,
    ) {
        let mut tree = select_page(&[], &[("overflow_y", overflow)], &["o"; 40]);
        open_popup(&mut tree, Some(2));
        let mut scene = scene_of(cx, tree);
        let popup = drawn(&mut scene, "popup-1").unwrap();
        let at = (f32::from(popup.center().x), f32::from(popup.center().y));
        let thumbs = |scene: &mut BarScene| {
            let color = gpui::Background::from(gpui::rgb(0x8d_8d8d));
            let quads = scene.cx.update(|window, _| window.painted_quads());
            quads.iter().filter(|quad| quad.background == color).count()
        };
        scene
            .cx
            .executor()
            .advance_clock(std::time::Duration::from_secs(1));
        scene.cx.run_until_parked();
        scene.frame();
        assert_eq!(thumbs(&mut scene), 0);

        scene.wheel(at, -48.);

        assert_eq!(thumbs(&mut scene), 1);
    }

    #[gpui::test]
    fn a_popup_that_does_not_overflow_reserves_no_strip(cx: &mut TestAppContext) {
        let mut tree = select_page(&[], &[], &LABELS);
        open_popup(&mut tree, None);
        let mut scene = BarScene::new(cx, Scrollbars::Classic, tree);
        let popup = drawn(&mut scene, "popup-1").unwrap();
        let row = drawn(&mut scene, "popup-row-2").unwrap();

        assert_eq!(popup.right() - row.right(), px(1.));
    }

    #[gpui::test]
    fn a_popup_in_a_large_font_still_counts_20_rows(cx: &mut TestAppContext) {
        let mut tree = select_page(&[], &[("text_size", "32px")], &["o"; 40]);
        open_popup(&mut tree, Some(2 + 30));
        let mut scene = scene_of(cx, tree);
        let popup = drawn(&mut scene, "popup-1").unwrap();
        let row = drawn(&mut scene, "popup-row-32").unwrap();

        assert_eq!(row.bottom(), popup.bottom() - px(1.));
        assert_eq!(scene.probe.popups.borrow().last(), Some(&("rows", 20)));
    }

    /// Moves the highlight of the open popup to `option`, then draws.
    fn highlight(scene: &mut BarScene, option: NodeId) {
        open_popup(&mut scene.probe.tree.borrow_mut(), Some(option));
        scene.frame();
    }

    #[gpui::test]
    fn a_highlight_moved_above_the_view_is_scrolled_to(cx: &mut TestAppContext) {
        let mut scene = long(cx, "0px", 30);

        highlight(&mut scene, 2 + 5);

        let popup = drawn(&mut scene, "popup-1").unwrap();
        let row = drawn(&mut scene, "popup-row-7").unwrap();
        assert_eq!(row.top(), popup.top() + px(1.));
    }

    #[gpui::test]
    fn a_highlight_the_pointer_moves_does_not_scroll(cx: &mut TestAppContext) {
        let mut scene = long(cx, "0px", 0);
        let popup = drawn(&mut scene, "popup-1").unwrap();
        // Left of the bar, which the wheel shows.
        let at = (f32::from(popup.left()) + 5., f32::from(popup.bottom()) - 5.);
        // The 21st row, node 22, shows its top 10px.
        scene.wheel(at, -10.);
        let cut = drawn(&mut scene, "popup-row-22").unwrap();

        scene.move_to(at);
        highlight(&mut scene, 22);

        assert_eq!(drawn(&mut scene, "popup-row-22").unwrap(), cut);
    }

    #[gpui::test]
    fn a_navigate_button_over_a_popup_reaches_no_node(cx: &mut TestAppContext) {
        let mut tree = select_page(&[], &[], &LABELS);
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);
        let popup = drawn(&mut scene, "popup-1").unwrap();
        let row = drawn(&mut scene, "popup-row-3").unwrap().center();
        let over_row = (f32::from(row.x), f32::from(row.y));
        let over_frame = (f32::from(popup.left()) + 0.5, f32::from(row.y));
        let back = gpui::MouseButton::Navigate(gpui::NavigationDirection::Back);

        scene.press(over_row, back);
        scene.release(over_row, back);
        scene.press(over_frame, back);
        scene.move_to(over_frame);
        scene.release(over_frame, back);

        assert_eq!(scene.events(), []);
        let popups = scene.probe.popups.borrow();
        assert!(popups.iter().all(|call| call.0 != "choose"));
    }

    #[gpui::test]
    fn a_popup_leaves_an_ancestor_that_clips(cx: &mut TestAppContext) {
        let root = [("height", "20px"), ("overflow", "hidden")];
        let mut tree = select_page(&root, &[], &LABELS);
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);
        let row = drawn(&mut scene, "popup-row-3").unwrap().center();
        assert!(row.y > px(20.));

        scene.move_to((f32::from(row.x), f32::from(row.y)));

        let popups = scene.probe.popups.borrow();
        assert!(popups.contains(&("highlight", 3)));
    }

    #[gpui::test]
    fn an_invisible_select_draws_no_popup(cx: &mut TestAppContext) {
        let mut tree = select_page(&[], &[("visibility", "hidden")], &LABELS);
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);

        assert_eq!(drawn(&mut scene, "popup-1"), None);
    }

    #[gpui::test]
    fn a_popup_whose_view_shrinks_keeps_its_highlighted_row_in_it(cx: &mut TestAppContext) {
        let mut scene = long(cx, "0px", 30);
        let width = scene.cx.update(|window, _| window.viewport_size().width);

        scene.cx.simulate_resize(gpui::size(width, px(300.)));
        scene.cx.run_until_parked();
        scene.frame();

        let popup = drawn(&mut scene, "popup-1").unwrap();
        let row = drawn(&mut scene, "popup-row-32").unwrap();
        assert_eq!(row.bottom(), popup.bottom() - px(1.));
    }

    #[gpui::test]
    fn a_popup_follows_its_highlighted_row_when_the_options_are_reordered(cx: &mut TestAppContext) {
        let mut scene = long(cx, "0px", 0);
        scene.probe.tree.borrow_mut().append_child(1, 2).unwrap();
        scene.frame();

        let popup = drawn(&mut scene, "popup-1").unwrap();
        let row = drawn(&mut scene, "popup-row-2").unwrap();
        assert_eq!(row.bottom(), popup.bottom() - px(1.));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::long_label("300px", 1000)]
    #[case::wide_select("5000px", 1)]
    fn a_popup_is_no_wider_than_the_window(cx: &mut TestAppContext, width: &str, length: usize) {
        let label = "w".repeat(length);
        let mut tree = select_page(&[], &[("width", width)], &[&label]);
        open_popup(&mut tree, None);
        let mut scene = scene_of(cx, tree);
        let viewport = scene.cx.update(|window, _| window.viewport_size().width);
        let popup = drawn(&mut scene, "popup-1").unwrap();
        let row = drawn(&mut scene, "popup-row-2").unwrap();

        assert_eq!((popup.left(), popup.right()), (px(0.), viewport));
        assert_eq!(row.right(), viewport - px(1.));
    }
}
