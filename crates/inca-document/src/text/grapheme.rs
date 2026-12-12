// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The grapheme clusters of a text, the unit the caret moves by.

use unicode_segmentation::UnicodeSegmentation;

/// The UTF-8 length of each grapheme cluster of `text`, in order.
#[must_use]
pub fn grapheme_lengths(text: &str) -> Vec<usize> {
    text.graphemes(true).map(str::len).collect()
}

#[cfg(test)]
mod tests {
    use super::grapheme_lengths;

    #[test]
    fn a_family_emoji_is_one_cluster() {
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";

        assert_eq!(grapheme_lengths(family), [family.len()]);
    }

    #[test]
    fn a_crlf_is_one_cluster() {
        assert_eq!(grapheme_lengths("a\r\nb"), [1, 2, 1]);
    }
}
