// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The IDL-exposed autofill value of a form control, from its `autocomplete` attribute.

const ASCII_WHITESPACE: [char; 5] = [' ', '\t', '\n', '\x0c', '\r'];

/// The category of an autofill field name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    Off,
    Automatic,
    Normal,
    Contact,
    Credential,
}

const NORMAL: &[&str] = &[
    "name",
    "honorific-prefix",
    "given-name",
    "additional-name",
    "family-name",
    "honorific-suffix",
    "nickname",
    "organization-title",
    "username",
    "new-password",
    "current-password",
    "one-time-code",
    "organization",
    "street-address",
    "address-line1",
    "address-line2",
    "address-line3",
    "address-level4",
    "address-level3",
    "address-level2",
    "address-level1",
    "country",
    "country-name",
    "postal-code",
    "cc-name",
    "cc-given-name",
    "cc-additional-name",
    "cc-family-name",
    "cc-number",
    "cc-exp",
    "cc-exp-month",
    "cc-exp-year",
    "cc-csc",
    "cc-type",
    "transaction-currency",
    "transaction-amount",
    "language",
    "bday",
    "bday-day",
    "bday-month",
    "bday-year",
    "sex",
    "url",
    "photo",
];

const CONTACT: &[&str] = &[
    "tel",
    "tel-country-code",
    "tel-national",
    "tel-area-code",
    "tel-local",
    "tel-local-prefix",
    "tel-local-suffix",
    "tel-extension",
    "email",
    "impp",
];

fn category(field: &str) -> Option<Category> {
    let is = |names: &[&str]| names.iter().any(|name| field.eq_ignore_ascii_case(name));
    if is(&["off"]) {
        Some(Category::Off)
    } else if is(&["on"]) {
        Some(Category::Automatic)
    } else if is(NORMAL) {
        Some(Category::Normal)
    } else if is(CONTACT) {
        Some(Category::Contact)
    } else if is(&["webauthn"]) {
        Some(Category::Credential)
    } else {
        None
    }
}

/// The value the `autocomplete` IDL attribute of a `textarea` reads for the content attribute
/// `attribute`: `""` for no attribute or tokens that form no valid list, `"off"` or `"on"` for a
/// lone `off` or `on`, else the accepted tokens joined by single spaces. A `section-*` token is
/// lower case in the result.
#[must_use]
pub fn idl_exposed_autofill_value(attribute: Option<&str>) -> String {
    attribute.and_then(accepted).unwrap_or_default()
}

/// The IDL value of a valid token list, `None` for the default of the empty string.
fn accepted(attribute: &str) -> Option<String> {
    let tokens: Vec<&str> = attribute
        .split(ASCII_WHITESPACE)
        .filter(|token| !token.is_empty())
        .collect();
    let mut index = tokens.len().checked_sub(1)?;
    let field = tokens[index];
    let mut category = category(field)?;
    match category {
        Category::Off | Category::Automatic if tokens.len() > 1 => return None,
        Category::Off => return Some("off".to_owned()),
        Category::Automatic => return Some("on".to_owned()),
        _ => {}
    }
    let mut value = field.to_owned();
    if category == Category::Credential {
        if index == 0 {
            return Some(value);
        }
        index -= 1;
        category = self::category(tokens[index])?;
        if !matches!(category, Category::Normal | Category::Contact) {
            return None;
        }
        value = format!("{} {value}", tokens[index]);
    }
    if index == 0 {
        return Some(value);
    }
    index -= 1;
    if category == Category::Contact {
        let token = tokens[index];
        if let Some(contact) = ["home", "work", "mobile", "fax", "pager"]
            .into_iter()
            .find(|name| token.eq_ignore_ascii_case(name))
        {
            value = format!("{contact} {value}");
            if index == 0 {
                return Some(value);
            }
            index -= 1;
        }
    }
    let token = tokens[index];
    if let Some(mode) = ["shipping", "billing"]
        .into_iter()
        .find(|name| token.eq_ignore_ascii_case(name))
    {
        value = format!("{mode} {value}");
        if index == 0 {
            return Some(value);
        }
        index -= 1;
    }
    if index != 0 {
        return None;
    }
    let section = tokens[index];
    if !section.get(..8)?.eq_ignore_ascii_case("section-") {
        return None;
    }
    Some(format!("{} {value}", section.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::missing(None, "")]
    #[case::empty(Some(""), "")]
    #[case::blank(Some("  "), "")]
    #[case::off(Some("off"), "off")]
    #[case::on(Some("on"), "on")]
    #[case::on_with_another_token(Some("on email"), "")]
    #[case::field_name(Some("email"), "email")]
    #[case::unknown_token(Some("bogus"), "")]
    #[case::scope(Some("Section-A shipping home tel"), "section-a shipping home tel")]
    #[case::billing(Some("billing name"), "billing name")]
    #[case::contact_token(Some("work tel"), "work tel")]
    #[case::webauthn(Some("current-password webauthn"), "current-password webauthn")]
    #[case::lone_webauthn(Some("webauthn"), "webauthn")]
    #[case::webauthn_after_off(Some("off webauthn"), "")]
    #[case::scope_without_field_before(Some("bogus tel"), "")]
    #[case::long_token_without_scope_prefix(Some("bogusbogus tel"), "")]
    #[case::two_tokens_before_the_field(Some("a b tel"), "")]
    fn the_autocomplete_value_follows_the_autofill_model(
        #[case] attribute: Option<&str>,
        #[case] want: &str,
    ) {
        assert_eq!(idl_exposed_autofill_value(attribute), want);
    }
}
