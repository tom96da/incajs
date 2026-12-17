// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where the last frame drew the text of an `input` or `textarea` node, and the platform's
//! text input calls. The text state itself is in `inca_document::text`.

use std::ops::Range;

use gpui::{Bounds, LineLayout, Pixels, point, px};

/// The width of the caret bar in pixels.
pub const CARET_WIDTH: f32 = 1.0;

/// A call of the platform's text input. Ranges are UTF-16 code units of the
/// value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputRequest {
    /// Replaces `range`, or the composition or selection without one, with
    /// `text`.
    Replace {
        range: Option<Range<usize>>,
        text: String,
    },
    /// Replaces as `Replace` does and marks `text` as the composition.
    /// `selected` is relative to `text`.
    Mark {
        range: Option<Range<usize>>,
        text: String,
        selected: Option<Range<usize>>,
    },
    /// Ends the composition and keeps its text.
    Unmark,
    /// Selects `range`.
    Select(Range<usize>),
}

/// Where the last frame drew the text of a text control.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextControlLayout {
    /// The window x of the text start, with the scroll applied.
    pub x: f32,
    /// The window y of the first row.
    pub y: f32,
    /// The height of a row.
    pub line_height: f32,
    /// How far the text of a one-line control is shifted left. 0 for a multi-line control.
    pub scroll: f32,
    /// Whether the control has several rows. A one-line layout reads x only.
    pub multiline: bool,
    /// The drawn rows. They cover the value without gaps.
    pub rows: Vec<Row>,
}

/// One drawn row of a text control.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    /// The offset of the first char of the row.
    pub start: usize,
    /// The offset after the row, which is the start of the next row.
    pub end: usize,
    /// Whether the row ends at a soft wrap and not at a line break or the end of the value.
    pub soft: bool,
    /// The caret places of the row, each with its x from the row start.
    pub stops: Vec<(usize, f32)>,
}

impl Row {
    /// The offset of the last caret place: the line break of a hard row, `end` otherwise.
    fn last_stop(&self) -> usize {
        self.stops.last().map_or(self.start, |&(at, _)| at)
    }

    /// Whether the row ends with a line break.
    fn has_line_break(&self) -> bool {
        !self.soft && self.end > self.last_stop()
    }
}

/// A painted stretch of one row: x positions from the row start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    /// The index of the row.
    pub row: usize,
    /// The x of the start of the stretch.
    pub from: f32,
    /// The x of the end of the stretch.
    pub to: f32,
}

/// What a frame paints over the text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Highlights {
    pub selection: Vec<Span>,
    /// The row and the x from the row start of the caret bar.
    pub caret: Option<(usize, f32)>,
}

