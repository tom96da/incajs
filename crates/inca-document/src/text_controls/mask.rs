// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The mask that stands for the text of a password control.

use inca_node::form::{InputKind, input_kind};
use inca_node::tree::VirtualNode;

const BULLET: char = '\u{2022}';

/// Whether `element` is an `input` in the Password state.
pub(crate) fn is_password_input(element: &VirtualNode) -> bool {
    element.is_html("input") && input_kind(element) == InputKind::Password
}

/// The masked text of the password `value`: one bullet for each UTF-16 code unit.
#[must_use]
pub fn password_mask(value: &str) -> String {
    std::iter::repeat_n(BULLET, value.encode_utf16().count()).collect()
}

/// The byte offset in [`password_mask`] of `value` that stands for the byte `offset` of `value`.
/// An offset past the end or inside a character counts as the boundary below it.
#[must_use]
pub fn masked_offset(value: &str, offset: usize) -> usize {
    let before = &value[..value.floor_char_boundary(offset)];
    before.encode_utf16().count() * BULLET.len_utf8()
}

/// Each character boundary of `value`, the end included, with its offset in [`password_mask`].
pub fn masked_offsets(value: &str) -> impl Iterator<Item = (usize, usize)> {
    let mut masked = 0;
    value
        .char_indices()
        .map(|(at, c)| (at, c.len_utf16()))
        .chain([(value.len(), 0)])
        .map(move |(at, units)| {
            let offset = (at, masked);
            masked += units * BULLET.len_utf8();
            offset
        })
}

#[cfg(test)]
mod tests {
    use super::{masked_offset, masked_offsets, password_mask};
    use rstest::rstest;

    #[test]
    fn the_mask_counts_utf16_code_units() {
        assert_eq!(password_mask("ab"), "\u{2022}\u{2022}");
        assert_eq!(masked_offset("\u{1F600}a", 4), 6);
    }

    #[test]
    fn the_masked_offsets_are_those_of_every_boundary_and_the_end() {
        let offsets: Vec<_> = masked_offsets("a\u{1F600}é").collect();

        assert_eq!(offsets, [(0, 0), (1, 3), (5, 9), (7, 12)]);
    }

    #[rstest]
    #[case::inside_a_character(2, 0)]
    #[case::past_the_end(99, 9)]
    fn a_masked_offset_falls_to_the_boundary_below(#[case] offset: usize, #[case] want: usize) {
        assert_eq!(masked_offset("\u{1F600}a", offset), want);
    }
}
