// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The text line of an `input` node.

use std::ops::Range;

use gpui::{
    App, Bounds, ContentMask, Element, ElementId, FocusHandle, GlobalElementId, Hsla,
    InspectorElementId, LayoutId, Pixels, Point, ShapedLine, SharedString, Style, TextAlign,
    TextRun, UnderlineStyle, Window, fill, point, px, relative, rgba, size,
};

use super::input_handler::TextInputHandler;
use crate::event_sink::EventSink;
use crate::input::{
    CARET_WIDTH, Highlights, Row, TextControlLayout, glyph_xs, highlights, scroll_to_caret,
    stops_of, x_at,
};
use inca_document::{masked_offset, masked_offsets, password_mask};
use inca_node::tree::NodeId;

/// The selection fill.
pub(super) const SELECTION: u32 = 0x3390_ff66;

/// The element that draws the text of an `input` node over its box.
pub(super) struct InputElement<E> {
    node: NodeId,
    placeholder: SharedString,
    editable: bool,
    /// Whether the control takes typed text, so it draws a caret and a selection.
    text: bool,
    /// Whether the value is drawn as its mask. The layout stays in bytes of the value.
    password: bool,
    sink: E,
}

impl<E> InputElement<E> {
    pub(super) fn new(
        node: NodeId,
        placeholder: SharedString,
        editable: bool,
        text: bool,
        password: bool,
        sink: E,
    ) -> Self {
        Self {
            node,
            placeholder,
            editable,
            text,
            password,
            sink,
        }
    }
}

/// What `prepaint` hands to `paint`.
pub(super) struct Prepainted {
    line: ShapedLine,
    origin: Point<Pixels>,
    color: Hsla,
    highlights: Highlights,
    focus: Option<FocusHandle>,
}

impl<E: EventSink + Clone + 'static> Element for InputElement<E> {
    type RequestLayoutState = ();
    type PrepaintState = Prepainted;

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
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        let state = self.sink.text_control(self.node).unwrap_or_default();
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let color = style.color;
        let placeholder = state.value().is_empty();
        // The byte in the shaped text of the byte `at` of the value.
        let shaped = |at| {
            if self.password {
                masked_offset(state.value(), at)
            } else {
                at
            }
        };
        let (text, text_color) = if placeholder {
            (self.placeholder.clone(), color.opacity(0.5))
        } else if self.password {
            (password_mask(state.value()).into(), color)
        } else {
            (SharedString::from(state.value().to_owned()), color)
        };
        let mut run = style.to_run(text.len());
        run.color = text_color;
        let composition = state
            .composition()
            .map(|range| shaped(range.start)..shaped(range.end));
        let runs = text_runs(text.len(), composition, &run);
        let len = text.len();
        let line = window
            .text_system()
            .shape_line(text, font_size, &runs, None);
        let stops = if placeholder {
            vec![(0, 0.0)]
        } else {
            let xs = glyph_xs(&line, len);
            if self.password {
                masked_offsets(state.value())
                    .map(|(at, masked)| (at, xs[masked]))
                    .collect()
            } else {
                stops_of(state.value(), |at| xs[at])
            }
        };
        let focus = self.sink.focus_handle(self.node);
        let focused = focus
            .as_ref()
            .is_some_and(|handle| handle.is_focused(window));
        let scroll = scroll_to_caret(
            self.sink.text_control_layout(self.node).scroll,
            x_at(&stops, state.caret()),
            f32::from(line.width()),
            f32::from(bounds.size.width),
        );
        let origin = point(bounds.left() - px(scroll), bounds.top());
        let rows = vec![Row {
            start: 0,
            end: stops.last().map_or(0, |&(at, _)| at),
            soft: false,
            stops,
        }];
        let highlights = highlights(
            &rows,
            &state.selection(),
            state.caret(),
            false,
            0.0,
            focused && self.text,
        );
        let layout = TextControlLayout {
            x: f32::from(origin.x),
            y: f32::from(bounds.top()),
            line_height: f32::from(bounds.size.height),
            scroll,
            multiline: false,
            rows,
        };
        // Recorded here so the accessibility closure reads the layout of this frame.
        self.sink.record_text_control(self.node, layout);
        Prepainted {
            line,
            origin,
            color,
            highlights,
            focus,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(focus) = &prepaint.focus {
            let handler = TextInputHandler::new(self.sink.clone(), self.node, self.editable);
            window.handle_input(focus, handler, cx);
        }
        let origin = prepaint.origin;
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for span in &prepaint.highlights.selection {
                let quad = Bounds::from_corners(
                    point(origin.x + px(span.from), bounds.top()),
                    point(origin.x + px(span.to), bounds.bottom()),
                );
                window.paint_quad(fill(quad, rgba(SELECTION)));
            }
            prepaint
                .line
                .paint(
                    origin,
                    window.line_height(),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
            if let Some((_, at)) = prepaint.highlights.caret {
                let bar = Bounds::new(
                    point(origin.x + px(at), bounds.top()),
                    size(px(CARET_WIDTH), bounds.size.height),
                );
                window.paint_quad(fill(bar, prepaint.color));
            }
        });
    }
}

