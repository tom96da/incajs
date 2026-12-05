// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The state of the `type` attribute of an `input`.

use crate::tree::VirtualNode;

/// The state of the `type` attribute of an `input`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    Hidden,
    Text,
    Search,
    Telephone,
    Url,
    Email,
    Password,
    Date,
    Month,
    Week,
    Time,
    LocalDateTime,
    Number,
    Range,
    Color,
    Checkbox,
    Radio,
    File,
    Submit,
    Image,
    Reset,
    Button,
}

/// The state of the `type` attribute of `input`, read ASCII case-insensitively. A missing or
/// unknown value is the Text state.
#[must_use]
pub fn input_kind(input: &VirtualNode) -> InputKind {
    let kind = input
        .attributes()
        .get("type")
        .map(|value| value.text().to_ascii_lowercase());
    match kind.as_deref() {
        Some("hidden") => InputKind::Hidden,
        Some("search") => InputKind::Search,
        Some("tel") => InputKind::Telephone,
        Some("url") => InputKind::Url,
        Some("email") => InputKind::Email,
        Some("password") => InputKind::Password,
        Some("date") => InputKind::Date,
        Some("month") => InputKind::Month,
        Some("week") => InputKind::Week,
        Some("time") => InputKind::Time,
        Some("datetime-local") => InputKind::LocalDateTime,
        Some("number") => InputKind::Number,
        Some("range") => InputKind::Range,
        Some("color") => InputKind::Color,
        Some("checkbox") => InputKind::Checkbox,
        Some("radio") => InputKind::Radio,
        Some("file") => InputKind::File,
        Some("submit") => InputKind::Submit,
        Some("image") => InputKind::Image,
        Some("reset") => InputKind::Reset,
        Some("button") => InputKind::Button,
        _ => InputKind::Text,
    }
}
