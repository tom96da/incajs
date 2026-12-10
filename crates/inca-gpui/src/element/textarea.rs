// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The text of a `textarea` node, wrapped into rows, and the scroll that follows its caret.

use gpui::{
    App, AvailableSpace, Bounds, Edges, Element, ElementId, FocusHandle, GlobalElementId, Hsla,
    InspectorElementId, LayoutId, Length, LineLayout, Pixels, Point, Position, SharedString, Style,
    TextAlign, Window, WrappedLine, fill, point, px, rgba, size,
};

use super::input::{SELECTION, TextInputHandler, text_runs};
use crate::event_sink::{EventSink, Reveal};
use crate::input::{
    CARET_WIDTH, Highlights, Row, TextControlLayout, count, glyph_xs, highlights, stops_of,
};
use inca_document::TextControlState;
use inca_node::tree::NodeId;

/// The element that draws the text of a `textarea` node over its box. It is absolutely
/// positioned at the content box and as tall as its rows, so the container scrolls over it.
pub(super) struct TextAreaElement<E> {
    node: NodeId,
    placeholder: SharedString,
    editable: bool,
    /// The container's padding, the reserved strips included.
    padding: Edges<Pixels>,
    /// The height of the strip that the horizontal bar reserves at the bottom of the container.
    bottom_strip: Pixels,
    sink: Option<E>,
}

impl<E> TextAreaElement<E> {
    pub(super) fn new(
        node: NodeId,
        placeholder: SharedString,
        editable: bool,
        padding: Edges<Pixels>,
        bottom_strip: Pixels,
        sink: Option<E>,
    ) -> Self {
        Self {
            node,
            placeholder,
            editable,
            padding,
            bottom_strip,
            sink,
        }
    }
}

/// The text to shape for one frame.
struct Content {
    state: TextControlState,
    text: SharedString,
    runs: Vec<gpui::TextRun>,
    font_size: Pixels,
    color: Hsla,
    placeholder: bool,
}

impl<E: EventSink> TextAreaElement<E> {
    /// The value, or the placeholder while the value is empty, with the runs that cover it.
    fn content(&self, window: &Window) -> Content {
        let state = self
            .sink
            .as_ref()
            .and_then(|sink| sink.text_control(self.node))
            .unwrap_or_default();
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let placeholder = state.value().is_empty();
        let (text, text_color) = if placeholder {
            (self.placeholder.clone(), style.color.opacity(0.5))
        } else {
            (SharedString::from(state.value().to_owned()), style.color)
        };
        let mut run = style.to_run(text.len());
        run.color = text_color;
        Content {
            runs: text_runs(text.len(), state.composition(), &run),
            state,
            text,
            font_size,
            color: style.color,
            placeholder,
        }
    }

    /// Scrolls the container of the node as the pending reveal says. Returns how far the offset
    /// moved, which the frame being drawn applies to its own text, since the container placed
    /// it before this call.
    fn reveal(
        &self,
        layout: &TextControlLayout,
        state: &TextControlState,
        window: &mut Window,
    ) -> f32 {
        let Some(sink) = &self.sink else {
            return 0.0;
        };
        let Some(reveal) = sink.take_caret_reveal(self.node) else {
            return 0.0;
        };
        let Some(handle) = sink.scroll_handle(self.node) else {
            return 0.0;
        };
        let line = layout.line_height;
        let row = count(layout.row_of(state.caret(), state.upstream()));
        let (top, bottom) = (layout.y + line * row, layout.y + line * (row + 1.0));
        let mask = window.content_mask().bounds;
        let (visible_top, visible_bottom) = (
            f32::from(mask.top()),
            f32::from(mask.bottom() - self.bottom_strip),
        );
        let current = handle.offset();
        let wanted = match reveal {
            Reveal::Top => -(line * row),
            Reveal::Nearest => {
                let at = f32::from(current.y);
                if top < visible_top {
                    at + visible_top - top
                } else if bottom > visible_bottom {
                    at + visible_bottom - bottom
                } else {
                    at
                }
            }
        };
        let moved = px(wanted.clamp(-f32::from(handle.max_offset().y), 0.0));
        if moved == current.y {
            return 0.0;
        }
        handle.set_offset(point(current.x, moved));
        window.request_animation_frame();
        f32::from(moved - current.y)
    }
}

