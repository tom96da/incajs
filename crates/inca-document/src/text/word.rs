// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The stops of a word move or a word delete in a text control.

use std::ops::Range;

use icu_segmenter::WordSegmenter;
use icu_segmenter::options::WordBreakInvariantOptions;

/// How a text control cuts its value into words.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Words {
    /// The stops of the Unicode word breaks, with the dictionary cuts of Chinese and Japanese.
    #[default]
    Segmented,
    /// The whole value is one word.
    Whole,
}

impl Words {
    /// The byte offset of the start of each word of `text`, in order.
    #[must_use]
    pub fn starts(self, text: &str) -> Vec<usize> {
        match self {
            Self::Segmented => units(text).into_iter().map(|unit| unit.start).collect(),
            Self::Whole => (!text.is_empty()).then_some(0).into_iter().collect(),
        }
    }

    /// The word stop before `from`, 0 when there is none.
    #[must_use]
    pub fn back(self, text: &str, from: usize) -> usize {
        match self {
            Self::Segmented => word_back(text, from),
            Self::Whole => 0,
        }
    }

    /// The word stop after `from`, the length of `text` when there is none.
    #[must_use]
    pub fn forward(self, text: &str, from: usize) -> usize {
        match self {
            Self::Segmented => word_forward(text, from),
            Self::Whole => text.len(),
        }
    }
}

/// Whether `c` cuts a word segment into pieces, as `.` between two digits does not.
fn splits(c: char, before: Option<char>, after: Option<char>) -> bool {
    match c {
        '.' => !(before.is_some_and(char::is_numeric) && after.is_some_and(char::is_numeric)),
        ':' | '\u{FF0E}' => true,
        _ => false,
    }
}

/// Appends a stop unit. A punctuation unit joins an adjacent one before it.
fn push(units: &mut Vec<(Range<usize>, bool)>, range: Range<usize>, punctuation: bool) {
    if punctuation
        && let Some((last, true)) = units.last_mut()
        && last.end == range.start
    {
        last.end = range.end;
    } else {
        units.push((range, punctuation));
    }
}

/// The stop units of `text`: the words and the runs of punctuation, in order, without the spaces.
fn units(text: &str) -> Vec<Range<usize>> {
    let breaks: Vec<usize> = WordSegmenter::new_dictionary(WordBreakInvariantOptions::default())
        .segment_str(text)
        .collect();
    let mut units = Vec::new();
    for pair in breaks.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let segment = &text[start..end];
        if segment.chars().all(char::is_whitespace) {
            continue;
        }
        if !segment.chars().any(char::is_alphanumeric) {
            push(&mut units, start..end, true);
            continue;
        }
        let chars: Vec<(usize, char)> = segment.char_indices().collect();
        let mut piece = 0;
        for (i, &(at, c)) in chars.iter().enumerate() {
            let before = i.checked_sub(1).map(|i| chars[i].1);
            let after = chars.get(i + 1).map(|&(_, c)| c);
            if !splits(c, before, after) {
                continue;
            }
            if piece < at {
                push(&mut units, start + piece..start + at, false);
            }
            piece = at + c.len_utf8();
            push(&mut units, start + at..start + piece, true);
        }
        if piece < segment.len() {
            push(&mut units, start + piece..end, false);
        }
    }
    units.into_iter().map(|(range, _)| range).collect()
}

/// The start and the end of the hard line of `from`: the offset after the last LF before it and
/// the offset of the first LF at or after it, the ends of the text when there is none.
fn hard_line(text: &str, from: usize) -> (usize, usize) {
    let start = text[..from].rfind('\n').map_or(0, |at| at + 1);
    let end = text[from..].find('\n').map_or(text.len(), |at| from + at);
    (start, end)
}

/// The start of the last stop unit of the hard line of `from` that starts before `from`, the
/// start of the line when there is none.
fn word_back(text: &str, from: usize) -> usize {
    let (start, end) = hard_line(text, from);
    units(&text[start..end])
        .into_iter()
        .take_while(|unit| start + unit.start < from)
        .last()
        .map_or(start, |unit| start + unit.start)
}

