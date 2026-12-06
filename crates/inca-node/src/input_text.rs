// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The text rules of a text control: the filters of typed, pasted and composed text.

/// `text` without the chars for which [`char::is_control`] holds.
#[must_use]
pub fn typed(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// `text` without CR and LF.
#[must_use]
pub fn sanitized(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, '\r' | '\n')).collect()
}

/// `text` with each CRLF, then each remaining CR and LF, replaced by one
/// space.
#[must_use]
pub fn pasted(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

/// `text` with each CRLF, then each remaining CR, replaced by LF.
#[must_use]
pub fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// What a text control does with line breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineBreaks {
    /// A one-line control, which drops or blanks every line break.
    Strip,
    /// A multi-line control, which keeps each line break as LF.
    Keep,
}

impl LineBreaks {
    /// `text` as a script value of the control.
    #[must_use]
    pub fn value(self, text: &str) -> String {
        match self {
            Self::Strip => sanitized(text),
            Self::Keep => normalized(text),
        }
    }

    /// `text` as pasted text.
    #[must_use]
    pub fn pasted(self, text: &str) -> String {
        match self {
            Self::Strip => pasted(text),
            Self::Keep => normalized(text),
        }
    }

    /// `text` as composition text.
    #[must_use]
    pub fn composed(self, text: &str) -> String {
        match self {
            Self::Strip => sanitized(text),
            Self::Keep => normalized(text),
        }
    }

    /// `text` as typed text. A multi-line control keeps control characters other than line breaks.
    #[must_use]
    pub fn typed(self, text: &str) -> String {
        match self {
            Self::Strip => typed(text),
            Self::Keep => normalized(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[test]
    fn typed_text_drops_control_characters() {
        assert_eq!(typed("a\tb\nc\u{8}"), "abc");
    }

    #[test]
    fn sanitized_text_drops_line_breaks_only() {
        assert_eq!(sanitized("a\r\nb\tc"), "ab\tc");
    }

    #[rstest]
    #[case::lf("a\nb\tc", "a b\tc")]
    #[case::crlf("a\r\nb", "a b")]
    #[case::cr("a\rb", "a b")]
    fn pasted_text_turns_each_line_break_into_a_space(#[case] text: &str, #[case] want: &str) {
        assert_eq!(pasted(text), want);
    }

    #[rstest]
    #[case::lf("a\nb", "a\nb")]
    #[case::crlf("a\r\nb", "a\nb")]
    #[case::cr("a\rb", "a\nb")]
    #[case::crcr("a\r\rb", "a\n\nb")]
    #[case::crlfcr("a\r\n\rb", "a\n\nb")]
    fn normalized_text_turns_each_crlf_and_cr_into_lf(#[case] text: &str, #[case] want: &str) {
        assert_eq!(normalized(text), want);
    }

    #[rstest]
    #[case::strip(LineBreaks::Strip, "a\r\nb\tc", "ab\tc")]
    #[case::keep(LineBreaks::Keep, "a\r\nb\rc", "a\nb\nc")]
    fn a_script_value_follows_the_line_breaks_rule(
        #[case] rule: LineBreaks,
        #[case] text: &str,
        #[case] want: &str,
    ) {
        assert_eq!(rule.value(text), want);
    }

    #[rstest]
    #[case::strip(LineBreaks::Strip, "a\r\nb\nc", "a b c")]
    #[case::keep(LineBreaks::Keep, "a\r\nb\rc", "a\nb\nc")]
    fn pasted_text_follows_the_line_breaks_rule(
        #[case] rule: LineBreaks,
        #[case] text: &str,
        #[case] want: &str,
    ) {
        assert_eq!(rule.pasted(text), want);
    }

    #[rstest]
    #[case::strip(LineBreaks::Strip, "a\r\nb\tc", "ab\tc")]
    #[case::keep(LineBreaks::Keep, "a\r\nb\rc", "a\nb\nc")]
    fn composition_text_follows_the_line_breaks_rule(
        #[case] rule: LineBreaks,
        #[case] text: &str,
        #[case] want: &str,
    ) {
        assert_eq!(rule.composed(text), want);
    }

    #[rstest]
    #[case::strip_control(LineBreaks::Strip, "a\tb\nc\u{1}", "abc")]
    #[case::keep_tab(LineBreaks::Keep, "x\ty", "x\ty")]
    #[case::keep_control(LineBreaks::Keep, "x\u{1}y", "x\u{1}y")]
    #[case::keep_mixed(LineBreaks::Keep, "x\r\ny\nz", "x\ny\nz")]
    #[case::keep_lone_tab(LineBreaks::Keep, "\t", "\t")]
    #[case::keep_lone_lf(LineBreaks::Keep, "\n", "\n")]
    #[case::keep_lone_cr(LineBreaks::Keep, "\r", "\n")]
    #[case::keep_lone_crlf(LineBreaks::Keep, "\r\n", "\n")]
    fn typed_text_follows_the_line_breaks_rule(
        #[case] rule: LineBreaks,
        #[case] text: &str,
        #[case] want: &str,
    ) {
        assert_eq!(rule.typed(text), want);
    }
}