/// What `prepaint` hands to `paint`.
pub(super) struct Prepainted {
    lines: Vec<(WrappedLine, Point<Pixels>)>,
    origin: Point<Pixels>,
    line_height: Pixels,
    color: Hsla,
    highlights: Highlights,
    layout: TextControlLayout,
    focus: Option<FocusHandle>,
}

impl<E: EventSink + Clone + 'static> Element for TextAreaElement<E> {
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
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let Content {
            text,
            runs,
            font_size,
            ..
        } = self.content(window);
        let line_height = window.line_height();
        let style = Style {
            position: Position::Absolute,
            inset: Edges {
                top: self.padding.top.into(),
                right: self.padding.right.into(),
                bottom: Length::Auto,
                left: self.padding.left.into(),
            },
            ..Style::default()
        };
        let id = window.request_measured_layout(style, move |known, available, window, _| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            let wrap = width.map(|width| (width - px(CARET_WIDTH)).max(Pixels::ZERO));
            let lines = window
                .text_system()
                .shape_text(text.clone(), font_size, &runs, wrap, None)
                .unwrap_or_default();
            let rows: usize = lines
                .iter()
                .map(|line| line.wrap_boundaries.len() + 1)
                .sum();
            let widest = lines
                .iter()
                .fold(Pixels::ZERO, |widest, line| widest.max(line.width()));
            size(width.unwrap_or(widest), line_height * count(rows.max(1)))
        });
        (id, ())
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
        let content = self.content(window);
        let wrap = (bounds.size.width - px(CARET_WIDTH)).max(Pixels::ZERO);
        let lines = window
            .text_system()
            .shape_text(
                content.text.clone(),
                content.font_size,
                &content.runs,
                Some(wrap),
                None,
            )
            .unwrap_or_default();
        let rows = if content.placeholder {
            vec![Row {
                stops: vec![(0, 0.0)],
                ..Row::default()
            }]
        } else {
            rows_of(&lines)
        };
        let line_height = window.line_height();
        let mut layout = TextControlLayout {
            x: f32::from(bounds.left()),
            y: f32::from(bounds.top()),
            line_height: f32::from(line_height),
            scroll: 0.0,
            multiline: true,
            rows,
        };
        let shift = self.reveal(&layout, &content.state, window);
        layout.y += shift;
        let origin = point(bounds.left(), bounds.top() + px(shift));
        let focus = self
            .sink
            .as_ref()
            .and_then(|sink| sink.focus_handle(self.node));
        let focused = focus
            .as_ref()
            .is_some_and(|handle| handle.is_focused(window));
        let system = window.text_system();
        let space = system
            .advance(
                system.resolve_font(&window.text_style().font()),
                content.font_size,
                ' ',
            )
            .map_or(0.0, |advance| f32::from(advance.width));
        let highlights = highlights(
            &layout.rows,
            &content.state.selection(),
            content.state.caret(),
            content.state.upstream(),
            space,
            focused,
        );
        let mut row = 0;
        let lines = lines
            .into_iter()
            .map(|line| {
                let at = point(origin.x, origin.y + line_height * count(row));
                row += line.wrap_boundaries.len() + 1;
                (line, at)
            })
            .collect();
        Prepainted {
            lines,
            origin,
            line_height,
            color: content.color,
            highlights,
            layout,
            focus,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let (Some(sink), Some(focus)) = (&self.sink, &prepaint.focus) {
            let handler = TextInputHandler::new(sink.clone(), self.node, self.editable);
            window.handle_input(focus, handler, cx);
        }
        let (origin, line_height) = (prepaint.origin, prepaint.line_height);
        let row_top = |row: usize| origin.y + line_height * count(row);
        for span in &prepaint.highlights.selection {
            let quad = Bounds::new(
                point(origin.x + px(span.from), row_top(span.row)),
                size(px(span.to - span.from), line_height),
            );
            window.paint_quad(fill(quad, rgba(SELECTION)));
        }
        for (line, at) in &prepaint.lines {
            line.paint(*at, line_height, TextAlign::Left, None, window, cx)
                .ok();
        }
        if let Some((row, at)) = prepaint.highlights.caret {
            let bar = Bounds::new(
                point(origin.x + px(at), row_top(row)),
                size(px(CARET_WIDTH), line_height),
            );
            window.paint_quad(fill(bar, prepaint.color));
        }
        if let Some(sink) = &self.sink {
            sink.record_text_control(self.node, std::mem::take(&mut prepaint.layout));
        }
    }
}

