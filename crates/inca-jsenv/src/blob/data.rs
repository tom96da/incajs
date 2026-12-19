// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The data of a `Blob` and the instance that holds it.

use std::sync::Arc;

// `BlobInstance` derives `JsLifetime`, and the class holds plain bytes and no JS value.
#[allow(clippy::disallowed_types)]
use rquickjs::JsLifetime;

use crate::class::plain_class;

/// The bytes and the type of a `Blob`. A slice shares the bytes of the `Blob` it was cut from.
#[derive(Clone)]
pub struct BlobData {
    bytes: Arc<[u8]>,
    start: usize,
    end: usize,
    kind: Arc<str>,
}

impl BlobData {
    /// The data of the bytes `bytes` and the type `kind`, which the caller has normalized.
    pub(crate) fn new(bytes: Vec<u8>, kind: &str) -> Self {
        let end = bytes.len();
        Self {
            bytes: Arc::from(bytes),
            start: 0,
            end,
            kind: Arc::from(kind),
        }
    }

    /// The bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes[self.start..self.end]
    }

    /// The media type, an empty string when the `Blob` has none.
    #[must_use]
    pub fn content_type(&self) -> &str {
        &self.kind
    }

    /// The number of bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.end - self.start
    }

    /// Whether there are no bytes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The bytes from `start` up to `end`, as "slice blob" gives them: a negative bound counts
    /// from the end and a bound past the end is the end. The result shares the bytes.
    pub(crate) fn slice(&self, start: i64, end: i64, kind: &str) -> Self {
        let size = self.len();
        let from = relative(start, size);
        let to = relative(end, size).max(from);
        Self {
            bytes: Arc::clone(&self.bytes),
            start: self.start + from,
            end: self.start + to,
            kind: Arc::from(kind),
        }
    }
}

/// The position `value` names in `size` bytes, between 0 and `size`.
fn relative(value: i64, size: usize) -> usize {
    let magnitude = usize::try_from(value.unsigned_abs()).unwrap_or(usize::MAX);
    if value < 0 {
        size.saturating_sub(magnitude)
    } else {
        magnitude.min(size)
    }
}

/// `kind` as a `Blob` stores it: empty when it holds a character outside U+0020..U+007E, else in
/// ASCII lower case.
pub(crate) fn normalized_type(kind: &str) -> String {
    if kind.chars().all(|c| ('\u{20}'..='\u{7E}').contains(&c)) {
        kind.to_ascii_lowercase()
    } else {
        String::new()
    }
}

/// A `Blob` instance.
// `BlobInstance` holds plain bytes and no JS value, so the derive is sound.
#[allow(clippy::disallowed_macros)]
#[derive(JsLifetime)]
pub(super) struct BlobInstance(pub(super) BlobData);

plain_class!(BlobInstance, "Blob");

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn data() -> BlobData {
        BlobData::new(b"0123456789".to_vec(), "text/x")
    }

    #[rstest]
    #[case::whole(0, i64::MAX, b"0123456789")]
    #[case::negative_start(-3, i64::MAX, b"789")]
    #[case::negative_end(0, -3, b"0123456")]
    #[case::start_past_the_end(20, i64::MAX, b"")]
    #[case::end_past_the_end(8, 99, b"89")]
    #[case::start_after_end(5, 2, b"")]
    #[case::negative_past_the_start(-99, 2, b"01")]
    #[case::minimum(i64::MIN, i64::MAX, b"0123456789")]
    fn slice_gives_the_range_of_the_standard(
        #[case] start: i64,
        #[case] end: i64,
        #[case] expected: &[u8],
    ) {
        assert_eq!(data().slice(start, end, "").bytes(), expected);
    }

    #[test]
    fn slice_of_a_slice_reads_the_range_of_the_slice() {
        let inner = data().slice(2, 8, "");

        assert_eq!(inner.slice(1, -1, "").bytes(), b"3456");
    }

    #[test]
    fn slice_shares_the_bytes_and_takes_the_given_type() {
        let whole = data();
        let part = whole.slice(0, 3, "a/b");

        assert_eq!(Arc::strong_count(&whole.bytes), 2);
        assert_eq!(part.content_type(), "a/b");
    }

    #[rstest]
    #[case::lower("text/plain", "text/plain")]
    #[case::upper("TEXT/Plain", "text/plain")]
    #[case::control("a\u{1F}b", "")]
    #[case::delete("a\u{7F}b", "")]
    #[case::non_ascii("tëxt", "")]
    #[case::space("a b", "a b")]
    fn normalized_type_lowers_a_printable_type_and_empties_the_rest(
        #[case] kind: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(normalized_type(kind), expected);
    }
}
