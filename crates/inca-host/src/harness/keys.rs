// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The key and text input of the [`super::Harness`], run as the `type` request runs it.

use gpui::Keystroke;

use super::Harness;
use crate::dev;

impl Harness {
    /// Presses space-separated keys, such as `"a cmd-b enter"`, on the focused node. Each key
    /// fires a `keydown`, and its text goes to the text control that holds the focus after the
    /// `keydown` listeners ran. No `keyup` is sent; [`Harness::key_up`] releases a key.
    ///
    /// # Panics
    ///
    /// Panics when a keystroke does not parse, or when no window is open.
    pub fn key_down(&mut self, keys: &str) {
        let keystrokes = self.parse(keys);
        self.drive(|window, any, cx, dispatcher| {
            for keystroke in &keystrokes {
                dev::key_down(window, any, cx, dispatcher, keystroke, false)?;
            }
            Ok(())
        });
    }

    /// Releases space-separated keys, such as `"a enter"`, on the focused node.
    ///
    /// # Panics
    ///
    /// Panics when a keystroke does not parse, or when no window is open.
    pub fn key_up(&mut self, keys: &str) {
        let keystrokes = self.parse(keys);
        self.drive(|window, any, cx, _| {
            for keystroke in &keystrokes {
                dev::key_up(window, any, cx, keystroke)?;
            }
            Ok(())
        });
    }

    /// Presses space-separated keys, such as `"a b"`, as keys the platform repeats. Each
    /// `keydown` has `repeat` true, and its text goes where [`Harness::key_down`] sends it. No
    /// `keyup` is sent.
    ///
    /// # Panics
    ///
    /// Panics when a keystroke does not parse, or when no window is open.
    pub fn key_repeat(&mut self, keys: &str) {
        let keystrokes = self.parse(keys);
        self.drive(|window, any, cx, dispatcher| {
            for keystroke in &keystrokes {
                dev::key_down(window, any, cx, dispatcher, keystroke, true)?;
            }
            Ok(())
        });
    }

    /// Types `text` as the `type` request does: one key press, `keydown` to `keyup`, per
    /// character. An uppercase letter is typed without Shift.
    ///
    /// # Panics
    ///
    /// Panics when `text` holds a control character other than a line feed and a tab, or when no
    /// window is open.
    pub fn type_text(&mut self, text: &str) {
        self.drive_text(|window, any, cx, dispatcher| {
            dev::type_text(window, any, cx, dispatcher, text)
        });
    }

    /// The keystrokes of `keys`, each with the text the platform's input method gives it.
    fn parse(&mut self, keys: &str) -> Vec<Keystroke> {
        let os = self.cx.update(|_, cx| cx.platform_info().os);
        keys.split(' ')
            .map(|key| {
                Keystroke::parse_with_os(key, os)
                    .expect("a parseable keystroke")
                    .with_simulated_ime()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::tests::typing::{BASE, FIELD};
    use crate::tests::{REPEATED, TEST_ENTRY_PATH, eval_string, load_listening, log};
    use inca_bridge::test_support::LISTEN_JS;

    /// `FIELD` with its selection events logged as well.
    fn field_with_selection_events() -> String {
        format!("{LISTEN_JS}{BASE}{FIELD}watch(field, ['select', 'selectionchange'], '');")
    }

    fn typing_log(h: &Harness) -> String {
        eval_string(h, "globalThis.log.join(',')")
    }

    #[gpui::test]
    fn key_down_fires_keydown_per_key_in_order(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, REPEATED);

        h.key_down("a cmd-b x");

        assert_eq!(log(&h), "keydown:a:false,keydown:b:false,keydown:x:false");
    }

    #[gpui::test]
    fn key_down_types_the_text_of_a_key_into_the_focused_input(cx: &mut TestAppContext) {
        let mut h = Harness::load(cx, TEST_ENTRY_PATH, &format!("{LISTEN_JS}{BASE}{FIELD}"));

        h.key_down("a");

        assert_eq!(typing_log(&h), "keydown,beforeinput,input");
        assert_eq!(
            eval_string(&h, "globalThis.handles[globalThis.field].value"),
            "a"
        );
    }

    #[gpui::test]
    fn key_up_fires_keyup_per_key_in_order(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, REPEATED);

        h.key_up("a cmd-b x");

        assert_eq!(log(&h), "keyup:a:false,keyup:b:false,keyup:x:false");
    }

    #[gpui::test]
    fn key_repeat_fires_keydown_with_repeat_per_key_in_order(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, REPEATED);

        h.key_repeat("a b");

        assert_eq!(log(&h), "keydown:a:true,keydown:b:true");
    }

    #[gpui::test]
    #[should_panic(expected = "InvalidKeystrokeError")]
    fn key_down_panics_on_an_unparseable_key(cx: &mut TestAppContext) {
        Harness::load(cx, TEST_ENTRY_PATH, "").key_down("a-b");
    }

    #[gpui::test]
    #[should_panic(expected = "InvalidKeystrokeError")]
    fn key_up_panics_on_an_unparseable_key(cx: &mut TestAppContext) {
        Harness::load(cx, TEST_ENTRY_PATH, "").key_up("a-b");
    }

    #[gpui::test]
    #[should_panic(expected = "InvalidKeystrokeError")]
    fn key_repeat_panics_on_an_unparseable_key(cx: &mut TestAppContext) {
        Harness::load(cx, TEST_ENTRY_PATH, "").key_repeat("a-b");
    }

    #[gpui::test]
    #[should_panic(expected = "a text holds a control character other than a line feed and a tab")]
    fn type_text_panics_on_a_control_character(cx: &mut TestAppContext) {
        Harness::load(cx, TEST_ENTRY_PATH, "").type_text("a\u{1b}");
    }

    #[gpui::test]
    fn type_text_gives_the_log_of_a_type_request(cx: &mut TestAppContext) {
        let mut h = Harness::load(cx, TEST_ENTRY_PATH, &format!("{LISTEN_JS}{BASE}{FIELD}"));

        h.type_text("a");

        assert_eq!(typing_log(&h), "keydown,beforeinput,input,keyup");
    }

    #[gpui::test]
    fn type_text_fires_the_selection_event_after_the_last_keyup(cx: &mut TestAppContext) {
        let mut h = Harness::load(cx, TEST_ENTRY_PATH, &field_with_selection_events());

        h.type_text("ab");

        assert_eq!(
            typing_log(&h),
            "keydown,beforeinput,input,keyup,keydown,beforeinput,input,keyup,selectionchange"
        );
    }

    #[gpui::test]
    fn key_down_of_two_keys_fires_one_selection_event_after_both(cx: &mut TestAppContext) {
        let mut h = Harness::load(cx, TEST_ENTRY_PATH, &field_with_selection_events());

        h.key_down("a b");

        assert_eq!(
            typing_log(&h),
            "keydown,beforeinput,input,keydown,beforeinput,input,selectionchange"
        );
    }

    #[gpui::test]
    fn each_type_text_call_fires_its_own_selection_event(cx: &mut TestAppContext) {
        let mut h = Harness::load(cx, TEST_ENTRY_PATH, &field_with_selection_events());

        h.type_text("a");
        h.type_text("b");

        assert_eq!(
            typing_log(&h),
            "keydown,beforeinput,input,keyup,selectionchange,keydown,beforeinput,input,keyup,selectionchange"
        );
    }
}
