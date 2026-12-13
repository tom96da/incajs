// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The text runs of a text control: one for each drawn row.

use gpui::accesskit;
use inca_document::{TextControlState, TextField, grapheme_lengths, password_mask};

use crate::input::{Row, TextControlLayout, x_at};

/// The bytes a character of a run may take.
const MAX_CHARACTER: usize = u8::MAX as usize;

/// A position in the runs: the index of the run and of its character.
pub(super) type RunPosition = (usize, usize);

/// The runs of one frame.
pub(super) struct TextRuns {
    pub(super) nodes: Vec<accesskit::Node>,
    /// The anchor and the caret, `None` when nothing is drawn.
    pub(super) selection: Option<(RunPosition, RunPosition)>,
    pub(super) map: RunMap,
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
    len: usize,
    x: f32,
    width: f32,
}

/// The characters of `row`: its grapheme clusters, or for a password one bullet for each UTF-16
/// code unit, which share the place of their cluster.
fn characters(value: &str, row: &Row, password: bool) -> Vec<Character> {
    let mut characters = Vec::new();
    let mut at = row.start;
    for len in grapheme_lengths(&value[row.start..row.end]) {
        let cluster = &value[at..at + len];
        let mut pieces: Vec<(usize, usize)> = Vec::new();
        for (offset, c) in cluster.char_indices() {
            let real = at + offset;
            if password {
                let bullet = password_mask("x").len();
                pieces.extend(std::iter::repeat_n((real, bullet), c.len_utf16()));
            } else {
                // A character longer than a length can hold is cut between its code points.
                match pieces.last_mut() {
                    Some((_, held)) if *held + c.len_utf8() <= MAX_CHARACTER => {
                        *held += c.len_utf8();
                    }
                    _ => pieces.push((real, c.len_utf8())),
                }
            }
        }
        let x = x_at(&row.stops, at);
        #[allow(clippy::cast_precision_loss)]
        let width = (x_at(&row.stops, at + len) - x) / pieces.len() as f32;
        #[allow(clippy::cast_precision_loss)]
        characters.extend(
            pieces
                .into_iter()
                .enumerate()
                .map(|(n, (real, len))| Character {
                    real,
                    len,
                    x: x + width * n as f32,
                    width,
                }),
        );
        at += len;
    }
    characters
}

/// The runs of the control that holds `state`, drawn as `layout` at `scale`. `field` is what the
/// accessibility tree holds of it.
pub(super) fn text_runs(
    state: &TextControlState,
    field: &TextField,
    layout: &TextControlLayout,
    scale: f32,
) -> TextRuns {
    let value = state.value();
    let mut nodes = Vec::new();
    let mut map = RunMap::default();
    // Each run as a row of the masked or real value, and the byte of each of its characters there.
    let mut rows = Vec::new();
    let mut starts: Vec<Vec<usize>> = Vec::new();
    let mut at = 0;
    let mut top = layout.y;
    for row in &layout.rows {
        let characters = characters(value, row, field.password);
        let text = &value[row.start..row.end];
        let text = if field.password {
            password_mask(text)
        } else {
            text.to_owned()
        };
        let mut node = accesskit::Node::new(accesskit::Role::TextRun);
        let right = row.stops.last().map_or(0.0, |&(_, x)| x);
        node.set_bounds(accesskit::Rect {
            x0: f64::from(layout.x * scale),
            y0: f64::from(top * scale),
            x1: f64::from((layout.x + right) * scale),
            y1: f64::from((top + layout.line_height) * scale),
        });
        node.set_text_direction(accesskit::TextDirection::LeftToRight);
        node.set_character_lengths(
            characters
                .iter()
                .map(|c| u8::try_from(c.len).unwrap_or(u8::MAX))
                .collect::<Vec<_>>(),
        );
        node.set_character_positions(characters.iter().map(|c| c.x * scale).collect::<Vec<_>>());
        node.set_character_widths(
            characters
                .iter()
                .map(|c| c.width * scale)
                .collect::<Vec<_>>(),
        );
        let start = at;
        let mut held = Vec::new();
        for c in &characters {
            held.push(at);
            at += c.len;
        }
        rows.push(Row {
            start,
            end: start + text.len(),
            soft: row.soft,
            stops: Vec::new(),
        });
        node.set_value(text);
        nodes.push(node);
        starts.push(held);
        map.rows
            .push(characters.iter().map(|c| c.real).chain([row.end]).collect());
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
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp)]

    use gpui::accesskit;
    use inca_document::{TextControlState, TextField, masked_offset, password_mask};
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
    fn a_character_is_a_grapheme_cluster() {
        let value = "a👨‍👩‍👧é";
        let got = runs(value, vec![row(value, 0, value.len(), false)], false);
        let lengths = got.nodes[0].character_lengths();

        assert_eq!(lengths.len(), 3);
        assert_eq!(
            lengths.iter().map(|&l| usize::from(l)).sum::<usize>(),
            value.len()
        );
    }

    #[test]
    fn a_cluster_longer_than_a_length_holds_is_cut() {
        let value = format!("a{}", "\u{301}".repeat(200));
        let got = runs(&value, vec![row(&value, 0, value.len(), false)], false);
        let lengths = got.nodes[0].character_lengths();

        assert_eq!(lengths, [255, 146]);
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
        let got = text_runs(&state("ab", 0, 0), &field("ab", 0, 0, false), &layout, 2.0);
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
            &layout(vec![row(value, 0, 3, false), row(value, 3, 5, false)]),
            1.0,
        );

        assert_eq!(got.selection, Some(((0, 2), (0, 2))));
    }
}