impl TextControlLayout {
    /// The offset of the row of a stop nearest to the window point `(x, y)`, and whether it is
    /// the end of a soft row. A multi-line control answers 0 above its rows and the end of the
    /// value below them, and a one-line control reads x only. The earlier stop wins a tie, and 0
    /// answers without rows.
    #[must_use]
    pub fn offset_at(&self, x: f32, y: f32) -> (usize, bool) {
        let Some(last) = self.rows.last() else {
            return (0, false);
        };
        let row = if self.multiline {
            let below = y - self.y;
            if below < 0.0 {
                return (0, false);
            }
            if below >= self.line_height * count(self.rows.len()) {
                return (last.end, false);
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let at = (below / self.line_height) as usize;
            &self.rows[at.min(self.rows.len() - 1)]
        } else {
            &self.rows[0]
        };
        let x = x - self.x;
        let at = nearest(&row.stops, x).map_or(0, |&(at, _)| at);
        (at, row.soft && at == row.end)
    }

    /// The index of the row `offset` is drawn on. An offset that ends a soft row is on that row
    /// when `upstream` and on the next one otherwise. The value end is on the last row.
    #[must_use]
    pub fn row_of(&self, offset: usize, upstream: bool) -> usize {
        row_index(&self.rows, offset, upstream)
    }

    /// The x from the row start of `offset` and the index of its row.
    #[must_use]
    pub fn point_of(&self, offset: usize, upstream: bool) -> (f32, usize) {
        let row = self.row_of(offset, upstream);
        let x = self
            .rows
            .get(row)
            .map_or(0.0, |row| x_at(&row.stops, offset));
        (x, row)
    }

    /// The stop nearest to `goal_x` in the row `rows` away from the row of `offset`, the end of
    /// a soft row left out. `None` past the first or the last row.
    #[must_use]
    pub fn vertical(
        &self,
        offset: usize,
        upstream: bool,
        goal_x: f32,
        rows: isize,
    ) -> Option<usize> {
        let target = isize::try_from(self.row_of(offset, upstream))
            .ok()?
            .checked_add(rows)?;
        let row = self.rows.get(usize::try_from(target).ok()?)?;
        let stops = row
            .stops
            .iter()
            .filter(|&&(at, _)| !(row.soft && at == row.end));
        nearest_of(stops, goal_x).map(|&(at, _)| at)
    }

    /// The start of the row `offset` is drawn on.
    #[must_use]
    pub fn row_start(&self, offset: usize, upstream: bool) -> usize {
        self.rows
            .get(self.row_of(offset, upstream))
            .map_or(0, |row| row.start)
    }

    /// The last caret place of the row `offset` is drawn on, with whether that row is soft.
    #[must_use]
    pub fn row_end(&self, offset: usize, upstream: bool) -> (usize, bool) {
        self.rows
            .get(self.row_of(offset, upstream))
            .map_or((0, false), |row| (row.last_stop(), row.soft))
    }

    /// The window box of `range` on the row of its start, up to the range end or the last caret
    /// place of that row. `None` before a frame recorded a layout.
    #[must_use]
    pub fn bounds_of(&self, range: &Range<usize>) -> Option<Bounds<Pixels>> {
        let row = self.rows.get(self.row_of(range.start, false))?;
        let top = self.y + self.line_height * count(self.row_of(range.start, false));
        let end = range.end.min(row.last_stop());
        Some(Bounds::from_corners(
            point(px(self.x + x_at(&row.stops, range.start)), px(top)),
            point(
                px(self.x + x_at(&row.stops, end)),
                px(top + self.line_height),
            ),
        ))
    }
}

/// A row count as a length factor.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn count(rows: usize) -> f32 {
    rows as f32
}

fn row_index(rows: &[Row], offset: usize, upstream: bool) -> usize {
    rows.iter()
        .position(|row| {
            row.start <= offset && (offset < row.end || (row.soft && upstream && offset == row.end))
        })
        .unwrap_or(rows.len().saturating_sub(1))
}

/// The stop nearest to `x`. The earlier stop wins a tie.
fn nearest(stops: &[(usize, f32)], x: f32) -> Option<&(usize, f32)> {
    nearest_of(stops.iter(), x)
}

fn nearest_of<'a>(
    stops: impl Iterator<Item = &'a (usize, f32)>,
    x: f32,
) -> Option<&'a (usize, f32)> {
    stops.min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
}

/// The x of the stop at `offset`, else of the last stop below it, else 0.
#[must_use]
pub fn x_at(stops: &[(usize, f32)], offset: usize) -> f32 {
    let after = stops.partition_point(|&(at, _)| at <= offset);
    after.checked_sub(1).map_or(0.0, |last| stops[last].1)
}

/// The x of every byte offset of a text of `len` bytes shaped as `layout`, the end included. An
/// offset takes the x of the first glyph in stream order at or after it, as `x_for_index` gives,
/// in one pass over the glyphs.
#[must_use]
pub fn glyph_xs(layout: &LineLayout, len: usize) -> Vec<f32> {
    let mut xs = vec![f32::from(layout.width); len + 1];
    let mut next = 0;
    for glyph in layout.runs.iter().flat_map(|run| &run.glyphs) {
        if glyph.index >= next {
            if let Some(span) = xs.get_mut(next..=glyph.index.min(len)) {
                span.fill(f32::from(glyph.position.x));
            }
            next = glyph.index.saturating_add(1);
        }
    }
    xs
}

/// The stop of every char boundary of `text`, the end included, with the x
/// that `x_for` gives it.
#[must_use]
pub fn stops_of(text: &str, x_for: impl Fn(usize) -> f32) -> Vec<(usize, f32)> {
    let mut stops: Vec<_> = text.char_indices().map(|(at, _)| (at, x_for(at))).collect();
    stops.push((text.len(), x_for(text.len())));
    stops
}

/// The scroll that keeps the caret inside a box `width` wide, starting from
/// `scroll`, for a text `line_width` wide.
#[must_use]
pub fn scroll_to_caret(scroll: f32, caret: f32, line_width: f32, width: f32) -> f32 {
    let room = (width - CARET_WIDTH).max(0.0);
    let scroll = if caret < scroll {
        caret
    } else if caret > scroll + room {
        caret - room
    } else {
        scroll
    };
    scroll.clamp(0.0, (line_width + CARET_WIDTH - width).max(0.0))
}

