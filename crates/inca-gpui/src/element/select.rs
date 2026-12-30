// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The drawing of a `select`. The sizes and colors are measured in Chromium 153.

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId,
    PathBuilder, Pixels, SharedString, TextRun, Window, canvas, div, point, px,
};
use inca_node::tree::NodeId;
use inca_style::spec::{DisplaySpec, ElementSpec, SelectSpec};

use super::popup::Popup;
use super::unpainted::painted_if_visible;
use crate::event_sink::EventSink;
use crate::scrollbar::Scrollbars;

/// The room of a native control before its label and after it.
const LABEL_START: f32 = 2.0;
const LABEL_END: f32 = 18.0;
/// The size of the down arrow, and its distance from the end edge of the padding box.
const ARROW: (f32, f32) = (9.0, 5.0);
const ARROW_END: f32 = 3.0;

/// Adds to the box of a `select` its label, its arrow and its popup.
pub(super) fn contents<P>(
    element: P,
    spec: &ElementSpec,
    select: &SelectSpec,
    dispatch: &(impl EventSink + Clone + 'static),
    mode: Scrollbars,
) -> P
where
    P: ParentElement + Styled,
{
    let mut element = element;
    let id = spec.id;
    // A space keeps the line of a `select` that shows no label.
    let label = if select.label.is_empty() {
        SharedString::from(" ")
    } else {
        SharedString::from(&*select.label)
    };
    let column = div()
        .flex()
        .flex_col()
        .when(select.native, |column| {
            column.pl(px(LABEL_START)).pr(px(LABEL_END)).py(px(1.0))
        })
        .child(
            div()
                .debug_selector(move || format!("select-label-{id}"))
                .whitespace_nowrap()
                .overflow_hidden()
                .child(label),
        )
        // Rows of no height, so the box holds the widest label.
        .children(select.labels.iter().map(|label| {
            div()
                .h_0()
                .invisible()
                .whitespace_nowrap()
                .child(SharedString::from(&**label))
        }));
    // The box centers the column, which needs no definite height. A box with `display: none`
    // keeps its `display`, and an author `align-items` would move the column off the start edge.
    if spec.style.display != Some(DisplaySpec::None) {
        element = element.flex().flex_col().justify_center().items_stretch();
    }
    let element = element.child(painted_if_visible(spec, column));
    let element = if select.native {
        element.child(painted_if_visible(spec, arrow(id)))
    } else {
        element
    };
    match &select.popup {
        Some(popup) if spec.visible => element.child(Popup {
            select: id,
            spec: popup.clone(),
            #[allow(clippy::cast_possible_truncation)]
            border: px(spec.style.border_width.unwrap_or(0.0) as f32),
            mode,
            dispatch: dispatch.clone(),
        }),
        _ => element,
    }
}

/// The down arrow, centered in the block axis at the end of the padding box.
fn arrow(id: NodeId) -> impl IntoElement {
    let chevron = canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            let color = window.text_style().color;
            let mut path = PathBuilder::stroke(px(1.5));
            path.move_to(bounds.origin + point(px(0.5), px(0.5)));
            path.line_to(bounds.origin + point(px(ARROW.0 / 2.0), px(ARROW.1 - 0.5)));
            path.line_to(bounds.origin + point(px(ARROW.0 - 0.5), px(0.5)));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w(px(ARROW.0))
    .h(px(ARROW.1));
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .right(px(ARROW_END))
        .flex()
        .items_center()
        .child(
            div()
                .debug_selector(move || format!("select-arrow-{id}"))
                .child(chevron),
        )
}

/// The box of a `select` as wide as its widest label, which a block parent would stretch.
pub(super) fn fitted<P>(element: P, spec: &ElementSpec, select: &SelectSpec) -> AnyElement
where
    P: Styled + IntoElement + 'static,
{
    let padding = &spec.style.padding;
    let room = if select.native {
        f64::from(LABEL_START + LABEL_END)
    } else {
        0.0
    };
    #[allow(clippy::cast_possible_truncation)]
    let extra = px((room
        + padding.left.unwrap_or(0.0)
        + padding.right.unwrap_or(0.0)
        + spec.style.border_width.unwrap_or(0.0) * 2.0) as f32);
    #[allow(clippy::cast_possible_truncation)]
    let font_size = spec.style.text_size.map(|size| px(size as f32));
    Fitted {
        element: Some(element),
        child: None,
        labels: select
            .labels
            .iter()
            .map(|label| SharedString::from(&**label))
            .collect(),
        font_size,
        extra,
    }
    .into_any_element()
}

/// Sets the width of its box from the shaped labels and lays the box out as itself.
struct Fitted<P> {
    element: Option<P>,
    child: Option<AnyElement>,
    labels: Vec<SharedString>,
    font_size: Option<Pixels>,
    /// What the box adds around the label.
    extra: Pixels,
}

impl<P: Styled + IntoElement + 'static> Element for Fitted<P> {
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
        let style = window.text_style();
        let font_size = self
            .font_size
            .unwrap_or_else(|| style.font_size.to_pixels(window.rem_size()));
        let widest = self
            .labels
            .iter()
            .map(|label| {
                let run = TextRun {
                    len: label.len(),
                    font: style.font(),
                    color: style.color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                window
                    .text_system()
                    .shape_line(label.clone(), font_size, &[run], None)
                    .width
            })
            .fold(Pixels::ZERO, Pixels::max);
        let mut element = self
            .element
            .take()
            .expect("the layout of an element is requested once");
        element.style().size.width = Some((widest.ceil() + self.extra).into());
        let child = self.child.insert(element.into_any_element());
        (child.request_layout(window, cx), ())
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
        self.child
            .as_mut()
            .expect("the layout comes before the prepaint")
            .prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child
            .as_mut()
            .expect("the layout comes before the paint")
            .paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::unwrap_used)]

    use gpui::{TestAppContext, px};
    use inca_style::set_style;
    use inca_test_macros::gpui_cases;

    use crate::tests::*;

    #[gpui::test]
    fn a_select_is_as_wide_as_its_widest_label_plus_the_native_room(cx: &mut TestAppContext) {
        let mut plain = scene_of(cx, select_page(&[], &[("appearance", "none")], &LABELS));
        let bare = select_box(&plain).size;
        let text = drawn(&mut plain, "select-label-1").unwrap().size;
        let native = select_box(&scene_of(cx, select_page(&[], &[], &LABELS))).size;

        // The frame adds 2px on each axis, the room 20px and 2px.
        assert_eq!(native.width - bare.width, px(22.));
        assert_eq!(native.height - bare.height, px(4.));
        assert_eq!(bare.height, text.height);
        assert!(native.width < px(400.));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::flex_row("flex", "row")]
    #[case::block("block", "row")]
    fn a_select_does_not_stretch_along_its_parent(
        cx: &mut TestAppContext,
        display: &str,
        direction: &str,
    ) {
        let root = [("display", display), ("flex_direction", direction)];
        let width = select_box(&scene_of(cx, select_page(&root, &[], &LABELS)))
            .size
            .width;

        let plain = select_box(&scene_of(cx, select_page(&[], &[], &LABELS)))
            .size
            .width;
        assert_eq!(width, plain);
    }

    #[gpui::test]
    fn a_select_with_an_unsupported_text_size_is_fitted_in_the_inherited_one(
        cx: &mut TestAppContext,
    ) {
        let root = [("text_size", "32px")];
        let mut width = |size| {
            let props = [("text_size", size)];
            select_box(&scene_of(cx, select_page(&root, &props, &LABELS)))
                .size
                .width
        };

        assert_eq!(width("large"), width("32px"));
    }

    #[gpui::test]
    fn a_select_in_a_grid_is_as_wide_as_its_column(cx: &mut TestAppContext) {
        let root = [("display", "grid")];
        let scene = scene_of(cx, select_page(&root, &[], &LABELS));

        assert_eq!(select_box(&scene).size.width, px(400.));
    }

    #[gpui::test]
    fn a_disabled_select_dims_its_frame_and_background(cx: &mut TestAppContext) {
        let mut tree = select_page(&[], &[], &LABELS);
        tree.set_attribute(1, "disabled", "").unwrap();
        let mut scene = scene_of(cx, tree);

        let quads = scene.cx.update(|window, _| window.painted_quads());

        let color = |rgb: u32, alpha: f32| gpui::Hsla::from(gpui::rgb(rgb)).opacity(alpha * 0.7);
        let fill = gpui::Background::from(color(0xf8_f8f8, 1.));
        assert!(quads.iter().any(|quad| quad.background == fill));
        let frame = color(0x76_7676, 82. / 255.);
        assert!(quads.iter().any(|quad| quad.border_color == frame));
    }

    #[gpui::test]
    fn the_padding_of_a_select_adds_to_its_size(cx: &mut TestAppContext) {
        let plain = select_box(&scene_of(cx, select_page(&[], &[], &LABELS))).size;
        let padded = select_box(&scene_of(
            cx,
            select_page(&[], &[("padding", "10px")], &LABELS),
        ))
        .size;

        assert_eq!(padded.width - plain.width, px(20.));
        assert_eq!(padded.height - plain.height, px(20.));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::content_height(&[])]
    #[case::min_height(&[("min_height", "60px")])]
    #[case::align_items(&[("width", "300px"), ("align_items", "center")])]
    fn a_native_select_places_its_label_and_arrow_inside_the_frame(
        cx: &mut TestAppContext,
        props: &[(&str, &str)],
    ) {
        let mut scene = scene_of(cx, select_page(&[], props, &LABELS));
        let frame = select_box(&scene);
        let label = drawn(&mut scene, "select-label-1").unwrap();
        let arrow = drawn(&mut scene, "select-arrow-1").unwrap();

        assert_eq!(label.left() - frame.left(), px(3.));
        assert_eq!(frame.right() - arrow.right(), px(4.));
        assert_eq!((arrow.size.width, arrow.size.height), (px(9.), px(5.)));
        assert!((label.center().y - frame.center().y).abs() <= px(0.5));
        assert!((arrow.center().y - frame.center().y).abs() <= px(0.5));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::display_none(false)]
    #[case::hidden_attribute(true)]
    fn a_hidden_select_takes_no_room_and_draws_nothing(cx: &mut TestAppContext, attribute: bool) {
        let mut tree = select_page(&[], &[], &LABELS);
        if attribute {
            tree.set_attribute(1, "hidden", "").unwrap();
        } else {
            set_style(&mut tree, 1, "display", "none").unwrap();
        }
        let next = boxed(&mut tree, Some(0), 10., 10.);
        let mut scene = scene_of(cx, tree);

        assert_eq!(scene.probe.layouts.borrow()[&next].bounds.top(), px(0.));
        assert_eq!(drawn(&mut scene, "select-label-1"), None);
        assert_eq!(drawn(&mut scene, "select-arrow-1"), None);
    }

    #[gpui::test]
    fn a_select_without_appearance_draws_no_arrow(cx: &mut TestAppContext) {
        let mut scene = scene_of(cx, select_page(&[], &[("appearance", "none")], &LABELS));

        assert_eq!(drawn(&mut scene, "select-arrow-1"), None);
    }
}