/// The rows of the text shaped as `lines`, one line per hard line.
fn rows_of(lines: &[WrappedLine]) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut base = 0;
    for (index, line) in lines.iter().enumerate() {
        let layout = &line.unwrapped_layout;
        let wraps = line
            .wrap_boundaries
            .iter()
            .map(|wrap| layout.runs[wrap.run_ix].glyphs[wrap.glyph_ix].index)
            .collect();
        rows.extend(line_rows(
            &line.text,
            layout,
            wraps,
            base,
            index + 1 < lines.len(),
        ));
        base += line.text.len() + 1;
    }
    rows
}

/// The rows of one hard line `text` shaped as `layout`, which starts at byte `base` of the value
/// and wraps before the glyph indices `wraps`. A line break follows it when `broken`.
fn line_rows(
    text: &str,
    layout: &LineLayout,
    mut wraps: Vec<usize>,
    base: usize,
    broken: bool,
) -> Vec<Row> {
    // The wraps follow the glyph stream, which runs against the byte order in right-to-left text,
    // so a row never starts before the row above it.
    let mut last = 0;
    for wrap in &mut wraps {
        *wrap = (*wrap).clamp(last, text.len());
        last = *wrap;
    }
    let xs = glyph_xs(layout, text.len());
    let starts = std::iter::once(0).chain(wraps.iter().copied());
    starts
        .enumerate()
        .map(|(n, from)| {
            let (to, end, soft) = match wraps.get(n) {
                Some(&to) => (to, to, true),
                None => (text.len(), text.len() + usize::from(broken), false),
            };
            let stops = stops_of(&text[from..to], |at| xs[from + at] - xs[from])
                .into_iter()
                .map(|(offset, x)| (base + from + offset, x))
                .collect();
            Row {
                start: base + from,
                end: base + end,
                soft,
                stops,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::unwrap_used)]

    use super::*;
    use crate::Scrollbars;
    use crate::tests::*;
    use gpui::{InputHandler as _, TestAppContext};
    use inca_node::LineBreaks;
    use inca_node::tree::AttributeValue;
    use inca_test_macros::gpui_cases;

    const SIX_LINES: &str = "1\n2\n3\n4\n5\n6";

    /// A frame of a 100 px wide `textarea` styled `props` that holds `state`.
    fn scene_of(
        cx: &mut TestAppContext,
        props: &[(&str, AttributeValue)],
        state: TextControlState,
    ) -> BarScene {
        let mut all = vec![("width", num(100.0))];
        all.extend_from_slice(props);
        BarScene::with_probe(cx, probe_holding(textarea_tree(&all), state))
    }

    fn layout_of(scene: &BarScene) -> TextControlLayout {
        scene.probe.layouts_of_text_controls.borrow()[&TEXTAREA].clone()
    }

    /// `(start, end, soft)` of each recorded row.
    fn spans(scene: &BarScene) -> Vec<(usize, usize, bool)> {
        let rows = layout_of(scene).rows;
        rows.iter()
            .map(|row| (row.start, row.end, row.soft))
            .collect()
    }

    fn offset_y(scene: &BarScene) -> f32 {
        f32::from(scene.handle(TEXTAREA).offset().y)
    }

    fn row(start: usize, end: usize, soft: bool, stops: &[(usize, f32)]) -> Row {
        Row {
            start,
            end,
            soft,
            stops: stops.to_vec(),
        }
    }

    /// A line shaped with one 6 px glyph for each of `indices`, in stream order.
    fn shaped(indices: &[usize], len: usize) -> LineLayout {
        let glyphs = indices
            .iter()
            .enumerate()
            .map(|(n, &index)| gpui::ShapedGlyph {
                id: gpui::GlyphId(0),
                position: point(px(6. * count(n)), px(0.)),
                index,
                is_emoji: false,
            })
            .collect();
        LineLayout {
            width: px(6. * count(indices.len())),
            runs: vec![gpui::ShapedRun {
                font_id: gpui::FontId(0),
                glyphs,
            }],
            len,
            ..Default::default()
        }
    }

    #[test]
    fn wraps_that_run_against_the_byte_order_slice_no_row_backwards() {
        let layout = shaped(&[7, 6, 5, 4, 3, 2, 1, 0], 8);
        let rows = line_rows("abcdefgh", &layout, vec![4, 1], 0, false);
        assert_eq!(rows.len(), 3);
    }

    #[test]
    fn a_stop_takes_the_x_of_the_first_glyph_at_or_after_its_byte() {
        // The glyph of byte 1 is missing, as in a ligature.
        let layout = shaped(&[0, 2, 3], 4);
        let rows = line_rows("abcd", &layout, Vec::new(), 0, false);
        let want = [(0, 0.), (1, 6.), (2, 6.), (3, 12.), (4, 18.)];
        assert_eq!(rows[0].stops, want);
    }

    #[gpui::test]
    fn a_textarea_wraps_a_word_wider_than_its_box_inside_it(cx: &mut TestAppContext) {
        let state = lines_state("aaaaaaaaaaaaaaaaaaaa", 0, 0);
        let scene = scene_of(cx, &[], state);
        assert_eq!(spans(&scene), [(0, 16, true), (16, 20, false)]);
    }

    #[gpui::test]
    fn a_textarea_records_a_row_for_each_hard_line_with_the_empty_ones(cx: &mut TestAppContext) {
        let scene = scene_of(cx, &[], lines_state("a\n\nb", 0, 0));
        let want = [
            row(0, 2, false, &[(0, 0.), (1, 6.)]),
            row(2, 3, false, &[(2, 0.)]),
            row(3, 4, false, &[(3, 0.), (4, 6.)]),
        ];
        assert_eq!(layout_of(&scene).rows, want);
    }

    #[gpui::test]
    fn a_value_ending_in_a_line_break_draws_an_empty_last_row(cx: &mut TestAppContext) {
        let scene = scene_of(cx, &[], lines_state("a\n", 0, 0));
        assert_eq!(spans(&scene), [(0, 2, false), (2, 2, false)]);
    }

    #[gpui::test]
    fn a_value_ending_in_a_line_break_adds_a_line_to_the_scroll_range(cx: &mut TestAppContext) {
        let scene = scene_of(cx, &[("height", num(16.0))], lines_state("a\n", 0, 0));
        assert_eq!(scene.handle(TEXTAREA).max_offset().y, px(16.));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::one_row("a", 0.)]
    #[case::as_many_rows_as_the_box("a\nb", 0.)]
    #[case::rows_past_the_box("a\nb\nc\nd\ne", 48.)]
    fn a_textarea_keeps_its_height_while_the_scroll_range_grows(
        cx: &mut TestAppContext,
        value: &str,
        scroll_range: f32,
    ) {
        let scene = scene_of(cx, &[], lines_state(value, 0, 0));
        assert_eq!(
            scene.probe.layouts.borrow()[&TEXTAREA].bounds.size.height,
            px(32.)
        );
        assert_eq!(
            f32::from(scene.handle(TEXTAREA).max_offset().y),
            scroll_range
        );
    }

    #[gpui::test]
    fn a_textarea_without_a_style_has_no_border_and_no_padding(cx: &mut TestAppContext) {
        let scene = scene_of(cx, &[], lines_state("a", 0, 0));
        let layout = layout_of(&scene);
        assert_eq!((layout.x, layout.y), (0., 0.));
    }

    #[gpui::test]
    fn a_tab_in_the_value_is_one_char_of_its_own(cx: &mut TestAppContext) {
        let scene = scene_of(cx, &[], lines_state("a\tb", 0, 0));
        let rows = layout_of(&scene).rows;
        let at: Vec<_> = rows[0].stops.iter().map(|&(at, _)| at).collect();
        assert_eq!((rows.len(), at), (1, vec![0, 1, 2, 3]));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::downstream(false, (0., 16.))]
    #[case::upstream(true, (96., 0.))]
    fn the_caret_at_a_soft_wrap_draws_on_the_row_its_side_gives(
        cx: &mut TestAppContext,
        upstream: bool,
        at: (f32, f32),
    ) {
        let value = "aaaaaaaaaaaaaaaaaaaa";
        let state = TextControlState::with_text_in(LineBreaks::Keep, upstream, value, 16, 16, &[]);
        let mut scene = scene_of(cx, &[], state);
        scene.focus();
        assert_eq!(scene.quads(), [(at.0, at.1, 1., 16.)]);
    }

    #[gpui::test]
    fn a_selection_over_two_rows_paints_a_quad_on_each(cx: &mut TestAppContext) {
        let mut scene = scene_of(cx, &[], lines_state("aaaaaaaaaaaaaaaaaaaa", 14, 18));
        scene.focus();
        assert_eq!(scene.quads(), [(84., 0., 12., 16.), (0., 16., 12., 16.)]);
    }

    #[gpui::test]
    fn a_selected_line_break_paints_a_block_one_space_wide(cx: &mut TestAppContext) {
        let mut scene = scene_of(cx, &[], lines_state("ab\ncd", 2, 3));
        scene.focus();
        assert_eq!(scene.quads(), [(12., 0., 6., 16.)]);
    }

    #[gpui::test]
    fn a_composition_is_underlined_on_each_row_it_crosses(cx: &mut TestAppContext) {
        let marked = ["aaaaaaaaaaaaaaaaaaaa"];
        let state = TextControlState::with_text_in(LineBreaks::Keep, false, "", 0, 0, &marked);
        let mut scene = scene_of(cx, &[], state);
        let rows: Vec<_> = scene.underlines().iter().map(|line| line.1).collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1] - rows[0], 16.);
    }

    #[gpui::test]
    fn the_placeholder_keeps_its_line_breaks_at_half_opacity(cx: &mut TestAppContext) {
        let probe = probe_holding(textarea_tree(&[]), lines_state("", 0, 0));
        let element = TextAreaElement::new(
            TEXTAREA,
            "ab\ncd".into(),
            true,
            Edges::default(),
            Pixels::ZERO,
            Some(probe),
        );
        let content = cx
            .add_empty_window()
            .update(|window, _| element.content(window));
        assert_eq!(content.text, "ab\ncd");
        assert_eq!(content.runs[0].color.a, 0.5);
    }

    #[gpui::test]
    fn an_empty_textarea_scrolls_over_a_placeholder_taller_than_its_box(cx: &mut TestAppContext) {
        let mut tree = textarea_tree(&[("width", num(100.0)), ("height", num(32.0))]);
        tree.set_attribute(TEXTAREA, "placeholder", "1\n2\n3\n4\n5")
            .unwrap();
        let mut scene = BarScene::with_probe(cx, probe_holding(tree, lines_state("", 0, 0)));
        assert_eq!(scene.handle(TEXTAREA).max_offset().y, px(48.));
        scene.wheel((10., 10.), -100.);
        assert_eq!(offset_y(&scene), -48.);
    }

    /// A scene of `SIX_LINES` in a 100 px wide box `height` tall, the caret at `caret`.
    fn six_lines(cx: &mut TestAppContext, height: f64, caret: usize) -> BarScene {
        let state = lines_state(SIX_LINES, caret, caret);
        scene_of(cx, &[("height", num(height))], state)
    }

    fn reveal(scene: &mut BarScene, how: Reveal) {
        scene.probe.reveals.borrow_mut().insert(TEXTAREA, how);
        scene.frame();
    }

    #[gpui::test]
    fn a_reveal_scrolls_a_row_below_the_box_in_the_same_frame(cx: &mut TestAppContext) {
        let mut scene = six_lines(cx, 32.0, 11);
        reveal(&mut scene, Reveal::Nearest);
        assert_eq!((offset_y(&scene), layout_of(&scene).y), (-64., -64.));
    }

    #[gpui::test]
    fn a_reveal_scrolls_a_row_above_the_box_in_the_same_frame(cx: &mut TestAppContext) {
        let mut scene = six_lines(cx, 32.0, 0);
        scene.handle(TEXTAREA).set_offset(point(px(0.), px(-64.)));
        scene.frame();
        reveal(&mut scene, Reveal::Nearest);
        assert_eq!((offset_y(&scene), layout_of(&scene).y), (0., 0.));
    }

    #[gpui::test]
    fn a_reveal_of_a_row_inside_the_box_moves_nothing(cx: &mut TestAppContext) {
        let mut scene = six_lines(cx, 32.0, 2);
        reveal(&mut scene, Reveal::Nearest);
        assert_eq!(offset_y(&scene), 0.);
    }

    #[gpui::test]
    fn a_reveal_keeps_a_row_above_the_bar_strip_of_a_classic_bar(cx: &mut TestAppContext) {
        let tree = textarea_tree(&[
            ("width", num(100.0)),
            ("height", num(32.0)),
            ("overflow_x", text("scroll")),
        ]);
        let mut probe = probe_holding(tree, lines_state(SIX_LINES, 2, 2));
        probe.mode = Scrollbars::Classic;
        let mut scene = BarScene::with_probe(cx, probe);
        reveal(&mut scene, Reveal::Nearest);
        assert_eq!(offset_y(&scene), -15.);
    }

    #[gpui::test]
    fn a_top_reveal_puts_a_visible_row_where_row_0_sits_at_scroll_0(cx: &mut TestAppContext) {
        let mut scene = six_lines(cx, 48.0, 2);
        reveal(&mut scene, Reveal::Top);
        assert_eq!(offset_y(&scene), -16.);
    }

    #[gpui::test]
    fn a_reveal_stops_at_the_end_of_the_scroll_range(cx: &mut TestAppContext) {
        let mut scene = six_lines(cx, 32.0, 11);
        reveal(&mut scene, Reveal::Top);
        assert_eq!(offset_y(&scene), -64.);
    }

    #[gpui::test]
    fn a_wheel_offset_stays_while_no_reveal_is_pending(cx: &mut TestAppContext) {
        let mut scene = six_lines(cx, 32.0, 11);
        scene.wheel((10., 10.), -16.);
        scene.frame();
        assert_eq!(offset_y(&scene), -16.);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::moved(11, 1)]
    #[case::not_moved(0, 0)]
    fn a_reveal_asks_for_the_next_frame_only_when_the_offset_moves(
        cx: &mut TestAppContext,
        caret: usize,
        requests: usize,
    ) {
        let mut scene = six_lines(cx, 32.0, caret);
        reveal(&mut scene, Reveal::Nearest);
        assert_eq!(scene.next_frame_requests(), requests);
    }

    /// The rows of `ab\ncd` at window x 10, y 20, 6 px per char.
    fn recorded() -> (Probe, TextInputHandler<Probe>) {
        let layout = TextControlLayout {
            x: 10.0,
            y: 20.0,
            line_height: 16.0,
            scroll: 0.0,
            multiline: true,
            rows: vec![
                row(0, 3, false, &[(0, 0.), (1, 6.), (2, 12.)]),
                row(3, 5, false, &[(3, 0.), (4, 6.), (5, 12.)]),
            ],
        };
        let probe = probe_holding(textarea_tree(&[]), lines_state("ab\ncd", 0, 0));
        probe
            .layouts_of_text_controls
            .borrow_mut()
            .insert(TEXTAREA, layout);
        let handler = TextInputHandler::new(probe.clone(), TEXTAREA, true);
        (probe, handler)
    }

    #[gpui::test]
    fn the_handler_maps_a_point_on_the_second_row_to_its_offset(cx: &mut TestAppContext) {
        let (_, mut handler) = recorded();
        let got = cx.add_empty_window().update(|window, cx| {
            handler.character_index_for_point(point(px(17.), px(40.)), window, cx)
        });
        assert_eq!(got, Some(4));
    }

    #[gpui::test]
    fn the_handler_reports_the_box_of_a_range_on_the_second_row(cx: &mut TestAppContext) {
        let (_, mut handler) = recorded();
        let got = cx
            .add_empty_window()
            .update(|window, cx| handler.bounds_for_range(3..5, window, cx));
        let want = gpui::Bounds::from_corners(point(px(10.), px(36.)), point(px(22.), px(52.)));
        assert_eq!(got, Some(want));
    }
}
