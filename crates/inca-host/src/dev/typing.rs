// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The key presses of the `type` automation request, for text and input method steps.

use gpui::{
    AnyWindowHandle, App, InputHandler, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers,
    PlatformInput, WindowHandle,
};
#[cfg(any(test, feature = "automation"))]
use inca_node::NodeId;
use inca_window::EventDispatcher;
#[cfg(any(test, feature = "automation"))]
use serde::Deserialize;
#[cfg(any(test, feature = "automation"))]
use serde_json::Value;

use super::automation::{closed, invalid, settle};
#[cfg(any(test, feature = "automation"))]
use super::composition;
use super::composition::with_handler;
use crate::app::{Failure, HostedApp};

/// The `params` of `type`.
#[cfg(any(test, feature = "automation"))]
#[derive(Deserialize)]
struct Params {
    node: Option<NodeId>,
    steps: Vec<Step>,
}

/// One step of `type`.
#[cfg(any(test, feature = "automation"))]
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Step {
    Text { text: String },
    Mark { text: String },
    Commit { text: String },
    Unmark,
}

/// The key press of `c`: Enter, Space and Tab by name, any other character as itself.
fn keystroke_of(c: char) -> Keystroke {
    let key = match c {
        '\n' => "enter".to_owned(),
        ' ' => "space".to_owned(),
        '\t' => "tab".to_owned(),
        c => c.to_string(),
    };
    Keystroke {
        modifiers: Modifiers::none(),
        key,
        key_char: Some(c.to_string()),
    }
}

/// Fails for a text that holds a control character other than a line feed and a tab.
fn check_text(text: &str) -> Result<(), Failure> {
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return Err(invalid(
            "a text holds a control character other than a line feed and a tab".to_owned(),
        ));
    }
    Ok(())
}

/// Focuses `node` when given, then runs the steps in order, drawing a frame after each key.
#[cfg(any(test, feature = "automation"))]
pub(super) fn type_steps(
    window: WindowHandle<HostedApp>,
    cx: &mut App,
    params: Option<Value>,
) -> Result<(), Failure> {
    let Params { node, steps } = serde_json::from_value(params.unwrap_or(Value::Null))
        .map_err(|err| invalid(format!("invalid params: {err}")))?;
    for step in &steps {
        if let Step::Text { text } = step {
            check_text(text)?;
        }
    }
    settle(window, cx)?;
    if let Some(node) = node {
        focus(window, cx, node)?;
    }
    let dispatcher = window
        .update(cx, |app, _, _| app.session.dispatcher.clone())
        .map_err(closed)?;
    let any = AnyWindowHandle::from(window);
    for step in &steps {
        match step {
            Step::Text { text } => type_text(window, any, cx, &dispatcher, text)?,
            Step::Mark { text } => composition::mark(window, any, cx, &dispatcher, text)?,
            Step::Commit { text } => composition::commit(window, any, cx, &dispatcher, text)?,
            Step::Unmark => composition::unmark(window, any, cx, &dispatcher)?,
        }
    }
    Ok(())
}

/// Asks for the focus of `node` and checks that it holds it after a frame.
#[cfg(any(test, feature = "automation"))]
fn focus(window: WindowHandle<HostedApp>, cx: &mut App, node: NodeId) -> Result<(), Failure> {
    let connected = window
        .update(cx, |app, _, _| {
            app.session
                .host
                .document
                .with(|document, node| document.tree().is_connected(node), node)
        })
        .map_err(closed)?;
    if !connected {
        return Err(invalid(format!("no node {node} in the window")));
    }
    window
        .update(cx, |app, _, _| {
            app.session
                .host
                .document
                .with_mut(|document, node| document.request_focus(node, true), node);
        })
        .map_err(closed)?;
    settle(window, cx)?;
    let focused = window
        .update(cx, |app, window, cx| {
            app.session.cells.focused_node(window, cx)
        })
        .map_err(closed)?;
    if focused == Some(node) {
        return Ok(());
    }
    Err(invalid(format!("node {node} does not take the focus")))
}

