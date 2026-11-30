// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The key names of keyboard events.

use gpui::Keystroke;

/// Whether gpui's `key` names the Menu key: `"menu"`, or U+0010 from a Mac keyboard.
#[must_use]
pub fn is_menu_key(key: &str) -> bool {
    matches!(key, "menu" | "\u{10}")
}

/// The name of gpui's named `key`, covering GPUI's special key names, grown as real usage needs
/// more of them. `None` for a key that prints a character.
fn named_key(key: &str) -> Option<String> {
    if is_menu_key(key) {
        return Some("ContextMenu".to_string());
    }
    let named = match key {
        "space" => Some(" "),
        "tab" => Some("Tab"),
        "enter" => Some("Enter"),
        "backspace" => Some("Backspace"),
        "delete" => Some("Delete"),
        "left" => Some("ArrowLeft"),
        "right" => Some("ArrowRight"),
        "up" => Some("ArrowUp"),
        "down" => Some("ArrowDown"),
        "pageup" => Some("PageUp"),
        "pagedown" => Some("PageDown"),
        "insert" => Some("Insert"),
        "home" => Some("Home"),
        "end" => Some("End"),
        "back" => Some("BrowserBack"),
        "forward" => Some("BrowserForward"),
        "escape" => Some("Escape"),
        _ => None,
    };
    if let Some(named) = named {
        return Some(named.to_string());
    }
    key.strip_prefix('f')
        .filter(|n| n.parse::<u8>().is_ok_and(|n| (1..=35).contains(&n)))
        .map(|n| format!("F{n}"))
}

/// The key as printed on the keyboard: the name of a named key, else gpui's `Keystroke::key`, the
/// character on the key, and `Unidentified` for an empty one.
pub(super) fn printed_key(keystroke: &Keystroke) -> String {
    if let Some(named) = named_key(&keystroke.key) {
        return named;
    }
    if keystroke.key.is_empty() {
        return "Unidentified".to_string();
    }
    keystroke.key.clone()
}

/// GPUI's `Keystroke::key` to the key name. Falls through from a named key to `key_char` (the
/// character actually typed, when the platform reports one) and then to `key` itself.
pub(super) fn key_name(keystroke: &Keystroke) -> String {
    if let Some(named) = named_key(&keystroke.key) {
        return named;
    }
    if let Some(typed) = keystroke.key_char.as_ref().filter(|c| !c.is_empty()) {
        return typed.clone();
    }
    // A shifted letter with no `key_char` (a shortcut) keeps its case.
    let mut letter = keystroke.key.chars();
    match (letter.next(), letter.next()) {
        (Some(c), None) if c.is_ascii_lowercase() && keystroke.modifiers.shift => {
            c.to_ascii_uppercase().to_string()
        }
        (None, _) => "Unidentified".to_string(),
        _ => keystroke.key.clone(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::unwrap_used)]

    use super::*;
    use rstest::rstest;

    fn keystroke(key: &str, key_char: Option<&str>, modifiers: gpui::Modifiers) -> Keystroke {
        Keystroke {
            key: key.to_string(),
            key_char: key_char.map(str::to_string),
            modifiers,
        }
    }

    #[rstest]
    #[case::option_s("s", "ß")]
    #[case::typed_char_without_us_code("2", "é")]
    fn printed_key_is_the_key_while_key_name_is_the_typed_char(
        #[case] key: &str,
        #[case] typed: &str,
    ) {
        let pressed = keystroke(key, Some(typed), gpui::Modifiers::default());
        assert_eq!(
            (printed_key(&pressed), key_name(&pressed)),
            (key.to_string(), typed.to_string())
        );
    }

    #[rstest]
    #[case::enter("enter", Some("\n"), "Enter")]
    #[case::function_key("f5", None, "F5")]
    #[case::space("space", Some(" "), " ")]
    #[case::menu("menu", None, "ContextMenu")]
    #[case::mac_menu("\u{10}", None, "ContextMenu")]
    fn printed_key_names_a_named_key(
        #[case] key: &str,
        #[case] key_char: Option<&str>,
        #[case] want: &str,
    ) {
        let pressed = keystroke(key, key_char, gpui::Modifiers::default());
        assert_eq!(printed_key(&pressed), want);
    }

    #[test]
    fn printed_key_of_an_empty_key_is_unidentified() {
        let pressed = keystroke("", None, gpui::Modifiers::default());
        assert_eq!(printed_key(&pressed), "Unidentified");
    }

    #[test]
    fn printed_key_keeps_the_case_of_a_shifted_letter() {
        let pressed = keystroke("a", Some("A"), gpui::Modifiers::shift());
        assert_eq!(printed_key(&pressed), "a");
    }

    #[test]
    fn key_name_prefers_a_named_key_over_its_key_char() {
        let enter = Keystroke {
            key: "enter".to_string(),
            key_char: Some("\n".to_string()),
            modifiers: gpui::Modifiers::default(),
        };
        assert_eq!(key_name(&enter), "Enter");
    }

    #[test]
    fn key_name_names_every_function_key() {
        for n in 1..=35u8 {
            let keystroke = Keystroke {
                key: format!("f{n}"),
                key_char: None,
                modifiers: gpui::Modifiers::default(),
            };
            assert_eq!(key_name(&keystroke), format!("F{n}"));
        }
    }

    #[rstest]
    #[case::linux_and_windows("menu")]
    #[case::macos("\u{10}")]
    fn key_name_names_the_menu_key_context_menu(#[case] key: &str) {
        let menu = Keystroke {
            key: key.to_string(),
            key_char: None,
            modifiers: gpui::Modifiers::default(),
        };
        assert_eq!(key_name(&menu), "ContextMenu");
    }

    #[test]
    fn key_name_falls_back_to_key_char_for_an_unnamed_key() {
        let shifted_s = Keystroke {
            key: "s".to_string(),
            key_char: Some("S".to_string()),
            modifiers: gpui::Modifiers::default(),
        };
        assert_eq!(key_name(&shifted_s), "S");
    }

    #[test]
    fn key_name_falls_back_to_key_when_key_char_is_none() {
        let cmd_s = Keystroke {
            key: "s".to_string(),
            key_char: None,
            modifiers: gpui::Modifiers::default(),
        };
        assert_eq!(key_name(&cmd_s), "s");
    }

    #[test]
    fn key_name_covers_the_unidentified_and_shifted_fallbacks() {
        let shift = gpui::Modifiers {
            shift: true,
            ..gpui::Modifiers::default()
        };
        let none = gpui::Modifiers::default();
        // (key, key_char, modifiers, expected)
        let cases = [
            ("", None, none, "Unidentified"),
            ("", Some(""), none, "Unidentified"),
            ("s", Some(""), none, "s"),
            ("s", None, shift, "S"),
            ("1", None, shift, "1"),
            ("shift", None, shift, "shift"),
            ("s", Some("S"), shift, "S"),
        ];
        let mismatches: Vec<_> = cases
            .iter()
            .filter_map(|&(key, key_char, modifiers, expected)| {
                let keystroke = Keystroke {
                    key: key.to_string(),
                    key_char: key_char.map(str::to_string),
                    modifiers,
                };
                let got = key_name(&keystroke);
                (got != expected).then(|| format!("{key:?}/{key_char:?}: {got} != {expected}"))
            })
            .collect();
        assert!(mismatches.is_empty(), "{mismatches:?}");
    }
}
