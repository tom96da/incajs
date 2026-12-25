// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The handler of a text control for the platform's text input.

use std::ops::Range;

use gpui::{App, Bounds, Pixels, Point, UTF16Selection, Window};

use crate::event_sink::EventSink;
use crate::input::{InputRequest, TextControlLayout};
use inca_document::TextControlState;
use inca_node::tree::NodeId;

/// Answers the platform's text input for the text control `node` through `sink`.
pub struct TextInputHandler<E> {
    sink: E,
    node: NodeId,
    editable: bool,
}

impl<E> TextInputHandler<E> {
    /// A handler for `node`. `editable` is its answer to `accepts_text_input`
    /// and `prefers_ime_for_printable_keys`.
    pub fn new(sink: E, node: NodeId, editable: bool) -> Self {
        Self {
            sink,
            node,
            editable,
        }
    }
}

impl<E: EventSink> TextInputHandler<E> {
    fn state(&self) -> Option<TextControlState> {
        self.sink.text_control(self.node)
    }

    fn layout(&self) -> TextControlLayout {
        self.sink.text_control_layout(self.node)
    }

    fn request(&self, request: InputRequest, window: &mut Window, cx: &mut App) {
        self.sink.input_request(self.node, request, window, cx);
    }
}

impl<E: EventSink + 'static> gpui::InputHandler for TextInputHandler<E> {
    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<UTF16Selection> {
        let state = self.state()?;
        Some(UTF16Selection {
            range: state.range_to_utf16(&state.selection()),
            reversed: state.reversed(),
        })
    }

    fn marked_text_range(&mut self, _window: &mut Window, _cx: &mut App) -> Option<Range<usize>> {
        let state = self.state()?;
        state
            .composition()
            .map(|range| state.range_to_utf16(&range))
    }

    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<String> {
        let state = self.state()?;
        let range = state.range_from_utf16(&range_utf16);
        *adjusted_range = Some(state.range_to_utf16(&range));
        Some(state.value()[range].to_owned())
    }

    fn replace_text_in_range(
        &mut self,
        replacement_range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        let request = InputRequest::Replace {
            range: replacement_range,
            text: text.to_owned(),
        };
        self.request(request, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let request = InputRequest::Mark {
            range: range_utf16,
            text: new_text.to_owned(),
            selected: new_selected_range,
        };
        self.request(request, window, cx);
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut App) {
        self.request(InputRequest::Unmark, window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        let state = self.state()?;
        self.layout()
            .bounds_of(&state.range_from_utf16(&range_utf16))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<usize> {
        let state = self.state()?;
        let (offset, _) = self
            .layout()
            .offset_at(f32::from(point.x), f32::from(point.y));
        Some(state.to_utf16(offset))
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.request(InputRequest::Select(range_utf16), window, cx);
    }

    fn text_length_utf16(&mut self, _window: &mut Window, _cx: &mut App) -> Option<usize> {
        self.state().map(|state| state.len_utf16())
    }

    fn accepts_text_input(&mut self, _window: &mut Window, _cx: &mut App) -> bool {
        self.editable
    }

    fn prefers_ime_for_printable_keys(&mut self, _window: &mut Window, _cx: &mut App) -> bool {
        self.editable
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::unwrap_used)]

    use super::*;
    use crate::input::Row;
    use crate::tests::*;
    use gpui::InputHandler as _;
    use gpui::{TestAppContext, point, px};
    use inca_test_macros::gpui_cases;
    use std::ops::Range;

    /// The handler of node 0 over a probe whose state is `state`.
    fn handler_over(
        state: Option<TextControlState>,
        editable: bool,
    ) -> (Probe, TextInputHandler<Probe>) {
        let probe = probe();
        if let Some(state) = state {
            probe.text_controls.borrow_mut().insert(0, state);
        }
        let handler = TextInputHandler::new(probe.clone(), 0, editable);
        (probe, handler)
    }

    fn state_with(value: &str, selection: Range<usize>, reversed: bool) -> TextControlState {
        if reversed {
            TextControlState::with_text(value, selection.end, selection.start, &[])
        } else {
            TextControlState::with_text(value, selection.start, selection.end, &[])
        }
    }

    #[gpui::test]
    fn the_handler_reports_the_selection_in_utf16(cx: &mut TestAppContext) {
        let (_, mut handler) = handler_over(Some(state_with("a😀b", 1..5, true)), true);
        let got = cx
            .add_empty_window()
            .update(|window, cx| handler.selected_text_range(false, window, cx))
            .unwrap();
        assert_eq!(got.range, 1..3);
        assert!(got.reversed);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::composing(&["かな"], Some(0..2))]
    #[case::idle(&[], None)]
    fn the_handler_reports_the_composition_in_utf16(
        cx: &mut TestAppContext,
        #[case] marks: &[&str],
        #[case] want: Option<Range<usize>>,
    ) {
        let state = TextControlState::with_text("", 0, 0, marks);
        let (_, mut handler) = handler_over(Some(state), true);
        let got = cx
            .add_empty_window()
            .update(|window, cx| handler.marked_text_range(window, cx));
        assert_eq!(got, want);
    }

    #[gpui::test]
    fn the_handler_returns_the_text_of_an_adjusted_range(cx: &mut TestAppContext) {
        let (_, mut handler) = handler_over(Some(state_with("a😀", 0..0, false)), true);
        let mut adjusted = None;
        let got = cx
            .add_empty_window()
            .update(|window, cx| handler.text_for_range(1..2, &mut adjusted, window, cx));
        assert_eq!(got.as_deref(), Some("😀"));
        assert_eq!(adjusted, Some(1..3));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::replace(
        |h, w, cx| h.replace_text_in_range(Some(1..2), "x", w, cx),
        InputRequest::Replace { range: Some(1..2), text: "x".to_owned() }
    )]
    #[case::mark(
        |h, w, cx| h.replace_and_mark_text_in_range(None, "k", Some(0..1), w, cx),
        InputRequest::Mark { range: None, text: "k".to_owned(), selected: Some(0..1) }
    )]
    #[case::unmark(|h, w, cx| h.unmark_text(w, cx), InputRequest::Unmark)]
    #[case::select(|h, w, cx| h.set_selected_text_range(0..1, w, cx), InputRequest::Select(0..1))]
    fn the_handler_forwards_each_write(
        cx: &mut TestAppContext,
        #[case] call: fn(&mut TextInputHandler<Probe>, &mut Window, &mut App),
        #[case] request: InputRequest,
    ) {
        let (probe, mut handler) = handler_over(None, true);
        cx.add_empty_window()
            .update(|window, cx| call(&mut handler, window, cx));
        assert_eq!(*probe.requests.borrow(), [(0, request)]);
    }

    /// A state holding `value` whose line the probe recorded at window x 10, y 20, 6 px per
    /// char.
    fn recorded(value: &str) -> (TextControlState, TextControlLayout) {
        let stops = crate::input::stops_of(value, |at| f32::from(u16::try_from(at).unwrap()) * 6.0);
        let layout = TextControlLayout {
            x: 10.0,
            y: 20.0,
            line_height: 16.0,
            scroll: 0.0,
            multiline: false,
            rows: vec![Row {
                start: 0,
                end: value.len(),
                soft: false,
                stops,
            }],
        };
        (state_with(value, 0..0, false), layout)
    }

    #[gpui::test]
    fn the_handler_reports_the_box_of_a_range(cx: &mut TestAppContext) {
        let (state, layout) = recorded("abc");
        let (probe, mut handler) = handler_over(Some(state), true);
        probe
            .layouts_of_text_controls
            .borrow_mut()
            .insert(0, layout);
        let got = cx
            .add_empty_window()
            .update(|window, cx| handler.bounds_for_range(1..2, window, cx));
        let want = gpui::Bounds::from_corners(point(px(16.), px(20.)), point(px(22.), px(36.)));
        assert_eq!(got, Some(want));
    }

    #[gpui::test]
    fn the_handler_maps_a_point_to_a_utf16_offset(cx: &mut TestAppContext) {
        let (state, layout) = recorded("a😀");
        let (probe, mut handler) = handler_over(Some(state), true);
        probe
            .layouts_of_text_controls
            .borrow_mut()
            .insert(0, layout);
        let got = cx.add_empty_window().update(|window, cx| {
            handler.character_index_for_point(point(px(19.), px(99.)), window, cx)
        });
        assert_eq!(got, Some(1));
    }

    #[gpui::test]
    fn the_handler_reports_the_length_in_utf16(cx: &mut TestAppContext) {
        let (_, mut handler) = handler_over(Some(state_with("a😀", 0..0, false)), true);
        let got = cx
            .add_empty_window()
            .update(|window, cx| handler.text_length_utf16(window, cx));
        assert_eq!(got, Some(3));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::editable(true)]
    #[case::readonly(false)]
    fn the_handler_accepts_text_only_when_editable(
        cx: &mut TestAppContext,
        #[case] editable: bool,
    ) {
        let (_, mut handler) = handler_over(None, editable);
        let got = cx
            .add_empty_window()
            .update(|window, cx| handler.accepts_text_input(window, cx));
        assert_eq!(got, editable);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::editable(true)]
    #[case::readonly(false)]
    fn the_handler_prefers_ime_only_when_editable(cx: &mut TestAppContext, #[case] editable: bool) {
        let (_, mut handler) = handler_over(None, editable);
        let got = cx
            .add_empty_window()
            .update(|window, cx| handler.prefers_ime_for_printable_keys(window, cx));
        assert_eq!(got, editable);
    }

    #[gpui::test]
    fn the_handler_of_an_unknown_node_reports_nothing(cx: &mut TestAppContext) {
        let (_, mut handler) = handler_over(None, true);
        let got = cx
            .add_empty_window()
            .update(|window, cx| handler.selected_text_range(false, window, cx));
        assert!(got.is_none());
    }
}
