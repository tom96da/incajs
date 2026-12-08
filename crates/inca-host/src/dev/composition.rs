// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The input method steps of the `type` request: mark, commit and unmark the text of the focused
//! text control.

use gpui::{AnyWindowHandle, App, InputHandler, Window, WindowHandle};
use inca_gpui::TextInputHandler;
use inca_window::EventDispatcher;

use super::automation::{closed, invalid, settle};
use crate::app::{Failure, HostedApp};

/// Marks `text` as the composition of the focused text control and puts the caret after it.
pub(super) fn mark(
    window: WindowHandle<HostedApp>,
    any: AnyWindowHandle,
    cx: &mut App,
    dispatcher: &EventDispatcher,
    text: &str,
) -> Result<(), Failure> {
    let end = text.encode_utf16().count();
    edit(window, any, cx, dispatcher, |handler, window, cx| {
        handler.replace_and_mark_text_in_range(None, text, Some(end..end), window, cx);
    })
}

/// Replaces the composition, else the selection, of the focused text control with `text`.
pub(super) fn commit(
    window: WindowHandle<HostedApp>,
    any: AnyWindowHandle,
    cx: &mut App,
    dispatcher: &EventDispatcher,
    text: &str,
) -> Result<(), Failure> {
    edit(window, any, cx, dispatcher, |handler, window, cx| {
        handler.replace_text_in_range(None, text, window, cx);
    })
}

/// Ends the composition of the focused text control and keeps its text.
pub(super) fn unmark(
    window: WindowHandle<HostedApp>,
    any: AnyWindowHandle,
    cx: &mut App,
    dispatcher: &EventDispatcher,
) -> Result<(), Failure> {
    edit(window, any, cx, dispatcher, |handler, window, cx| {
        handler.unmark_text(window, cx);
    })
}

/// Runs an input method step on the focused text control, which has to take edits.
fn edit(
    window: WindowHandle<HostedApp>,
    any: AnyWindowHandle,
    cx: &mut App,
    dispatcher: &EventDispatcher,
    call: impl FnOnce(&mut TextInputHandler<EventDispatcher>, &mut Window, &mut App),
) -> Result<(), Failure> {
    if !with_handler(any, cx, dispatcher, true, call)? {
        return Err(invalid(
            "the focused node is not a text control that takes text".to_owned(),
        ));
    }
    settle(window, cx)
}

