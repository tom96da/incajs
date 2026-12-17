// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The text runs of a text control: one for each drawn row.

use gpui::accesskit;
use inca_document::{TextControlState, TextField, Words, password_mask};

use crate::input::{Row, TextControlLayout, x_at};

/// The characters of a run at most, since `AccessKit` holds the index of a word start in a `u8`.
const MAX_RUN: usize = u8::MAX as usize;

/// A position in the runs: the index of the run and of its character.
pub(super) type RunPosition = (usize, usize);

/// The runs of one frame.
pub(super) struct TextRuns {
    pub(super) nodes: Vec<accesskit::Node>,
    /// The anchor and the caret, `None` when nothing is drawn.
    pub(super) selection: Option<(RunPosition, RunPosition)>,
    pub(super) map: RunMap,
    /// Whether each run goes on the drawn row of the run before it.
    continued: Vec<bool>,
}

impl TextRuns {
    /// Links the runs of one row, which have the ids `ids`.
    pub(super) fn link(&mut self, ids: &[accesskit::NodeId]) {
        for run in 1..self.nodes.len() {
            if self.continued[run] {
                self.nodes[run].set_previous_on_line(ids[run - 1]);
                self.nodes[run - 1].set_next_on_line(ids[run]);
            }
        }
    }
}

/// What turns a position in the runs back into a byte of the value.
#[derive(Debug, Default)]
pub(super) struct RunMap {
    /// For each run, the byte of each character, then the byte after the run.
    pub(super) rows: Vec<Vec<usize>>,
}

impl RunMap {
    pub(super) fn byte_of(&self, run: usize, character: usize) -> Option<usize> {
        self.rows.get(run)?.get(character).copied()
    }
}

/// A character of a run: the byte of the value it stands for, its length in the run and its place
/// from the row start.
struct Character {
    real: usize,
    len: u8,
    x: f32,
    width: f32,
    word_start: bool,
}

/// The characters of `row`: its code points, which the selection can fall between, or for a
/// password one bullet for each UTF-16 code unit, which share the place of their code point.
fn characters(value: &str, row: &Row, password: bool, words: &[usize]) -> Vec<Character> {
    let bullet = password_mask("x").len();
    let mut characters = Vec::new();
    for (offset, c) in value[row.start..row.end].char_indices() {
        let real = row.start + offset;
        let (units, len) = if password {
            (c.len_utf16(), bullet)
        } else {
            (1, c.len_utf8())
        };
        let x = x_at(&row.stops, real);
        #[allow(clippy::cast_precision_loss)]
        let width = (x_at(&row.stops, real + c.len_utf8()) - x) / units as f32;
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        characters.extend((0..units).map(|unit| Character {
            real,
            len: len as u8,
            x: x + width * unit as f32,
            width,
            word_start: unit == 0 && words.binary_search(&real).is_ok(),
        }));
    }
    characters
}

