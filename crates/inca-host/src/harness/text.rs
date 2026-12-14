// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The input method and clipboard operations of the [`super::Harness`].

use gpui::ClipboardItem;

use super::Harness;
use crate::dev;

impl Harness {
    /// Sets the composition of the focused text control to `text`. It replaces the current
    /// composition, or the selection when there is none, and leaves the caret
    /// after `text`. No key event is sent.
    ///
    /// # Panics
    ///
    /// Panics when the focused node is not a text control that takes text, or when no window is
    /// open.
    pub fn ime_mark(&mut self, text: &str) {
        self.drive_text(|window, any, cx, dispatcher| dev::mark(window, any, cx, dispatcher, text));
    }

    /// Inserts `text` in place of the composition of the focused text control,
    /// which ends it. With no composition, `text` replaces the selection.
    ///
    /// # Panics
    ///
    /// Panics when the focused node is not a text control that takes text, or when no window is
    /// open.
    pub fn ime_commit(&mut self, text: &str) {
        self.drive_text(|window, any, cx, dispatcher| {
            dev::commit(window, any, cx, dispatcher, text)
        });
    }

    /// Ends the composition of the focused text control and keeps its text.
    ///
    /// # Panics
    ///
    /// Panics when the focused node is not a text control that takes text, or when no window is
    /// open.
    pub fn ime_unmark(&mut self) {
        self.drive_text(dev::unmark);
    }

    /// Replaces the platform clipboard with the plain text `text`.
    pub fn set_clipboard(&mut self, text: &str) {
        self.cx
            .write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
    }

    /// The text on the platform clipboard, `None` when it is empty or holds no text.
    pub fn clipboard(&mut self) -> Option<String> {
        self.cx.read_from_clipboard().and_then(|item| item.text())
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use inca_test_macros::gpui_cases;

    use super::*;
    use crate::tests::{KEYED, eval_string, load_listening, log};

    /// A focused 100x20 `input` held in `globalThis.field`. Its `keydown`,
    /// `compositionupdate` and `compositionend` listeners log `type:data`.
    const FIELD: &str = r"
            const n = __inca_native__;
            const field = n.createNode('input')[0].__node_id;
            n.setStyle(field, 'width', 100);
            n.setStyle(field, 'height', 20);
            n.appendChild(n.bodyElement(n.documentNodeId()), field);
            globalThis.field = field;
            globalThis.log = [];
            globalThis.cb = {
                0: (e) => {
                    globalThis.log.push(`${e.type}:${e.data}`);
                },
            };
            listen(field, 'keydown', 0);
            listen(field, 'compositionupdate', 0);
            listen(field, 'compositionend', 0);
            n.focusNode(field);
        ";

    /// Makes the `input` of [`FIELD`] `readonly`.
    const LOCKED: &str = "n.setAttribute(field, 'readonly', '');";
    const DISABLED: &str = "n.setAttribute(field, 'disabled', '');";

    /// Gives the `input` of [`FIELD`] the value `abc`.
    const ABC: &str = "n.nodeHandle(field)[0].value = 'abc';";

    /// Adds a second `input`, held in `globalThis.next`, which a frame callback focuses after the
    /// load has settled. The first `input` cancels its `keydown`.
    const MOVING: &str = r"
            globalThis.cb[1] = (e) => e.preventDefault();
            listen(field, 'keydown', 1);
            const next = n.createNode('input')[0].__node_id;
            n.appendChild(n.bodyElement(n.documentNodeId()), next);
            globalThis.next = next;
            requestAnimationFrame(() => requestAnimationFrame(() => n.focusNode(next)));
        ";

    fn value(h: &Harness) -> String {
        eval_string(h, "__inca_native__.nodeHandle(globalThis.field)[0].value")
    }

    #[gpui::test]
    fn ime_mark_sets_the_composition(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, FIELD);

        h.ime_mark("か");

        assert_eq!(log(&h), "compositionupdate:か");
    }

    #[gpui::test]
    fn ime_commit_replaces_the_composition(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, FIELD);

        h.ime_mark("か");
        h.ime_commit("化");

        assert_eq!(
            log(&h),
            "compositionupdate:か,compositionupdate:化,compositionend:化"
        );
    }

    #[gpui::test]
    fn ime_unmark_keeps_the_composed_text(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, FIELD);

        h.ime_mark("か");
        h.ime_unmark();

        assert_eq!(log(&h), "compositionupdate:か,compositionend:か");
    }

    #[gpui_cases]
    #[gpui::test]
    #[should_panic(expected = "the focused node is not a text control that takes text")]
    #[case::mark_on_a_div(KEYED.to_owned(), |h| h.ime_mark("か"))]
    #[case::mark_on_a_readonly_input(format!("{FIELD}{LOCKED}"), |h| h.ime_mark("か"))]
    #[case::commit_on_a_readonly_input(format!("{FIELD}{LOCKED}"), |h| h.ime_commit("か"))]
    #[case::unmark_on_a_readonly_input(format!("{FIELD}{LOCKED}"), |h| h.ime_unmark())]
    #[case::mark_on_a_disabled_input(format!("{FIELD}{DISABLED}"), |h| h.ime_mark("か"))]
    fn ime_operations_panic_without_a_focused_text_control(
        cx: &mut TestAppContext,
        #[case] fixture: String,
        #[case] operation: fn(&mut Harness),
    ) {
        let mut h = load_listening(cx, &fixture);

        operation(&mut h);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::typed(|h| h.type_text("x"))]
    #[case::marked(|h| h.ime_mark("x"))]
    #[case::committed(|h| h.ime_commit("x"))]
    fn text_goes_to_the_node_a_pending_frame_callback_focuses(
        cx: &mut TestAppContext,
        #[case] operation: fn(&mut Harness),
    ) {
        let mut h = load_listening(cx, &format!("{FIELD}{MOVING}"));

        operation(&mut h);

        assert_eq!(
            eval_string(&h, "__inca_native__.nodeHandle(globalThis.next)[0].value"),
            "x"
        );
    }

    #[gpui::test]
    fn ime_mark_again_replaces_the_composition(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, FIELD);

        h.ime_mark("か");
        h.ime_mark("かな");

        assert_eq!(value(&h), "かな");
    }

    #[gpui::test]
    fn ime_mark_leaves_the_caret_after_the_text(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, FIELD);

        h.ime_mark("かな");
        h.ime_unmark();
        h.key_down("b");

        assert_eq!(value(&h), "かなb");
    }

    #[gpui::test]
    fn ime_mark_replaces_the_selection(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, &format!("{FIELD}{ABC}"));

        h.key_down("secondary-a");
        h.ime_mark("か");

        assert_eq!(value(&h), "か");
    }

    #[gpui::test]
    fn ime_commit_without_a_composition_replaces_the_selection(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, &format!("{FIELD}{ABC}"));

        h.key_down("secondary-a");
        h.ime_commit("x");

        assert_eq!(value(&h), "x");
    }

    #[gpui::test]
    fn clipboard_reads_what_the_app_copied(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, &format!("{FIELD}{ABC}"));

        h.key_down("secondary-a secondary-c");

        assert_eq!(h.clipboard().as_deref(), Some("abc"));
    }

    #[gpui::test]
    fn set_clipboard_is_what_the_app_pastes(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, FIELD);

        h.set_clipboard("pasted");
        h.key_down("secondary-v");

        assert_eq!(value(&h), "pasted");
    }

    #[gpui::test]
    fn clipboard_is_none_before_any_write(cx: &mut TestAppContext) {
        let mut h = load_listening(cx, FIELD);

        assert_eq!(h.clipboard(), None);
    }
}