/// Calls `call` with the handler of the focused text control and tells whether there was one.
/// With `editable`, a control that takes no edits counts as none.
pub(super) fn with_handler(
    any: AnyWindowHandle,
    cx: &mut App,
    dispatcher: &EventDispatcher,
    editable: bool,
    call: impl FnOnce(&mut TextInputHandler<EventDispatcher>, &mut Window, &mut App),
) -> Result<bool, Failure> {
    any.update(cx, |_, window, cx| {
        match dispatcher.focused_text_handler(window, cx) {
            Some((mut handler, takes_edits)) if takes_edits || !editable => {
                call(&mut handler, window, cx);
                true
            }
            _ => false,
        }
    })
    .map_err(closed)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::{TestAppContext, WindowHandle};
    use inca_test_macros::gpui_cases;
    use serde_json::Value;

    use crate::app::HostedApp;
    use crate::tests::eval_in_window;
    use crate::tests::typing::{
        FIELD, NO_TEXT_CONTROL, OTHER, clear_log, commit, failure, log_of, mark, scene, steps,
        text, unmark, value_of,
    };
    use crate::tests::written;

    #[gpui::test]
    fn mark_then_commit_leaves_the_committed_text(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD]);

        steps(cx, &sender, [mark("か"), commit("化")]);

        assert_eq!(value_of(cx, window, "field"), "化");
    }

    #[gpui::test]
    fn a_keydown_typed_during_a_composition_has_is_composing_true(cx: &mut TestAppContext) {
        let body = r"
            const field = make('input');
            watch(field, ['keydown'], '', (e) => e.isComposing);
            n.focusNode(field);
        ";
        let (window, sender, _) = scene(cx, &[body]);

        steps(cx, &sender, [mark("か"), text("x")]);

        assert_eq!(log_of(cx, window), "keydown:true");
    }

    #[gpui::test]
    fn unmark_ends_the_composition(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(
            cx,
            &[
                FIELD,
                "watch(field, ['compositionend'], '', (e) => e.data);",
            ],
        );

        steps(cx, &sender, [mark("か"), unmark()]);

        assert_eq!(log_of(cx, window), "beforeinput,input,compositionend:か");
    }

    #[gpui::test]
    fn unmark_keeps_the_composed_text(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD]);

        steps(cx, &sender, [mark("か"), unmark()]);

        assert_eq!(value_of(cx, window, "field"), "か");
    }

    #[gpui::test]
    fn unmark_with_no_composition_fires_no_event(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD]);

        steps(cx, &sender, [unmark()]);

        assert_eq!(log_of(cx, window), "");
    }

    #[gpui::test]
    fn unmark_with_no_composition_keeps_the_value(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD, "handles[field].value = 'ab';"]);

        steps(cx, &sender, [unmark()]);

        assert_eq!(value_of(cx, window, "field"), "ab");
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::text("か", "1,1")]
    #[case::surrogate_pair("😀", "2,2")]
    fn mark_puts_the_caret_after_the_text_in_utf16_units(
        cx: &mut TestAppContext,
        #[case] marked: &str,
        #[case] expected: &str,
    ) {
        let (window, sender, _) = scene(cx, &[FIELD]);

        steps(cx, &sender, [mark(marked)]);

        assert_eq!(selection_of(cx, window), expected);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::mark(mark("X"))]
    #[case::commit(commit("X"))]
    fn a_step_with_no_composition_replaces_the_selection(
        cx: &mut TestAppContext,
        #[case] step: Value,
    ) {
        let selected = r"
            handles[field].value = 'abcd';
            handles[field].setSelectionRange(1, 3);
        ";
        let (window, sender, _) = scene(cx, &[FIELD, selected]);

        steps(cx, &sender, [step]);

        assert_eq!(value_of(cx, window, "field"), "aXd");
    }

    #[gpui::test]
    fn the_input_method_steps_fire_no_key_event(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD]);

        steps(cx, &sender, [mark("か"), commit("化"), mark("x"), unmark()]);

        assert!(!log_of(cx, window).contains("key"));
    }

    #[gpui::test]
    fn a_text_step_during_a_composition_commits_it_before_the_text(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(
            cx,
            &[
                FIELD,
                "watch(field, ['compositionend'], '', (e) => e.data);",
            ],
        );
        steps(cx, &sender, [mark("かな")]);
        clear_log(cx, window);

        steps(cx, &sender, [text("x")]);

        assert_eq!(value_of(cx, window, "field"), "かなx");
        assert_eq!(
            log_of(cx, window),
            "keydown,compositionend:かな,beforeinput,input,keyup"
        );
    }

    #[gpui::test]
    fn a_line_feed_during_a_composition_ends_it_with_no_beforeinput(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(
            cx,
            &[
                FIELD,
                "watch(field, ['compositionend'], '', (e) => e.data);",
            ],
        );
        steps(cx, &sender, [mark("かな")]);
        clear_log(cx, window);

        steps(cx, &sender, [text("\n")]);

        assert_eq!(value_of(cx, window, "field"), "かな");
        assert_eq!(log_of(cx, window), "keydown,compositionend:かな,keyup");
    }

    #[gpui::test]
    fn a_tab_during_a_composition_moves_the_focus(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD, OTHER]);

        steps(cx, &sender, [mark("かな"), text("\tx")]);

        assert_eq!(value_of(cx, window, "other"), "x");
    }

    #[gpui::test]
    fn a_tab_during_a_composition_keeps_the_composed_text(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD, OTHER]);
        steps(cx, &sender, [mark("かな")]);

        steps(cx, &sender, [text("\t")]);

        assert_eq!(value_of(cx, window, "field"), "かな");
    }

    #[gpui::test]
    fn a_tab_during_a_composition_fires_compositionend(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(
            cx,
            &[
                FIELD,
                OTHER,
                "watch(field, ['compositionend'], '', (e) => e.data);",
            ],
        );
        steps(cx, &sender, [mark("かな")]);
        clear_log(cx, window);

        steps(cx, &sender, [text("\t")]);

        assert!(log_of(cx, window).contains("compositionend:かな"));
    }

    #[gpui::test]
    fn a_canceled_keydown_during_a_composition_sends_no_text(cx: &mut TestAppContext) {
        let canceler = "n.addEventListener(field, 'keydown', (e) => e.preventDefault());";
        let (window, sender, _) = scene(cx, &[FIELD, canceler]);
        steps(cx, &sender, [mark("かな")]);
        clear_log(cx, window);

        steps(cx, &sender, [text("x")]);

        assert_eq!(log_of(cx, window), "keydown,keyup");
        assert_eq!(value_of(cx, window, "field"), "かな");
    }

    #[gpui::test]
    fn a_canceled_keydown_during_a_composition_leaves_it_running(cx: &mut TestAppContext) {
        let canceler = "n.addEventListener(field, 'keydown', (e) => e.preventDefault());";
        let (window, sender, _) = scene(
            cx,
            &[
                FIELD,
                canceler,
                "watch(field, ['compositionend'], '', (e) => e.data);",
            ],
        );
        steps(cx, &sender, [mark("かな"), text("x")]);
        clear_log(cx, window);

        steps(cx, &sender, [unmark()]);

        assert_eq!(log_of(cx, window), "compositionend:かな");
    }

    #[gpui::test]
    fn mark_with_no_focused_text_control_fails(cx: &mut TestAppContext) {
        let body = r"
            const box = make('div');
            n.setAttribute(box, 'tabindex', '0');
            n.focusNode(box);
        ";
        let (_, sender, capturing) = scene(cx, &[body]);

        steps(cx, &sender, [mark("か")]);

        assert_eq!(written(&capturing), [failure(1, NO_TEXT_CONTROL)]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::readonly("readonly")]
    #[case::disabled("disabled")]
    fn mark_at_an_input_that_takes_no_edits_fails(
        cx: &mut TestAppContext,
        #[case] attribute: &str,
    ) {
        let (window, sender, capturing) = scene(
            cx,
            &[FIELD, &format!("n.setAttribute(field, '{attribute}', '');")],
        );

        steps(cx, &sender, [mark("か")]);

        assert_eq!(written(&capturing), [failure(1, NO_TEXT_CONTROL)]);
        assert_eq!(value_of(cx, window, "field"), "");
    }

    fn selection_of(cx: &mut TestAppContext, window: WindowHandle<HostedApp>) -> String {
        eval_in_window(
            cx,
            window,
            "handles[field].selectionStart + ',' + handles[field].selectionEnd;",
        )
    }
}
