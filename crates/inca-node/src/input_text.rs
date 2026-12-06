// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The text rules of an `input`: the filters of typed and pasted text, and the types that take the
//! selection members and word moves.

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

/// The type attribute lowered in ASCII, where a missing or unknown type is text.
fn state(type_attr: Option<&str>) -> String {
    let lowered = type_attr.unwrap_or("text").to_ascii_lowercase();
    match lowered.as_str() {
        "text" | "search" | "tel" | "url" | "email" | "password" | "date" | "month" | "week"
        | "time" | "datetime-local" | "number" | "range" | "color" | "checkbox" | "radio"
        | "file" | "submit" | "image" | "reset" | "button" | "hidden" => lowered,
        _ => "text".to_owned(),
    }
}

/// Whether the selection members (`selectionStart`, `setSelectionRange` and the like) apply to an
/// `input` of this `type`.
#[must_use]
pub fn selection_applies(type_attr: Option<&str>) -> bool {
    matches!(
        state(type_attr).as_str(),
        "text" | "search" | "tel" | "url" | "password"
    )
}

/// Whether the `maxlength` attribute applies to an `input` of this `type`.
#[must_use]
pub fn length_limit_applies(type_attr: Option<&str>) -> bool {
    selection_applies(type_attr) || state(type_attr) == "email"
}

/// Whether `select()` applies to an `input` of this `type`.
#[must_use]
pub fn select_applies(type_attr: Option<&str>) -> bool {
    selection_applies(type_attr)
        || matches!(
            state(type_attr).as_str(),
            "email"
                | "date"
                | "month"
                | "week"
                | "time"
                | "datetime-local"
                | "number"
                | "color"
                | "file"
        )
}

/// Whether a word move or delete treats the whole value as one word.
#[must_use]
pub fn whole_word(type_attr: Option<&str>) -> bool {
    type_attr.is_some_and(|t| t.eq_ignore_ascii_case("password"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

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
    #[case::text(Some("text"), true)]
    #[case::search(Some("search"), true)]
    #[case::tel(Some("tel"), true)]
    #[case::url(Some("url"), true)]
    #[case::password(Some("password"), true)]
    #[case::missing(None, true)]
    #[case::unknown(Some("bogus"), true)]
    #[case::email(Some("email"), false)]
    #[case::number(Some("number"), false)]
    #[case::checkbox(Some("checkbox"), false)]
    #[case::uppercase_email(Some("EMAIL"), false)]
    fn selection_applies_to_the_text_like_types(#[case] ty: Option<&str>, #[case] want: bool) {
        assert_eq!(selection_applies(ty), want);
    }

    #[rstest]
    #[case::text(Some("text"), true)]
    #[case::missing(None, true)]
    #[case::password(Some("password"), true)]
    #[case::email(Some("email"), true)]
    #[case::uppercase_email(Some("EMAIL"), true)]
    #[case::number(Some("number"), false)]
    #[case::date(Some("date"), false)]
    #[case::checkbox(Some("checkbox"), false)]
    fn length_limit_applies_to_the_six_text_states(#[case] ty: Option<&str>, #[case] want: bool) {
        assert_eq!(length_limit_applies(ty), want);
    }

    #[rstest]
    #[case::email(Some("email"), true)]
    #[case::number(Some("number"), true)]
    #[case::date(Some("date"), true)]
    #[case::text(Some("text"), true)]
    #[case::missing(None, true)]
    #[case::checkbox(Some("checkbox"), false)]
    #[case::hidden(Some("hidden"), false)]
    #[case::button(Some("button"), false)]
    fn select_applies_to_the_types_with_a_text_field(#[case] ty: Option<&str>, #[case] want: bool) {
        assert_eq!(select_applies(ty), want);
    }

    #[rstest]
    #[case::password(Some("password"), true)]
    #[case::uppercase_password(Some("PASSWORD"), true)]
    #[case::text(Some("text"), false)]
    #[case::search(Some("search"), false)]
    #[case::missing(None, false)]
    fn whole_word_holds_for_password_only(#[case] ty: Option<&str>, #[case] want: bool) {
        assert_eq!(whole_word(ty), want);
    }
}
