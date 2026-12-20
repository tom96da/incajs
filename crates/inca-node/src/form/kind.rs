// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The state of the `type` attribute of an `input` and what applies to each state.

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

/// How the `value` member of an `input` reads and writes, which its state decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueMode {
    /// The text the control holds.
    Value,
    /// The `value` attribute, `""` without it.
    Default,
    /// The `value` attribute, `"on"` without it.
    DefaultOn,
    /// The names of the selected files.
    Filename,
}

impl InputKind {
    /// The value mode of the state.
    #[must_use]
    pub fn value_mode(self) -> ValueMode {
        match self {
            Self::Hidden | Self::Submit | Self::Image | Self::Reset | Self::Button => {
                ValueMode::Default
            }
            Self::Checkbox | Self::Radio => ValueMode::DefaultOn,
            Self::File => ValueMode::Filename,
            Self::Text
            | Self::Search
            | Self::Telephone
            | Self::Url
            | Self::Email
            | Self::Password
            | Self::Date
            | Self::Month
            | Self::Week
            | Self::Time
            | Self::LocalDateTime
            | Self::Number
            | Self::Range
            | Self::Color => ValueMode::Value,
        }
    }

    /// Whether an `input` of this state takes keyboard input: the text states and the number,
    /// date and time states.
    #[must_use]
    pub fn takes_keyboard_input(self) -> bool {
        matches!(
            self,
            Self::Text
                | Self::Search
                | Self::Telephone
                | Self::Url
                | Self::Email
                | Self::Password
                | Self::Number
                | Self::Date
                | Self::Month
                | Self::Week
                | Self::Time
                | Self::LocalDateTime
        )
    }

    /// Whether the `required` attribute applies.
    #[must_use]
    pub fn required_applies(self) -> bool {
        !matches!(
            self,
            Self::Hidden
                | Self::Range
                | Self::Color
                | Self::Submit
                | Self::Image
                | Self::Reset
                | Self::Button
        )
    }

    /// Whether the `readonly` attribute applies.
    #[must_use]
    pub fn readonly_applies(self) -> bool {
        self.takes_keyboard_input()
    }

    /// Whether the `placeholder` attribute applies.
    #[must_use]
    pub fn placeholder_applies(self) -> bool {
        matches!(
            self,
            Self::Text
                | Self::Search
                | Self::Telephone
                | Self::Url
                | Self::Email
                | Self::Password
                | Self::Number
        )
    }

    /// Whether the `maxlength` and `minlength` attributes apply.
    #[must_use]
    pub fn length_limits_apply(self) -> bool {
        matches!(
            self,
            Self::Text | Self::Search | Self::Telephone | Self::Url | Self::Email | Self::Password
        )
    }

    /// Whether the selection members (`selectionStart`, `setSelectionRange` and the like) apply.
    #[must_use]
    pub fn selection_applies(self) -> bool {
        matches!(
            self,
            Self::Text | Self::Search | Self::Telephone | Self::Url | Self::Password
        )
    }

    /// Whether `select()` applies.
    #[must_use]
    pub fn select_applies(self) -> bool {
        self.selection_applies()
            || matches!(
                self,
                Self::Email
                    | Self::Date
                    | Self::Month
                    | Self::Week
                    | Self::Time
                    | Self::LocalDateTime
                    | Self::Number
                    | Self::Color
                    | Self::File
            )
    }

    /// Whether a word move or delete treats the whole value as one word.
    #[must_use]
    pub fn whole_word(self) -> bool {
        self == Self::Password
    }

    /// Whether the `min` and `max` attributes apply.
    #[must_use]
    pub fn has_range_limits(self) -> bool {
        matches!(
            self,
            Self::Date
                | Self::Month
                | Self::Week
                | Self::Time
                | Self::LocalDateTime
                | Self::Number
                | Self::Range
        )
    }

    /// Whether an `input` of this state blocks the implicit submission of a form that has no
    /// submit button.
    #[must_use]
    pub fn blocks_implicit_submission(self) -> bool {
        self.takes_keyboard_input()
    }

    /// Whether Enter clicks an `input` of this state.
    #[must_use]
    pub fn clicks_on_enter(self) -> bool {
        matches!(
            self,
            Self::Submit | Self::Reset | Self::Button | Self::Image | Self::Color | Self::File
        )
    }

    /// Whether Enter in an `input` of this state is a line break that `beforeinput` reports.
    #[must_use]
    pub fn fires_line_break(self) -> bool {
        matches!(
            self,
            Self::Text
                | Self::Search
                | Self::Telephone
                | Self::Url
                | Self::Email
                | Self::Password
                | Self::Number
        )
    }

    /// What Enter in an `input` of this state does to its form.
    #[must_use]
    pub fn implicit_trigger(self) -> Trigger {
        match self {
            kind if kind.fires_line_break() => Trigger::Full,
            Self::Checkbox
            | Self::Radio
            | Self::Range
            | Self::Date
            | Self::Month
            | Self::Week
            | Self::Time
            | Self::LocalDateTime => Trigger::ClickOnly,
            _ => Trigger::None,
        }
    }