/// Types `text`, one key press per character, after checking it holds no control character.
pub(crate) fn type_text(
    window: WindowHandle<HostedApp>,
    any: AnyWindowHandle,
    cx: &mut App,
    dispatcher: &EventDispatcher,
    text: &str,
) -> Result<(), Failure> {
    check_text(text)?;
    for c in text.chars() {
        press(window, any, cx, dispatcher, c)?;
    }
    Ok(())
}

/// Presses and releases the key of `c`.
fn press(
    window: WindowHandle<HostedApp>,
    any: AnyWindowHandle,
    cx: &mut App,
    dispatcher: &EventDispatcher,
    c: char,
) -> Result<(), Failure> {
    let keystroke = keystroke_of(c);
    key_down(window, any, cx, dispatcher, &keystroke, false)?;
    key_up(window, any, cx, &keystroke)
}

/// Presses `keystroke`, with `repeat` as its `is_held`. Its text goes to the node that holds the
/// focus after the `keydown`, unless a listener canceled it.
pub(crate) fn key_down(
    window: WindowHandle<HostedApp>,
    any: AnyWindowHandle,
    cx: &mut App,
    dispatcher: &EventDispatcher,
    keystroke: &Keystroke,
    repeat: bool,
) -> Result<(), Failure> {
    let down = any
        .update(cx, |_, window, cx| {
            window.dispatch_event(
                PlatformInput::KeyDown(KeyDownEvent {
                    keystroke: keystroke.clone(),
                    is_held: repeat,
                    prefer_character_input: false,
                }),
                cx,
            )
        })
        .map_err(closed)?;
    settle(window, cx)?;
    if let (true, Some(text)) = (down.propagate, &keystroke.key_char) {
        let sent = with_handler(any, cx, dispatcher, false, |handler, window, cx| {
            // A key ends a running composition and keeps its text before its own text goes in.
            handler.unmark_text(window, cx);
            handler.replace_text_in_range(None, text, window, cx);
        })?;
        if sent {
            settle(window, cx)?;
        }
    }
    Ok(())
}