/// The end of the first stop unit of the hard line of `from` that ends after `from`, the end of
/// the line when there is none. From the end of a line that an LF ends, the offset after the LF.
fn word_forward(text: &str, from: usize) -> usize {
    let (start, end) = hard_line(text, from);
    if from == end && end < text.len() {
        return end + 1;
    }
    units(&text[start..end])
        .into_iter()
        .find(|unit| start + unit.end > from)
        .map_or(end, |unit| start + unit.end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    /// The stops that moving forward from 0 reaches, and the stops that moving back from the end
    /// reaches, in UTF-16 offsets.
    fn stops(text: &str) -> (Vec<usize>, Vec<usize>) {
        let units = |at: usize| text[..at].encode_utf16().count();
        let mut forward = vec![];
        let mut at = 0;
        while at < text.len() {
            at = Words::Segmented.forward(text, at);
            forward.push(units(at));
        }
        let mut back = vec![];
        let mut at = text.len();
        while at > 0 {
            at = Words::Segmented.back(text, at);
            back.push(units(at));
        }
        (forward, back)
    }

    #[rstest]
    #[case::gap("foo bar  baz", vec![3, 7, 12], vec![9, 4, 0])]
    #[case::punctuation("foo-bar foo_bar", vec![3, 4, 7, 15], vec![8, 4, 3, 0])]
    #[case::joins("can't 12.5 3,000", vec![5, 10, 16], vec![11, 6, 0])]
    #[case::merged_punctuation("  ..  ", vec![4, 6], vec![2, 0])]
    #[case::emoji("a😀b c", vec![1, 3, 4, 6], vec![5, 3, 1, 0])]
    #[case::dot("foo.bar", vec![3, 4, 7], vec![4, 3, 0])]
    #[case::colon("foo:bar", vec![3, 4, 7], vec![4, 3, 0])]
    #[case::fullwidth_dot("foo．bar", vec![3, 4, 7], vec![4, 3, 0])]
    #[case::initials("a.b.c", vec![1, 2, 3, 4, 5], vec![4, 3, 2, 1, 0])]
    #[case::abbreviation("e.g. x", vec![1, 2, 3, 4, 6], vec![5, 3, 2, 1, 0])]
    #[case::digit_beside_a_letter("x.1 1.x", vec![1, 2, 3, 5, 6, 7], vec![6, 5, 4, 2, 1, 0])]
    #[case::middle_dot("foo·bar", vec![7], vec![0])]
    #[case::right_quote("don’t", vec![5], vec![0])]
    #[case::apostrophe("foo'bar", vec![7], vec![0])]
    #[case::decimal("12.5", vec![4], vec![0])]
    #[case::japanese("日本語のテキスト", vec![3, 4, 8], vec![4, 3, 0])]
    #[case::sentence(
        "私は東京に住んでいます",
        vec![1, 2, 4, 5, 6, 8, 10, 11],
        vec![10, 8, 6, 5, 4, 2, 1, 0]
    )]
    #[case::place("東京都庁", vec![2, 4], vec![2, 0])]
    #[case::chinese("我们是中国人", vec![2, 3, 6], vec![3, 2, 0])]
    #[case::mixed("漢字かなカナabc", vec![2, 4, 6, 9], vec![6, 4, 2, 0])]
    fn words_stop_at_the_ends_and_starts_of_units(
        #[case] text: &str,
        #[case] forward: Vec<usize>,
        #[case] back: Vec<usize>,
    ) {
        assert_eq!(stops(text), (forward, back));
    }

    #[rstest]
    #[case::segmented(Words::Segmented, "foo, bar\nbaz", &[0, 3, 5, 9])]
    #[case::whole(Words::Whole, "foo bar", &[0])]
    #[case::empty(Words::Whole, "", &[])]
    fn the_word_starts_follow_the_cut_of_the_control(
        #[case] words: Words,
        #[case] text: &str,
        #[case] want: &[usize],
    ) {
        assert_eq!(words.starts(text), want);
    }

    #[rstest]
    #[case::inside_a_line("foo\nbar", 0, 3)]
    #[case::from_a_line_end_past_the_lf("foo\nbar", 3, 4)]
    #[case::into_the_last_line("foo\nbar", 4, 7)]
    #[case::from_the_value_end("foo\nbar", 7, 7)]
    #[case::to_the_line_end_when_no_unit_ends_after("foo \nbar", 3, 4)]
    fn a_word_forward_stays_in_the_hard_line_and_passes_its_lf(
        #[case] text: &str,
        #[case] from: usize,
        #[case] want: usize,
    ) {
        assert_eq!(Words::Segmented.forward(text, from), want);
    }

    #[rstest]
    #[case::from_the_value_end("foo\nbar", 7, 4)]
    #[case::inside_the_last_line("foo\nbar", 5, 4)]
    #[case::at_a_line_start_it_stays("foo\nbar", 4, 4)]
    #[case::inside_the_first_line("foo\nbar", 3, 0)]
    #[case::to_the_line_start_when_no_unit_starts_before("foo\n  bar", 6, 4)]
    fn a_word_back_stays_in_the_hard_line(
        #[case] text: &str,
        #[case] from: usize,
        #[case] want: usize,
    ) {
        assert_eq!(Words::Segmented.back(text, from), want);
    }

    #[test]
    fn spaces_alone_have_no_stop() {
        assert_eq!(Words::Segmented.back("   ", 3), 0);
        assert_eq!(Words::Segmented.forward("   ", 0), 3);
    }

    #[rstest]
    #[case::from_start(0)]
    #[case::from_middle(4)]
    #[case::from_end(11)]
    fn the_whole_value_is_one_word(#[case] from: usize) {
        assert_eq!(Words::Whole.back("foo bar baz", from), 0);
        assert_eq!(Words::Whole.forward("foo bar baz", from), 11);
    }
}