/// The runs of the control that holds `state`, drawn as `layout` at `scale`. `field` is what the
/// accessibility tree holds of it, and `words` how the control cuts its value into words.
pub(super) fn text_runs(
    state: &TextControlState,
    field: &TextField,
    words: Words,
    layout: &TextControlLayout,
    scale: f32,
) -> TextRuns {
    let value = state.value();
    let words = words.starts(value);
    let mut nodes = Vec::new();
    let mut map = RunMap::default();
    let mut continued = Vec::new();
    // Each run as a row of the masked or real value, and the byte of each of its characters there.
    let mut rows = Vec::new();
    let mut starts: Vec<Vec<usize>> = Vec::new();
    let mut at = 0;
    let mut top = layout.y;
    for row in &layout.rows {
        let characters = characters(value, row, field.password, &words);
        let text = &value[row.start..row.end];
        let text = if field.password {
            password_mask(text)
        } else {
            text.to_owned()
        };
        let row_start = at;
        let right = row.stops.last().map_or(0.0, |&(_, x)| x);
        // An empty row is one empty run.
        for first in (0..characters.len().max(1)).step_by(MAX_RUN) {
            let end = characters.len().min(first + MAX_RUN);
            let run = &characters[first..end];
            let last = end == characters.len();
            let left = run.first().map_or(0.0, |c| c.x);
            let next = characters.get(end).map_or(right, |c| c.x);
            let mut node = accesskit::Node::new(accesskit::Role::TextRun);
            node.set_bounds(accesskit::Rect {
                x0: f64::from((layout.x + left) * scale),
                y0: f64::from(top * scale),
                x1: f64::from((layout.x + next) * scale),
                y1: f64::from((top + layout.line_height) * scale),
            });
            node.set_text_direction(accesskit::TextDirection::LeftToRight);
            node.set_character_lengths(run.iter().map(|c| c.len).collect::<Vec<_>>());
            node.set_character_positions(
                run.iter().map(|c| (c.x - left) * scale).collect::<Vec<_>>(),
            );
            node.set_character_widths(run.iter().map(|c| c.width * scale).collect::<Vec<_>>());
            node.set_word_starts(
                (0..=u8::MAX)
                    .zip(run)
                    .filter_map(|(index, c)| c.word_start.then_some(index))
                    .collect::<Vec<_>>(),
            );
            let start = at;
            let mut held = Vec::new();
            for c in run {
                held.push(at);
                at += usize::from(c.len);
            }
            node.set_value(&text[start - row_start..at - row_start]);
            rows.push(Row {
                start,
                end: at,
                soft: last && row.soft,
                stops: Vec::new(),
            });
            nodes.push(node);
            starts.push(held);
            let after = characters.get(end).map_or(row.end, |c| c.real);
            map.rows
                .push(run.iter().map(|c| c.real).chain([after]).collect());
            continued.push(first > 0);
        }
        top += layout.line_height;
    }
    let drawn = TextControlLayout {
        rows,
        ..TextControlLayout::default()
    };
    let position = |offset| {
        let run = drawn.row_of(offset, state.upstream());
        let character = starts[run].iter().take_while(|&&s| s < offset).count();
        (run, character)
    };
    let selection = (!nodes.is_empty()).then(|| (position(field.anchor), position(field.caret)));
    TextRuns {
        nodes,
        selection,
        map,
        continued,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp)]

    use gpui::accesskit;
    use inca_document::{TextControlState, TextField, Words, masked_offset, password_mask};
    use inca_node::LineBreaks;
    use rstest::rstest;

    use super::{TextRuns, text_runs};
    use crate::a11y::actions::{A11yRequest, request_of};
    use crate::input::{Row, TextControlLayout, stops_of};

    /// A row over `value[start..end]` whose chars are 10 px wide. A line break at its end is no
    /// stop past itself.
    fn row(value: &str, start: usize, end: usize, soft: bool) -> Row {
        let text = value[start..end].trim_end_matches('\n');
        let stops = stops_of(text, |at| {
            #[allow(clippy::cast_precision_loss)]
            let chars = text[..at].chars().count() as f32;
            chars * 10.0
        });
        Row {
            start,
            end,
            soft,
            stops: stops.into_iter().map(|(at, x)| (start + at, x)).collect(),
        }
    }

    fn layout(rows: Vec<Row>) -> TextControlLayout {
        TextControlLayout {
            x: 5.0,
            y: 7.0,
            line_height: 16.0,
            scroll: 0.0,
            multiline: true,
            rows,
        }
    }

    fn state_in(upstream: bool, value: &str, anchor: usize, caret: usize) -> TextControlState {
        TextControlState::with_text_in(LineBreaks::Keep, upstream, value, anchor, caret, &[])
    }

    fn state(value: &str, anchor: usize, caret: usize) -> TextControlState {
        state_in(false, value, anchor, caret)
    }

    fn field(value: &str, anchor: usize, caret: usize, password: bool) -> TextField {
        let (value, anchor, caret) = if password {
            (
                password_mask(value),
                masked_offset(value, anchor),
                masked_offset(value, caret),
            )
        } else {
            (value.to_owned(), anchor, caret)
        };
        TextField {
            value,
            anchor,
            caret,
            multiline: true,
            password,
        }
    }

    fn values(runs: &TextRuns) -> Vec<&str> {
        runs.nodes
            .iter()
            .filter_map(accesskit::Node::value)
            .collect()
    }

    fn runs(value: &str, rows: Vec<Row>, password: bool) -> TextRuns {
        text_runs(
            &state(value, 0, 0),
            &field(value, 0, 0, password),
            if password {
                Words::Whole
            } else {
                Words::Segmented
            },
            &layout(rows),
            1.0,
        )
    }

    #[test]
    fn each_row_is_a_run_and_a_line_break_is_one_character() {
        let value = "ab\ncd";
        let got = runs(
            value,
            vec![row(value, 0, 3, false), row(value, 3, 5, false)],
            false,
        );

        assert_eq!(values(&got), ["ab\n", "cd"]);
        assert_eq!(got.nodes[0].character_lengths(), [1, 1, 1]);
    }

    #[test]
    fn an_empty_value_gives_one_empty_run_with_the_caret_at_its_start() {
        let got = runs("", vec![row("", 0, 0, false)], false);

        assert_eq!(values(&got), [""]);
        assert_eq!(got.selection, Some(((0, 0), (0, 0))));
    }

    #[test]
    fn a_character_is_a_code_point() {
        let value = "a\u{301}😀";
        let got = runs(value, vec![row(value, 0, value.len(), false)], false);

        assert_eq!(got.nodes[0].character_lengths(), [1, 2, 4]);
    }

    #[test]
    fn a_selection_inside_a_grapheme_is_published_and_read_back() {
        let value = "a\u{301}";
        let got = text_runs(
            &state(value, 0, 1),
            &field(value, 0, 1, false),
            Words::Segmented,
            &layout(vec![row(value, 0, 3, false)]),
            1.0,
        );

        assert_eq!(got.selection, Some(((0, 0), (0, 1))));
        assert_eq!(got.map.byte_of(0, 1), Some(1));
    }

    #[test]
    fn a_row_longer_than_a_word_index_holds_is_split() {
        let value = "a".repeat(300);
        let got = text_runs(
            &state(&value, 255, 300),
            &field(&value, 255, 300, false),
            Words::Segmented,
            &layout(vec![row(&value, 0, 300, false)]),
            1.0,
        );

        assert_eq!(values(&got), ["a".repeat(255), "a".repeat(45)]);
        assert_eq!(got.selection, Some(((1, 0), (1, 45))));
        assert_eq!(got.map.byte_of(1, 0), Some(255));
        assert_eq!(got.nodes[1].bounds().map(|b| b.x0), Some(2555.0));
        assert_eq!(got.nodes[1].character_positions().map(|p| p[0]), Some(0.0));
    }

    #[rstest]
    #[case::words("ab cd", false, &[0, 3])]
    #[case::password("ab cd", true, &[0])]
    #[case::password_over_a_surrogate_pair("😀 a", true, &[0])]
    fn a_run_lists_the_starts_of_its_words(
        #[case] value: &str,
        #[case] password: bool,
        #[case] want: &[u8],
    ) {
        let got = runs(value, vec![row(value, 0, value.len(), false)], password);

        assert_eq!(got.nodes[0].word_starts(), want);
    }

    #[test]
    fn a_password_is_a_bullet_for_each_utf16_unit_of_its_text() {
        let value = "ab😀";
        let got = runs(value, vec![row(value, 0, value.len(), false)], true);

        assert_eq!(values(&got), ["\u{2022}".repeat(4)]);
        assert_eq!(got.nodes[0].character_lengths(), [3; 4]);
    }

    #[test]
    fn the_units_of_one_cluster_share_its_width() {
        let got = text_runs(
            &state("😀", 0, 0),
            &field("😀", 0, 0, true),
            Words::Segmented,
            &layout(vec![Row {
                start: 0,
                end: 4,
                soft: false,
                stops: vec![(0, 0.0), (4, 20.0)],
            }]),
            1.0,
        );

        assert_eq!(got.nodes[0].character_positions(), Some(&[0.0, 10.0][..]));
        assert_eq!(got.nodes[0].character_widths(), Some(&[10.0, 10.0][..]));
    }

    #[test]
    fn a_password_selection_is_the_masked_one_and_maps_back_to_real_bytes() {
        let value = "a😀";
        let got = text_runs(
            &state(value, 1, 5),
            &field(value, 1, 5, true),
            Words::Segmented,
            &layout(vec![row(value, 0, 5, false)]),
            1.0,
        );
        let id = accesskit::NodeId(1);
        let at = |character_index| accesskit::TextPosition {
            node: id,
            character_index,
        };
        let data = accesskit::ActionData::SetTextSelection(accesskit::TextSelection {
            anchor: at(2),
            focus: at(3),
        });
        let request = request_of(
            accesskit::Action::SetTextSelection,
            Some(&data),
            &got.map,
            &[id],
        );

        assert_eq!(got.selection, Some(((0, 1), (0, 3))));
        assert_eq!(
            request,
            Some(A11yRequest::SetTextSelection {
                anchor: 1,
                focus: 5
            })
        );
    }

    #[test]
    fn a_layout_without_rows_has_no_selection() {
        let got = runs("", vec![], false);

        assert_eq!(got.selection, None);
    }

    #[test]
    fn places_follow_the_stops_at_the_scale_and_the_scroll() {
        let layout = TextControlLayout {
            x: -15.0,
            scroll: 20.0,
            multiline: false,
            ..layout(vec![row("ab", 0, 2, false)])
        };
        let got = text_runs(
            &state("ab", 0, 0),
            &field("ab", 0, 0, false),
            Words::Segmented,
            &layout,
            2.0,
        );
        let run = &got.nodes[0];

        assert_eq!(
            run.bounds(),
            Some(accesskit::Rect {
                x0: -30.0,
                y0: 14.0,
                x1: 10.0,
                y1: 46.0
            })
        );
        assert_eq!(run.character_positions(), Some(&[0.0, 20.0][..]));
        assert_eq!(run.character_widths(), Some(&[20.0, 20.0][..]));
    }

    #[rstest]
    #[case::upstream_at_the_end_of_the_first(true, (0, 2))]
    #[case::at_the_start_of_the_next(false, (1, 0))]
    fn a_caret_at_a_soft_break_follows_its_side(
        #[case] upstream: bool,
        #[case] want: (usize, usize),
    ) {
        let value = "abcd";
        let got = text_runs(
            &state_in(upstream, value, 2, 2),
            &field(value, 2, 2, false),
            Words::Segmented,
            &layout(vec![row(value, 0, 2, true), row(value, 2, 4, false)]),
            1.0,
        );

        assert_eq!(got.selection, Some((want, want)));
    }

    #[test]
    fn a_backward_selection_keeps_the_anchor_after_the_caret() {
        let got = text_runs(
            &state("ab", 2, 0),
            &field("ab", 2, 0, false),
            Words::Segmented,
            &layout(vec![row("ab", 0, 2, false)]),
            1.0,
        );

        assert_eq!(got.selection, Some(((0, 2), (0, 0))));
    }

    #[test]
    fn a_caret_before_a_line_break_sits_on_it() {
        let value = "ab\ncd";
        let got = text_runs(
            &state(value, 2, 2),
            &field(value, 2, 2, false),
            Words::Segmented,
            &layout(vec![row(value, 0, 3, false), row(value, 3, 5, false)]),
            1.0,
        );

        assert_eq!(got.selection, Some(((0, 2), (0, 2))));
    }
}