/// Releases `keystroke` to the node that holds the focus.
pub(crate) fn key_up(
    window: WindowHandle<HostedApp>,
    any: AnyWindowHandle,
    cx: &mut App,
    keystroke: &Keystroke,
) -> Result<(), Failure> {
    any.update(cx, |_, window, cx| {
        window.dispatch_event(
            PlatformInput::KeyUp(KeyUpEvent {
                keystroke: keystroke.clone(),
            }),
            cx,
        );
    })
    .map_err(closed)?;
    settle(window, cx)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::{AnyWindowHandle, Keystroke, TestAppContext, WindowHandle};
    use inca_test_macros::gpui_cases;
    use serde_json::{Value, json};

    use super::key_down;
    use crate::app::HostedApp;
    use crate::tests::eval_in_window;
    use crate::tests::typing::{
        FIELD, NO_TEXT_CONTROL, OTHER, failure, id_of, log_of, mark, null_result, scene, send,
        steps, text, value_of,
    };
    use crate::tests::{NEVER_SETTLES, capture, serve_on_executor_clock, written};

    #[gpui::test]
    fn a_plain_string_is_typed_into_the_focused_input(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD]);

        steps(cx, &sender, [text("abc")]);

        assert_eq!(value_of(cx, window, "field"), "abc");
    }

    /// Runs the keydown step of `keystroke` on the window of the scene.
    fn key_down_of(
        cx: &mut TestAppContext,
        window: WindowHandle<HostedApp>,
        keystroke: &Keystroke,
        repeat: bool,
    ) {
        cx.update(|cx| {
            let dispatcher = window
                .update(cx, |app, _, _| app.session.dispatcher.clone())
                .unwrap();
            let any = AnyWindowHandle::from(window);
            key_down(window, any, cx, &dispatcher, keystroke, repeat).unwrap();
        });
    }

    #[gpui::test]
    fn a_key_without_text_sends_no_text(cx: &mut TestAppContext) {
        let (window, _, _) = scene(cx, &[FIELD]);

        key_down_of(cx, window, &Keystroke::parse("escape").unwrap(), false);

        assert_eq!(value_of(cx, window, "field"), "");
        assert_eq!(log_of(cx, window), "keydown");
    }

    #[gpui::test]
    fn a_repeated_key_fires_keydown_with_repeat_true(cx: &mut TestAppContext) {
        let (window, _, _) = scene(cx, &[FIELD]);
        eval_in_window(
            cx,
            window,
            r"
            __inca_test_add__(globalThis.field, 'keydown', (e) => {
                globalThis.log.push('repeat:' + e.repeat);
            });
            '';
            ",
        );
        let keystroke = Keystroke::parse("a").unwrap().with_simulated_ime();

        key_down_of(cx, window, &keystroke, true);

        assert_eq!(value_of(cx, window, "field"), "a");
        assert_eq!(log_of(cx, window), "keydown,repeat:true,beforeinput,input");
    }

    #[gpui::test]
    fn a_plain_string_typed_into_an_input_answers_null(cx: &mut TestAppContext) {
        let (_, sender, capturing) = scene(cx, &[FIELD]);

        steps(cx, &sender, [text("abc")]);

        assert_eq!(written(&capturing), [null_result(1)]);
    }

    #[gpui::test]
    fn a_character_fires_keydown_beforeinput_input_and_keyup_in_order(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD]);

        steps(cx, &sender, [text("a")]);

        assert_eq!(log_of(cx, window), "keydown,beforeinput,input,keyup");
    }

    #[gpui::test]
    fn a_canceled_keydown_inserts_no_text(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(
            cx,
            &[
                FIELD,
                "__inca_test_add__(field, 'keydown', (e) => e.preventDefault());",
            ],
        );

        steps(cx, &sender, [text("a")]);

        assert_eq!(value_of(cx, window, "field"), "");
    }

    #[gpui::test]
    fn a_canceled_keydown_still_fires_the_keyup(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(
            cx,
            &[
                FIELD,
                "__inca_test_add__(field, 'keydown', (e) => e.preventDefault());",
            ],
        );

        steps(cx, &sender, [text("a")]);

        assert_eq!(log_of(cx, window), "keydown,keyup");
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::uppercase_and_symbol("A!", "keydown:A/false,keydown:!/false")]
    #[case::non_ascii_and_emoji("é😀", "keydown:é/false,keydown:😀/false")]
    #[case::letter_and_combining_mark("e\u{301}", "keydown:e/false,keydown:\u{301}/false")]
    fn each_character_is_one_key_press_without_shift(
        cx: &mut TestAppContext,
        #[case] typed: &str,
        #[case] expected: &str,
    ) {
        let body = r"
            const field = make('input');
            watch(field, ['keydown'], '', (e) => e.key + '/' + e.shiftKey);
            n.focusNode(field);
        ";
        let (window, sender, _) = scene(cx, &[body]);

        steps(cx, &sender, [text(typed)]);

        assert_eq!(log_of(cx, window), expected);
    }

    #[gpui::test]
    fn a_line_feed_in_an_input_is_an_enter_press_with_a_line_break_beforeinput(
        cx: &mut TestAppContext,
    ) {
        let body = r"
            const field = make('input');
            globalThis.field = field;
            watch(field, ['keydown', 'beforeinput', 'input', 'keyup'], '', (e) => e.key ?? e.inputType);
            n.focusNode(field);
        ";
        let (window, sender, _) = scene(cx, &[body]);

        steps(cx, &sender, [text("\n")]);

        assert_eq!(
            log_of(cx, window),
            "keydown:Enter,beforeinput:insertLineBreak,keyup:Enter"
        );
        assert_eq!(value_of(cx, window, "field"), "");
    }

    #[gpui::test]
    fn a_line_feed_typed_into_a_textarea_inserts_a_line_break(cx: &mut TestAppContext) {
        let body = r"
            const field = make('textarea');
            globalThis.field = field;
            watch(field, ['beforeinput', 'input'], '', (e) => e.inputType);
            n.focusNode(field);
        ";
        let (window, sender, _) = scene(cx, &[body]);

        steps(cx, &sender, [text("a\nb")]);

        assert_eq!(value_of(cx, window, "field"), "a\nb");
        assert_eq!(
            log_of(cx, window),
            "beforeinput:insertText,input:insertText,beforeinput:insertLineBreak,input:insertLineBreak,beforeinput:insertText,input:insertText"
        );
    }

    #[gpui::test]
    fn a_tab_moves_the_focus_to_the_next_field(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD, OTHER]);

        steps(cx, &sender, [text("a\tb")]);

        assert_eq!(value_of(cx, window, "field"), "a");
        assert_eq!(value_of(cx, window, "other"), "b");
    }

    #[gpui::test]
    fn a_space_is_a_space_press_that_inserts_a_space(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD]);

        steps(cx, &sender, [text("a b")]);

        assert_eq!(value_of(cx, window, "field"), "a b");
    }

    #[gpui::test]
    fn a_control_character_fails_before_any_step_runs(cx: &mut TestAppContext) {
        let (window, sender, capturing) = scene(cx, &[FIELD]);

        steps(cx, &sender, [text("a"), text("b\u{1}")]);

        assert_eq!(
            written(&capturing),
            [failure(
                1,
                "a text holds a control character other than a line feed and a tab"
            )]
        );
        assert_eq!(value_of(cx, window, "field"), "");
    }

    #[gpui::test]
    fn node_focuses_a_field_that_was_not_focused(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD, OTHER]);
        let other = id_of(cx, window, "other");

        send(cx, &sender, &json!({ "node": other, "steps": [text("x")] }));

        assert_eq!(value_of(cx, window, "field"), "");
        assert_eq!(value_of(cx, window, "other"), "x");
    }

    #[gpui::test]
    fn node_that_holds_the_focus_fires_no_new_focus_event(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD, "watch(field, ['focus'], '');"]);
        let field = id_of(cx, window, "field");

        send(cx, &sender, &json!({ "node": field, "steps": [] }));

        assert_eq!(log_of(cx, window), "");
    }

    #[gpui::test]
    fn empty_steps_with_a_node_focus_it(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD, OTHER, "watch(other, ['focus'], '');"]);
        let other = id_of(cx, window, "other");

        send(cx, &sender, &json!({ "node": other, "steps": [] }));

        assert_eq!(log_of(cx, window), "focus");
    }

    #[gpui::test]
    fn node_that_takes_no_focus_fails(cx: &mut TestAppContext) {
        let (window, sender, capturing) = scene(
            cx,
            &[FIELD, OTHER, "n.setAttribute(other, 'disabled', '');"],
        );
        let other = id_of(cx, window, "other");

        send(cx, &sender, &json!({ "node": other, "steps": [text("x")] }));

        assert_eq!(
            written(&capturing),
            [failure(1, &format!("node {other} does not take the focus"))]
        );
    }

    #[gpui::test]
    fn node_that_takes_no_focus_runs_no_step(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(
            cx,
            &[FIELD, OTHER, "n.setAttribute(other, 'disabled', '');"],
        );
        let other = id_of(cx, window, "other");

        send(cx, &sender, &json!({ "node": other, "steps": [text("x")] }));

        assert_eq!(value_of(cx, window, "field"), "");
    }

    #[gpui::test]
    fn node_outside_the_tree_fails(cx: &mut TestAppContext) {
        let (_, sender, capturing) = scene(cx, &[FIELD]);

        send(cx, &sender, &json!({ "node": 999, "steps": [] }));

        assert_eq!(
            written(&capturing),
            [failure(1, "no node 999 in the window")]
        );
    }

    #[gpui::test]
    fn a_keydown_listener_that_moves_the_focus_sends_the_text_to_the_new_node(
        cx: &mut TestAppContext,
    ) {
        let (window, sender, _) = scene(
            cx,
            &[
                FIELD,
                OTHER,
                "__inca_test_add__(field, 'keydown', () => n.focusNode(other));",
            ],
        );

        steps(cx, &sender, [text("xy")]);

        assert_eq!(value_of(cx, window, "field"), "");
        assert_eq!(value_of(cx, window, "other"), "xy");
    }

    #[gpui::test]
    fn an_input_listener_that_rewrites_the_value_is_seen_by_the_next_character(
        cx: &mut TestAppContext,
    ) {
        let listener = r"
            __inca_test_add__(field, 'input', () => {
                handles[field].value = handles[field].value.toUpperCase();
            });
        ";
        let (window, sender, _) = scene(cx, &[FIELD, listener]);

        steps(cx, &sender, [text("ab")]);

        assert_eq!(value_of(cx, window, "field"), "AB");
    }

    #[gpui::test]
    fn a_canceled_keydown_that_moves_the_focus_sends_no_text_to_either_node(
        cx: &mut TestAppContext,
    ) {
        let listener = r"
            __inca_test_add__(field, 'keydown', (e) => {
                e.preventDefault();
                n.focusNode(other);
            });
        ";
        let (window, sender, _) = scene(cx, &[FIELD, OTHER, listener]);

        steps(cx, &sender, [text("x")]);

        assert_eq!(value_of(cx, window, "field"), "");
        assert_eq!(value_of(cx, window, "other"), "");
    }

    #[gpui::test]
    fn a_canceled_keydown_that_moves_the_focus_sends_the_keyup_to_the_new_node(
        cx: &mut TestAppContext,
    ) {
        let listener = r"
            watch(other, ['keyup'], 'other:');
            __inca_test_add__(field, 'keydown', (e) => {
                e.preventDefault();
                n.focusNode(other);
            });
        ";
        let (window, sender, _) = scene(cx, &[FIELD, OTHER, listener]);

        steps(cx, &sender, [text("x")]);

        assert_eq!(log_of(cx, window), "keydown,other:keyup");
    }

    #[gpui::test]
    fn an_input_listener_that_moves_the_focus_sends_the_keyup_to_the_new_node(
        cx: &mut TestAppContext,
    ) {
        let listener = r"
            watch(other, ['keyup'], 'other:');
            __inca_test_add__(field, 'input', () => n.focusNode(other));
        ";
        let (window, sender, _) = scene(cx, &[FIELD, OTHER, listener]);

        steps(cx, &sender, [text("a")]);

        assert_eq!(log_of(cx, window), "keydown,beforeinput,input,other:keyup");
    }

    #[gpui::test]
    fn a_frame_is_drawn_after_each_keydown_text_and_keyup(cx: &mut TestAppContext) {
        let ticker = r"
            globalThis.frames = 0;
            const tick = () => {
                globalThis.frames += 1;
                requestAnimationFrame(tick);
            };
            requestAnimationFrame(tick);
        ";
        let (window, sender, _) = scene(cx, &[FIELD, ticker]);
        let frames = |cx: &mut TestAppContext| -> u32 {
            eval_in_window(cx, window, "String(globalThis.frames);")
                .parse()
                .unwrap()
        };
        let start = frames(cx);
        steps(cx, &sender, []);
        let drawn_idle = frames(cx);
        let idle = drawn_idle - start;

        steps(cx, &sender, [text("abc")]);

        assert_eq!(frames(cx) - drawn_idle, idle + 9);
    }

    #[gpui::test]
    fn text_typed_at_a_div_fires_the_key_events(cx: &mut TestAppContext) {
        let body = r"
            const box = make('div');
            n.setAttribute(box, 'tabindex', '0');
            watch(box, ['keydown', 'keyup'], '');
            n.focusNode(box);
        ";
        let (window, sender, _) = scene(cx, &[body]);

        steps(cx, &sender, [text("ab")]);

        assert_eq!(log_of(cx, window), "keydown,keyup,keydown,keyup");
    }

    #[gpui::test]
    fn text_typed_at_a_div_answers_without_error(cx: &mut TestAppContext) {
        let body = r"
            const box = make('div');
            n.setAttribute(box, 'tabindex', '0');
            n.focusNode(box);
        ";
        let (_, sender, capturing) = scene(cx, &[body]);

        steps(cx, &sender, [text("ab")]);

        assert_eq!(written(&capturing), [null_result(1)]);
    }

    #[gpui::test]
    fn text_typed_at_a_readonly_input_fires_beforeinput(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD, "n.setAttribute(field, 'readonly', '');"]);

        steps(cx, &sender, [text("a")]);

        assert_eq!(log_of(cx, window), "keydown,beforeinput,keyup");
    }

    #[gpui::test]
    fn text_typed_at_a_readonly_input_leaves_the_value(cx: &mut TestAppContext) {
        let (window, sender, _) = scene(cx, &[FIELD, "n.setAttribute(field, 'readonly', '');"]);

        steps(cx, &sender, [text("a")]);

        assert_eq!(value_of(cx, window, "field"), "");
    }

    #[gpui::test]
    fn a_line_feed_at_a_focused_button_clicks_it(cx: &mut TestAppContext) {
        let body = r"
            const button = make('button');
            watch(button, ['click'], '');
            n.focusNode(button);
        ";
        let (window, sender, _) = scene(cx, &[body]);

        steps(cx, &sender, [text("\n")]);

        assert_eq!(log_of(cx, window), "click");
    }

    #[gpui::test]
    fn steps_that_ran_before_the_failing_step_stay_applied(cx: &mut TestAppContext) {
        let div = r"
            const box = make('div');
            n.setAttribute(box, 'tabindex', '0');
        ";
        let (window, sender, capturing) = scene(cx, &[FIELD, div]);

        steps(cx, &sender, [text("a\t"), mark("x")]);

        assert_eq!(written(&capturing), [failure(1, NO_TEXT_CONTROL)]);
        assert_eq!(value_of(cx, window, "field"), "a");
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::no_params(Value::Null)]
    #[case::not_an_object(json!([]))]
    #[case::steps_missing(json!({}))]
    #[case::steps_not_a_list(json!({ "steps": 1 }))]
    #[case::unknown_kind(json!({ "steps": [{ "kind": "press", "text": "a" }] }))]
    #[case::step_without_text(json!({ "steps": [{ "kind": "mark" }] }))]
    #[case::node_not_an_id(json!({ "node": "3", "steps": [] }))]
    fn type_with_bad_params_answers_invalid_params(cx: &mut TestAppContext, #[case] params: Value) {
        let (_, sender, capturing) = scene(cx, &[FIELD]);

        send(cx, &sender, &params);

        let sent = written(&capturing);
        assert_eq!(sent[0]["error"]["code"], -32602);
        assert!(
            sent[0]["error"]["message"]
                .as_str()
                .unwrap()
                .starts_with("invalid params:")
        );
    }

    #[gpui::test]
    fn type_before_the_window_opens_answers_unavailable(cx: &mut TestAppContext) {
        let (capturing, writer) = capture();
        let sender = serve_on_executor_clock(cx, NEVER_SETTLES, "/test/entry.js", &writer);
        cx.run_until_parked();

        steps(cx, &sender, []);

        assert_eq!(
            written(&capturing),
            [
                json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32001, "message": "no window is open" } })
            ]
        );
    }
}
