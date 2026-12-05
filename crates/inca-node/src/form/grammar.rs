// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The grammars that a value is checked against: an email address, an absolute URL and the
//! `pattern` attribute.

use std::collections::HashMap;

use regress::Regex;

/// Whether `text` is a valid email address.
#[must_use]
pub fn is_email(text: &str) -> bool {
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    let local_char = |c: char| c.is_ascii_alphanumeric() || ".!#$%&'*+/=?^_`{|}~-".contains(c);
    !local.is_empty()
        && local.chars().all(local_char)
        && domain.split('.').all(|label| {
            let bytes = label.as_bytes();
            (1..=63).contains(&bytes.len())
                && bytes
                    .iter()
                    .all(|&b| b.is_ascii_alphanumeric() || b == b'-')
                && bytes[0] != b'-'
                && bytes[bytes.len() - 1] != b'-'
        })
}

/// Whether `text` is a list of valid email addresses separated by commas, ASCII whitespace
/// around each one ignored.
#[must_use]
pub fn is_email_list(text: &str) -> bool {
    text.split(',')
        .all(|address| is_email(address.trim_matches(|c: char| c.is_ascii_whitespace())))
}

/// Whether `text` is a valid absolute URL.
#[must_use]
pub fn is_absolute_url(text: &str) -> bool {
    url::Url::parse(text).is_ok()
}

/// One pattern text of the cache: its compiled pattern, `None` when the text is no pattern, and
/// whether it was used since the last [`PatternCache::retire`].
#[derive(Debug)]
struct Entry {
    regex: Option<Regex>,
    used: bool,
}

/// The compiled patterns, keyed by their text alone, since a compiled pattern depends on nothing
/// else.
#[derive(Debug, Default)]
pub struct PatternCache {
    entries: HashMap<String, Entry>,
    /// How many pattern texts were compiled.
    #[cfg(test)]
    pub compilations: usize,
}

impl PatternCache {
    /// Drops the patterns that were not used since the last call and marks the rest unused.
    pub fn retire(&mut self) {
        self.entries
            .retain(|_, entry| std::mem::take(&mut entry.used));
    }

    /// The number of pattern texts in the cache.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }
}

/// The pattern `pattern` as a regular expression with the `v` flag, `None` when it is no pattern.
fn compile(pattern: &str) -> Option<Regex> {
    Regex::with_flags(pattern, "v").ok()?;
    Regex::with_flags(&format!("^(?:{pattern})$"), "v").ok()
}

/// Whether `value` matches the `pattern` attribute: the whole value must match. A `pattern` that
/// does not compile as a pattern with the `v` flag is no pattern, so every value matches. The
/// compiled pattern stays in `cache`.
pub fn pattern_matches(cache: &mut PatternCache, pattern: &str, value: &str) -> bool {
    let entry = cache.entries.entry(pattern.to_owned()).or_insert_with(|| {
        #[cfg(test)]
        {
            cache.compilations += 1;
        }
        Entry {
            regex: compile(pattern),
            used: false,
        }
    });
    entry.used = true;
    entry
        .regex
        .as_ref()
        .is_none_or(|regex| regex.find(value).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::plain("a@b", true)]
    #[case::dotted_domain("a.b@c.d.e", true)]
    #[case::symbols("a+b_c!@x-y.z", true)]
    #[case::no_at("ab", false)]
    #[case::no_local("@b", false)]
    #[case::no_domain("a@", false)]
    #[case::two_ats("a@b@c", false)]
    #[case::space("a b@c", false)]
    #[case::domain_starts_with_hyphen("a@-b", false)]
    #[case::empty_label("a@b..c", false)]
    #[case::long_label(&format!("a@{}", "b".repeat(64)), false)]
    fn is_email_checks_the_html_address_grammar(#[case] text: &str, #[case] want: bool) {
        assert_eq!(is_email(text), want);
    }

    #[rstest]
    #[case::two("a@b, c@d", true)]
    #[case::one_invalid("a@b,c", false)]
    #[case::trailing_comma("a@b,", false)]
    fn is_email_list_checks_each_address(#[case] text: &str, #[case] want: bool) {
        assert_eq!(is_email_list(text), want);
    }

    #[rstest]
    #[case::absolute("https://example.com/a", true)]
    #[case::relative("/a/b", false)]
    #[case::no_scheme("example.com", false)]
    fn is_absolute_url_needs_a_scheme(#[case] text: &str, #[case] want: bool) {
        assert_eq!(is_absolute_url(text), want);
    }

    #[rstest]
    #[case::the_whole_value("[a-c]+", "abc", true)]
    #[case::only_a_part("[a-c]", "abc", false)]
    #[case::alternation_is_anchored("a|b", "ab", false)]
    #[case::only_valid_with_the_v_flag(r"[\p{L}--[a-z]]", "A", true)]
    #[case::the_v_flag_excludes(r"[\p{L}--[a-z]]", "a", false)]
    #[case::invalid_with_the_v_flag_matches_everything("[(]", "x", true)]
    #[case::invalid_alone_matches_everything("a)(b", "x", true)]
    fn pattern_matches_applies_the_pattern_with_the_v_flag(
        #[case] pattern: &str,
        #[case] value: &str,
        #[case] want: bool,
    ) {
        assert_eq!(
            pattern_matches(&mut PatternCache::default(), pattern, value),
            want
        );
    }

    #[test]
    fn a_pattern_is_compiled_once() {
        let mut cache = PatternCache::default();
        pattern_matches(&mut cache, "a", "a");
        pattern_matches(&mut cache, "a", "b");

        assert_eq!(cache.compilations, 1);
    }

    #[test]
    fn retire_drops_the_patterns_unused_since_the_last_call() {
        let mut cache = PatternCache::default();
        pattern_matches(&mut cache, "a", "a");
        pattern_matches(&mut cache, "b", "b");
        cache.retire();
        pattern_matches(&mut cache, "a", "a");
        cache.retire();

        assert_eq!(cache.len(), 1);
        pattern_matches(&mut cache, "b", "b");
        assert_eq!(cache.compilations, 3);
    }
}