/// The runs of a line of `len` bytes: `run` over the whole line, or with a
/// `composition`, the runs before, inside and after it, the inside one
/// underlined. Runs of length 0 are dropped.
pub(super) fn text_runs(
    len: usize,
    composition: Option<Range<usize>>,
    run: &TextRun,
) -> Vec<TextRun> {
    let Some(composition) = composition else {
        return vec![TextRun { len, ..run.clone() }];
    };
    let underline = UnderlineStyle {
        thickness: px(1.),
        color: Some(run.color),
        wavy: false,
    };
    [
        (composition.start, None),
        (composition.end - composition.start, Some(underline)),
        (len - composition.end, None),
    ]
    .into_iter()
    .filter(|(len, _)| *len > 0)
    .map(|(len, underline)| TextRun {
        len,
        underline,
        ..run.clone()
    })
    .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::unwrap_used)]

    use super::*;
    use crate::element::input::text_runs;
    use crate::input::InputRequest;
    use crate::tests::*;
    use crate::{Scrollbars, render_tree};
    use gpui::{Keystroke, TestAppContext, TextStyle, VisualTestContext, point, size};
    use inca_document::TextControlState;
    use inca_node::VirtualTree;
    use inca_style::StyleCache;
    use inca_style::set_style;
    use inca_test_macros::gpui_cases;
    use rstest::rstest;
    use std::ops::Range;

    /// An `input` root 100 px wide at text size 10: 6 px per char, 16 px tall.
    fn input_tree(width: f64) -> VirtualTree {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("input").unwrap();
        set_style(&mut tree, id, "width", width).unwrap();
        set_style(&mut tree, id, "text_size", 10.0).unwrap();
        tree
    }

    /// A probe holding `value` as the text state of node 0.
    fn probe_with(tree: VirtualTree, value: &str) -> Probe {
        let probe = probe_of(tree);
        let end = value.len();
        let state = TextControlState::with_text(value, end, end, &[]);
        probe.text_controls.borrow_mut().insert(0, state);
        probe
    }

    fn drawn(cx: &mut VisualTestContext, probe: &Probe) {
        cx.draw(point(px(0.), px(0.)), size(px(800.), px(600.)), |_, _| {
            render_tree(
                &probe.tree.borrow(),
                &StyleCache::new(),
                0,
                probe,
                Scrollbars::Overlay,
                None,
            )
            .unwrap()
        });
    }

    fn layout_of(probe: &Probe) -> TextControlLayout {
        probe.layouts_of_text_controls.borrow()[&0].clone()
    }

    #[gpui::test]
    fn an_input_without_a_focus_handle_registers_no_input_handler(cx: &mut TestAppContext) {
        let mut tree = input_tree(100.0);
        tree.set_attribute(0, "placeholder", "hint").unwrap();
        let window = cx.add_window(|_, _| ProbeView(probe_of(tree)));
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let handled =
            cx.update(|window, cx| window.dispatch_keystroke(Keystroke::parse("x").unwrap(), cx));
        assert!(!handled);
    }

    #[gpui::test]
    fn an_input_records_a_caret_stop_per_char(cx: &mut TestAppContext) {
        let probe = probe_with(input_tree(100.0), "ab");
        drawn(cx.add_empty_window(), &probe);
        let layout = layout_of(&probe);
        assert_eq!(layout.rows[0].stops, [(0, 0.), (1, 6.), (2, 12.)]);
        assert_eq!(layout.x, 0.);
        assert_eq!(layout.line_height, 16.);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::committed(TextControlState::with_text("😀a", 0, 0, &[]))]
    #[case::composing(TextControlState::with_text("", 0, 0, &["😀a"]))]
    fn a_password_shapes_its_mask_and_records_stops_of_the_value(
        cx: &mut TestAppContext,
        #[case] state: TextControlState,
    ) {
        let probe = probe();
        probe.text_controls.borrow_mut().insert(0, state);

        let ((), prepainted) =
            cx.add_empty_window()
                .draw(point(px(0.), px(0.)), size(px(800.), px(600.)), |_, _| {
                    InputElement::new(0, "".into(), true, true, true, probe.clone())
                });

        assert_eq!(prepainted.line.text.as_ref(), "\u{2022}\u{2022}\u{2022}");
        // The test font is 0.6 em for each UTF-16 unit, at the text size 16.
        let stops = &layout_of(&probe).rows[0].stops;
        let at: Vec<usize> = stops.iter().map(|&(at, _)| at).collect();
        assert_eq!(at, [0, 4, 5]);
        assert_eq!(stops[1].1, stops[2].1 * 2.0 / 3.0);
    }

    #[gpui::test]
    fn an_empty_input_records_one_stop(cx: &mut TestAppContext) {
        let mut tree = input_tree(100.0);
        tree.set_attribute(0, "placeholder", "hint").unwrap();
        let probe = probe_of(tree);
        drawn(cx.add_empty_window(), &probe);
        assert_eq!(layout_of(&probe).rows[0].stops, [(0, 0.)]);
    }

    #[gpui::test]
    fn an_input_shifts_long_text_to_show_the_caret(cx: &mut TestAppContext) {
        let probe = probe_with(input_tree(30.0), "abcdefghij");
        drawn(cx.add_empty_window(), &probe);
        let layout = layout_of(&probe);
        assert_eq!(layout.scroll, 31.);
        assert_eq!(layout.x, -31.);
    }

    #[gpui::test]
    fn a_focused_input_takes_typed_text(cx: &mut TestAppContext) {
        let probe = probe_with(input_tree(100.0), "");
        let view = probe.clone();
        let window = cx.add_window(|_, _| ProbeView(view));
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let handle = cx.update(|_, cx| cx.focus_handle());
        *probe.focus.borrow_mut() = Some((0, handle.clone()));
        cx.update(|window, cx| {
            handle.focus(window, cx);
            window.draw(cx).clear(cx);
        });
        cx.simulate_input("x");
        let want = InputRequest::Replace {
            range: None,
            text: "x".to_owned(),
        };
        assert_eq!(*probe.requests.borrow(), [(0, want)]);
    }

    #[rstest]
    #[case::none(None, &[(5, false)])]
    #[case::middle(Some(1..3), &[(1, false), (2, true), (2, false)])]
    #[case::at_end(Some(3..5), &[(3, false), (2, true)])]
    fn text_runs_underline_the_composition(
        #[case] composition: Option<Range<usize>>,
        #[case] want: &[(usize, bool)],
    ) {
        let runs = text_runs(5, composition, &TextStyle::default().to_run(5));
        let got: Vec<_> = runs
            .iter()
            .map(|run| (run.len, run.underline.is_some()))
            .collect();
        assert_eq!(got, want);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::no_text_selection(false, true, 0, false)]
    #[case::no_text_caret(false, true, 2, false)]
    #[case::text_selection(true, true, 0, true)]
    #[case::text_caret(true, true, 2, true)]
    #[case::not_focused(true, false, 0, false)]
    fn a_field_draws_a_caret_or_a_selection_only_when_focused_and_taking_text(
        cx: &mut TestAppContext,
        #[case] text: bool,
        #[case] focused: bool,
        #[case] anchor: usize,
        #[case] drawn: bool,
    ) {
        let probe = probe_with(input_tree(100.0), "ab");
        let state = TextControlState::with_text("ab", anchor, 2, &[]);
        probe.text_controls.borrow_mut().insert(0, state);
        let view = probe.clone();
        let window = cx.add_window(|_, _| ProbeView(view));
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let handle = cx.update(|_, cx| cx.focus_handle());
        *probe.focus.borrow_mut() = Some((0, handle.clone()));
        if focused {
            cx.update(|window, cx| handle.focus(window, cx));
        }
        let ((), prepainted) = cx.draw(point(px(0.), px(0.)), size(px(800.), px(600.)), |_, _| {
            // Not editable, as a `readonly` field is.
            InputElement::new(0, "".into(), false, text, false, probe.clone())
        });
        assert_eq!(prepainted.highlights != Highlights::default(), drawn);
    }
}