/// What to paint for `selection` and `caret` over `rows`. A selected line break paints `space`
/// wide at the end of its row. Nothing paints while the node is not `focused`.
#[must_use]
pub fn highlights(
    rows: &[Row],
    selection: &Range<usize>,
    caret: usize,
    upstream: bool,
    space: f32,
    focused: bool,
) -> Highlights {
    if !focused {
        return Highlights::default();
    }
    if selection.is_empty() {
        let at = row_index(rows, caret, upstream);
        return Highlights {
            selection: Vec::new(),
            caret: rows.get(at).map(|row| (at, x_at(&row.stops, caret))),
        };
    }
    let selection = rows
        .iter()
        .enumerate()
        .filter_map(|(at, row)| {
            let (last, from) = (row.last_stop(), selection.start.max(row.start));
            let to = selection.end.min(last);
            let line_break =
                row.has_line_break() && selection.start <= last && last < selection.end;
            if from > to || (from == to && !line_break) {
                return None;
            }
            let end = x_at(&row.stops, to) + if line_break { space } else { 0.0 };
            Some(Span {
                row: at,
                from: x_at(&row.stops, from),
                to: end,
            })
        })
        .collect();
    Highlights {
        selection,
        caret: None,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::unwrap_used)]

    use super::*;
    use rstest::rstest;

    /// A row of 6 px chars whose stops run from `start` to `last`, ending at `end`.
    fn row(start: usize, last: usize, end: usize, soft: bool) -> Row {
        #[allow(clippy::cast_precision_loss)]
        let stops = (start..=last)
            .map(|at| (at, (at - start) as f32 * 6.0))
            .collect();
        Row {
            start,
            end,
            soft,
            stops,
        }
    }

    /// A layout whose text starts at window x 10 and y 20, with 16 px rows.
    pub(crate) fn laid_out(multiline: bool, rows: Vec<Row>) -> TextControlLayout {
        TextControlLayout {
            x: 10.0,
            y: 20.0,
            line_height: 16.0,
            scroll: 0.0,
            multiline,
            rows,
        }
    }

    /// `ab\ncd`.
    fn two_lines() -> TextControlLayout {
        laid_out(true, vec![row(0, 2, 3, false), row(3, 5, 5, false)])
    }

    /// `aaaa bbbb` wrapped after the space.
    fn soft_wrapped() -> TextControlLayout {
        laid_out(true, vec![row(0, 5, 5, true), row(5, 9, 9, false)])
    }

    /// `a\n\nb`.
    fn empty_middle() -> TextControlLayout {
        laid_out(
            true,
            vec![
                row(0, 1, 2, false),
                row(2, 2, 3, false),
                row(3, 4, 4, false),
            ],
        )
    }

    /// `a\n`.
    fn ends_in_a_line_break() -> TextControlLayout {
        laid_out(true, vec![row(0, 1, 2, false), row(2, 2, 2, false)])
    }

    #[rstest]
    #[case::exact(&[(0, 0.0), (3, 12.0), (6, 24.0)], 3, 12.0)]
    #[case::between(&[(0, 0.0), (3, 12.0), (6, 24.0)], 4, 12.0)]
    #[case::empty(&[], 3, 0.0)]
    fn x_at_reads_the_stop_of_an_offset(
        #[case] stops: &[(usize, f32)],
        #[case] offset: usize,
        #[case] want: f32,
    ) {
        assert_eq!(x_at(stops, offset), want);
    }

    #[rstest]
    #[case::a_missing_glyph_takes_the_next(&[0, 2, 3], 4, &[0., 6., 6., 12., 18.])]
    #[case::right_to_left_runs_against_the_byte_order(
        &[7, 6, 5, 4, 3, 2, 1, 0], 8, &[0., 0., 0., 0., 0., 0., 0., 0., 48.]
    )]
    fn glyph_xs_gives_the_x_that_x_for_index_gives(
        #[case] indices: &[usize],
        #[case] len: usize,
        #[case] want: &[f32],
    ) {
        let layout = crate::tests::shaped(indices, len);
        let by_index: Vec<f32> = (0..=len)
            .map(|at| f32::from(layout.x_for_index(at)))
            .collect();
        assert_eq!(
            (glyph_xs(&layout, len), by_index),
            (want.to_vec(), want.to_vec())
        );
    }

    #[test]
    fn glyph_xs_survives_a_glyph_index_past_the_end() {
        let layout = crate::tests::shaped(&[0, 9, 12], 4);
        assert_eq!(glyph_xs(&layout, 4), [0., 6., 6., 6., 6.]);
    }

    #[rstest]
    #[case::ascii("ab", &[0, 1, 2])]
    #[case::wide("é😀", &[0, 2, 6])]
    #[case::empty("", &[0])]
    fn stops_of_lists_every_char_boundary(#[case] value: &str, #[case] offsets: &[usize]) {
        #[allow(clippy::cast_precision_loss)]
        let x_for = |at: usize| at as f32 * 2.0;
        let want: Vec<_> = offsets.iter().map(|&at| (at, x_for(at))).collect();
        assert_eq!(stops_of(value, x_for), want);
    }

    #[rstest]
    #[case::inside(0.0, 10.0, 50.0, 30.0, 0.0)]
    #[case::right(0.0, 40.0, 60.0, 30.0, 11.0)]
    #[case::left(20.0, 5.0, 60.0, 30.0, 5.0)]
    #[case::short_line(50.0, 10.0, 10.0, 30.0, 0.0)]
    #[case::end(0.0, 60.0, 60.0, 30.0, 31.0)]
    fn scroll_to_caret_keeps_the_caret_in_the_box(
        #[case] scroll: f32,
        #[case] caret: f32,
        #[case] line_width: f32,
        #[case] width: f32,
        #[case] want: f32,
    ) {
        assert_eq!(scroll_to_caret(scroll, caret, line_width, width), want);
    }

    #[rstest]
    #[case::row_start(two_lines(), 3, false, 1)]
    #[case::inside(two_lines(), 1, false, 0)]
    #[case::line_break_offset(two_lines(), 2, false, 0)]
    #[case::value_end(two_lines(), 5, false, 1)]
    #[case::soft_end_upstream(soft_wrapped(), 5, true, 0)]
    #[case::soft_end_downstream(soft_wrapped(), 5, false, 1)]
    #[case::empty_last_row(ends_in_a_line_break(), 2, false, 1)]
    fn row_of_reads_the_row_an_offset_is_drawn_on(
        #[case] layout: TextControlLayout,
        #[case] offset: usize,
        #[case] upstream: bool,
        #[case] want: usize,
    ) {
        assert_eq!(layout.row_of(offset, upstream), want);
    }

    #[rstest]
    #[case::above_the_rows(two_lines(), 99.0, 5.0, (0, false))]
    #[case::inside(two_lines(), 17.0, 37.0, (4, false))]
    #[case::below_the_rows(two_lines(), 10.0, 99.0, (5, false))]
    #[case::right_of_a_soft_row(soft_wrapped(), 99.0, 25.0, (5, true))]
    #[case::right_of_the_last_row(soft_wrapped(), 99.0, 40.0, (9, false))]
    #[case::one_line_above(laid_out(false, vec![row(0, 3, 3, false)]), 17.0, 0.0, (1, false))]
    #[case::one_line_below(laid_out(false, vec![row(0, 3, 3, false)]), 29.0, 99.0, (3, false))]
    #[case::tie_goes_to_the_earlier_stop(laid_out(false, vec![row(0, 3, 3, false)]), 13.0, 25.0, (0, false))]
    #[case::no_rows(TextControlLayout::default(), 13.0, 25.0, (0, false))]
    fn offset_at_finds_the_nearest_stop_of_the_row_under_the_point(
        #[case] layout: TextControlLayout,
        #[case] x: f32,
        #[case] y: f32,
        #[case] want: (usize, bool),
    ) {
        assert_eq!(layout.offset_at(x, y), want);
    }

    #[test]
    fn offset_at_reads_the_scroll_of_a_one_line_layout_through_its_x() {
        let layout = TextControlLayout {
            x: -6.0,
            ..laid_out(false, vec![row(0, 3, 3, false)])
        };
        assert_eq!(layout.offset_at(0.0, 20.0), (1, false));
    }

    #[rstest]
    #[case::within(two_lines(), 1, false, 6.0, 1, Some(4))]
    #[case::goal_past_the_row(two_lines(), 1, false, 99.0, 1, Some(5))]
    #[case::up(two_lines(), 4, false, 6.0, -1, Some(1))]
    #[case::past_the_first_row(two_lines(), 1, false, 6.0, -1, None)]
    #[case::past_the_last_row(two_lines(), 4, false, 6.0, 1, None)]
    #[case::soft_end_left_out(soft_wrapped(), 7, false, 99.0, -1, Some(4))]
    #[case::from_an_upstream_caret(soft_wrapped(), 5, true, 6.0, 1, Some(6))]
    #[case::into_an_empty_row(empty_middle(), 1, false, 6.0, 1, Some(2))]
    fn vertical_finds_the_stop_nearest_the_goal_in_another_row(
        #[case] layout: TextControlLayout,
        #[case] offset: usize,
        #[case] upstream: bool,
        #[case] goal: f32,
        #[case] rows: isize,
        #[case] want: Option<usize>,
    ) {
        assert_eq!(layout.vertical(offset, upstream, goal, rows), want);
    }

    #[rstest]
    #[case::hard_row_start(two_lines(), 4, false, 3, (5, false))]
    #[case::hard_row_ends_at_its_line_break(two_lines(), 1, false, 0, (2, false))]
    #[case::soft_row_end(soft_wrapped(), 2, false, 0, (5, true))]
    #[case::upstream_caret_starts_the_soft_row(soft_wrapped(), 5, true, 0, (5, true))]
    #[case::downstream_caret_starts_the_next_row(soft_wrapped(), 5, false, 5, (9, false))]
    #[case::empty_row(empty_middle(), 2, false, 2, (2, false))]
    fn the_row_of_the_caret_gives_its_bounds(
        #[case] layout: TextControlLayout,
        #[case] offset: usize,
        #[case] upstream: bool,
        #[case] start: usize,
        #[case] end: (usize, bool),
    ) {
        assert_eq!(layout.row_start(offset, upstream), start);
        assert_eq!(layout.row_end(offset, upstream), end);
    }

    #[test]
    fn point_of_gives_the_x_from_the_row_start_and_the_row() {
        assert_eq!(two_lines().point_of(4, false), (6.0, 1));
    }

    #[rstest]
    #[case::one_row(two_lines(), 0..2, Some((10.0, 20.0, 22.0, 36.0)))]
    #[case::across_rows_stops_at_the_row_end(two_lines(), 1..5, Some((16.0, 20.0, 22.0, 36.0)))]
    #[case::second_row(two_lines(), 4..5, Some((16.0, 36.0, 22.0, 52.0)))]
    #[case::unrecorded(TextControlLayout::default(), 1..2, None)]
    fn bounds_of_reads_the_box_on_the_row_of_the_range_start(
        #[case] layout: TextControlLayout,
        #[case] range: Range<usize>,
        #[case] want: Option<(f32, f32, f32, f32)>,
    ) {
        let want = want.map(|(left, top, right, bottom)| {
            Bounds::from_corners(point(px(left), px(top)), point(px(right), px(bottom)))
        });
        assert_eq!(layout.bounds_of(&range), want);
    }

    #[rstest]
    #[case::unfocused(0..2, false, vec![], None)]
    #[case::unfocused_caret(1..1, false, vec![], None)]
    #[case::caret(1..1, true, vec![], Some((0, 6.0)))]
    #[case::selection_on_one_row(0..2, true, vec![Span { row: 0, from: 0.0, to: 12.0 }], None)]
    fn highlights_show_only_while_focused(
        #[case] selection: Range<usize>,
        #[case] focused: bool,
        #[case] want_selection: Vec<Span>,
        #[case] want_caret: Option<(usize, f32)>,
    ) {
        let rows = [row(0, 2, 2, false)];
        let got = highlights(&rows, &selection, selection.end, false, 6.0, focused);
        let want = Highlights {
            selection: want_selection,
            caret: want_caret,
        };
        assert_eq!(got, want);
    }

    #[test]
    fn highlights_paint_a_selected_empty_row_as_a_space() {
        let rows = empty_middle().rows;
        let got = highlights(&rows, &(2..3), 3, false, 6.0, true);
        assert_eq!(
            got.selection,
            [Span {
                row: 1,
                from: 0.0,
                to: 6.0
            }]
        );
    }

    #[test]
    fn highlights_leave_a_selection_ending_at_a_soft_wrap_on_its_row() {
        let rows = soft_wrapped().rows;
        let got = highlights(&rows, &(2..5), 5, false, 6.0, true);
        assert_eq!(
            got.selection,
            [Span {
                row: 0,
                from: 12.0,
                to: 30.0
            }]
        );
    }
}