    /// Whether the `input` has a checkedness: a checkbox or a radio button.
    #[must_use]
    pub fn checkedness_applies(self) -> bool {
        matches!(self, Self::Checkbox | Self::Radio)
    }
}

/// How far Enter in a field goes toward submitting its form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// Clicks the default button, and without a submit button submits the form.
    Full,
    /// Clicks the default button only.
    ClickOnly,
    /// Does nothing.
    None,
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

#[cfg(test)]
mod tests {
    use super::InputKind::{self, *};
    use super::{Trigger, ValueMode};
    use rstest::rstest;

    const ALL: [InputKind; 22] = [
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
    ];

    /// The kinds for which `applies` holds.
    fn applying(applies: fn(InputKind) -> bool) -> Vec<InputKind> {
        ALL.into_iter().filter(|&kind| applies(kind)).collect()
    }

    #[test]
    fn takes_keyboard_input_holds_for_the_text_number_and_date_states() {
        assert_eq!(
            applying(InputKind::takes_keyboard_input),
            [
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
                Number
            ]
        );
    }

    #[test]
    fn required_applies_to_every_state_but_the_ones_without_a_user_value() {
        assert_eq!(
            applying(InputKind::required_applies),
            [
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
                Checkbox,
                Radio,
                File
            ]
        );
    }

    #[test]
    fn readonly_applies_to_the_states_that_take_keyboard_input() {
        assert_eq!(
            applying(InputKind::readonly_applies),
            applying(InputKind::takes_keyboard_input)
        );
    }

    #[test]
    fn placeholder_applies_to_the_text_states_and_number() {
        assert_eq!(
            applying(InputKind::placeholder_applies),
            [Text, Search, Telephone, Url, Email, Password, Number]
        );
    }

    #[test]
    fn length_limits_apply_to_the_text_states() {
        assert_eq!(
            applying(InputKind::length_limits_apply),
            [Text, Search, Telephone, Url, Email, Password]
        );
    }

    #[test]
    fn selection_applies_to_the_text_like_states() {
        assert_eq!(
            applying(InputKind::selection_applies),
            [Text, Search, Telephone, Url, Password]
        );
    }

    #[test]
    fn select_applies_to_the_states_with_a_text_field() {
        assert_eq!(
            applying(InputKind::select_applies),
            [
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
                Color,
                File
            ]
        );
    }

    #[test]
    fn whole_word_holds_for_password_only() {
        assert_eq!(applying(InputKind::whole_word), [Password]);
    }

    #[test]
    fn has_range_limits_holds_for_the_number_date_time_and_range_states() {
        assert_eq!(
            applying(InputKind::has_range_limits),
            [Date, Month, Week, Time, LocalDateTime, Number, Range]
        );
    }

    #[test]
    fn clicks_on_enter_holds_for_the_button_and_picker_states() {
        assert_eq!(
            applying(InputKind::clicks_on_enter),
            [Color, File, Submit, Image, Reset, Button]
        );
    }

    #[test]
    fn fires_line_break_holds_for_the_text_states_and_number() {
        assert_eq!(
            applying(InputKind::fires_line_break),
            [Text, Search, Telephone, Url, Email, Password, Number]
        );
    }

    #[test]
    fn implicit_trigger_is_full_click_only_or_none_by_state() {
        let with = |trigger| {
            ALL.into_iter()
                .filter(|kind| kind.implicit_trigger() == trigger)
                .collect::<Vec<_>>()
        };

        assert_eq!(
            with(Trigger::Full),
            [Text, Search, Telephone, Url, Email, Password, Number]
        );
        assert_eq!(
            with(Trigger::ClickOnly),
            [
                Date,
                Month,
                Week,
                Time,
                LocalDateTime,
                Range,
                Checkbox,
                Radio
            ]
        );
        assert_eq!(
            with(Trigger::None),
            [Hidden, Color, File, Submit, Image, Reset, Button]
        );
    }

    #[rstest]
    #[case::value(ValueMode::Value, &[Text, Search, Telephone, Url, Email, Password, Date, Month, Week, Time, LocalDateTime, Number, Range, Color])]
    #[case::default(ValueMode::Default, &[Hidden, Submit, Image, Reset, Button])]
    #[case::default_on(ValueMode::DefaultOn, &[Checkbox, Radio])]
    #[case::filename(ValueMode::Filename, &[File])]
    fn value_mode_gives_each_state_its_mode(#[case] mode: ValueMode, #[case] want: &[InputKind]) {
        let got: Vec<_> = ALL
            .into_iter()
            .filter(|kind| kind.value_mode() == mode)
            .collect();

        assert_eq!(got, want);
    }

    #[rstest]
    #[case::checkbox(Checkbox, true)]
    #[case::radio(Radio, true)]
    #[case::text(Text, false)]
    fn checkedness_applies_to_a_checkbox_and_a_radio_button(
        #[case] kind: InputKind,
        #[case] expected: bool,
    ) {
        assert_eq!(kind.checkedness_applies(), expected);
    }
}
