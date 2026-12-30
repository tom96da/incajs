// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `select` automation request: a click on a `select`, the arrow keys in its popup and Enter.

use gpui::{AnyWindowHandle, App, Keystroke, Modifiers, WindowHandle};
use inca_node::form::{is_option_disabled, options};
use inca_node::{NodeId, SelectPopup};
#[cfg(any(test, feature = "automation"))]
use serde::Deserialize;
#[cfg(any(test, feature = "automation"))]
use serde_json::Value;

use super::automation::{click_node, closed, invalid, settle};
use super::typing::{key_down, key_up};
use crate::app::{Failure, HostedApp};

/// The `params` of `select`.
#[cfg(any(test, feature = "automation"))]
#[derive(Deserialize)]
struct Params {
    node: NodeId,
    option: NodeId,
}

/// Reads the `params` of `select` and chooses the option.
#[cfg(any(test, feature = "automation"))]
pub(super) fn select(
    window: WindowHandle<HostedApp>,
    cx: &mut App,
    params: Option<Value>,
) -> Result<(), Failure> {
    let Params { node, option } = serde_json::from_value(params.unwrap_or(Value::Null))
        .map_err(|err| invalid(format!("invalid params: {err}")))?;
    choose(window, cx, node, option)
}

/// Clicks the `select` `node` unless its popup is open, moves the highlight of the popup to
/// `option` and presses Enter. A request that cannot reach `option` closes the popup and chooses
/// nothing.
pub(crate) fn choose(
    window: WindowHandle<HostedApp>,
    cx: &mut App,
    node: NodeId,
    option: NodeId,
) -> Result<(), Failure> {
    settle(window, cx)?;
    let count = window
        .update(cx, |app, _, _| {
            app.session.host.document.with(
                |document, (node, option)| {
                    let tree = document.tree();
                    if !tree.get(node).is_some_and(|node| node.is_html("select")) {
                        return Err(format!("node {node} is not a select"));
                    }
                    let list = options(tree, node);
                    if !list.contains(&option) || is_option_disabled(tree, option) {
                        return Err(format!(
                            "node {option} is not an enabled option of node {node}"
                        ));
                    }
                    Ok(list.len())
                },
                (node, option),
            )
        })
        .map_err(closed)?
        .map_err(invalid)?;
    // A press on a `select` closes its open popup.
    if popup_of(window, cx, node)?.is_none() {
        click_node(window, cx, node)?;
        settle(window, cx)?;
    }
    if popup_of(window, cx, node)?.is_none() {
        return Err(invalid(format!("the popup of node {node} did not open")));
    }
    // A frame callback of the page runs at each press and can change the list, so each key is
    // decided on the list as it is then. The bound ends the walk on a list that keeps changing.
    for _ in 0..=2 * count {
        let Some(key) = next_key(window, cx, node, option)? else {
            break;
        };
        press(window, cx, key)?;
        if key == "enter" {
            return Ok(());
        }
    }
    let dispatcher = window
        .update(cx, |app, _, _| app.session.dispatcher.clone())
        .map_err(closed)?;
    AnyWindowHandle::from(window)
        .update(cx, |_, window, cx| dispatcher.dismiss_popup(window, cx))
        .map_err(closed)?;
    settle(window, cx)?;
    Err(invalid(format!("node {option} cannot be highlighted")))
}

/// The next key toward `option` in the open popup of `node`, Enter once it is highlighted. `None`
/// when the popup closed or `option` can no longer be chosen.
fn next_key(
    window: WindowHandle<HostedApp>,
    cx: &mut App,
    node: NodeId,
    option: NodeId,
) -> Result<Option<&'static str>, Failure> {
    window
        .update(cx, |app, _, _| {
            app.session.host.document.with(
                |document, (node, option)| {
                    let tree = document.tree();
                    let popup = tree.popup().filter(|popup| popup.select == node)?;
                    if !document.choosable_options(node).contains(&option) {
                        return None;
                    }
                    if popup.highlighted == Some(option) {
                        return Some("enter");
                    }
                    let list = options(tree, node);
                    let position = |id| list.iter().position(|&item| Some(item) == id);
                    let down = position(Some(option)) > position(popup.highlighted);
                    Some(if down { "down" } else { "up" })
                },
                (node, option),
            )
        })
        .map_err(closed)
}

/// The open popup of the `select` `node`, if it has one.
fn popup_of(
    window: WindowHandle<HostedApp>,
    cx: &mut App,
    node: NodeId,
) -> Result<Option<SelectPopup>, Failure> {
    let popup = window
        .update(cx, |app, _, _| {
            app.session
                .host
                .document
                .with(|document, ()| document.tree().popup(), ())
        })
        .map_err(closed)?;
    Ok(popup.filter(|popup| popup.select == node))
}

/// Presses and releases the named key.
fn press(window: WindowHandle<HostedApp>, cx: &mut App, key: &str) -> Result<(), Failure> {
    let dispatcher = window
        .update(cx, |app, _, _| app.session.dispatcher.clone())
        .map_err(closed)?;
    let any = AnyWindowHandle::from(window);
    let keystroke = Keystroke {
        modifiers: Modifiers::none(),
        key: key.to_owned(),
        key_char: None,
    };
    key_down(window, any, cx, &dispatcher, &keystroke, false)?;
    key_up(window, any, cx, &keystroke)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::{TestAppContext, WindowHandle};
    use inca_test_macros::gpui_cases;
    use serde_json::{Value, json};

    use crate::app::HostedApp;
    use crate::tests::typing::{failure, id_of, log_of, null_result, scene};
    use crate::tests::{eval_in_window, request_with, written};

    /// A `select` with the options `a`, `b` (disabled), `c` and `d` (not displayed), and `a`
    /// selected. It logs its `input` and `change`.
    const SELECT: &str = r"
        const select = make('select');
        globalThis.select = select;
        for (const name of ['a', 'b', 'c', 'd']) {
            const option = make('option');
            globalThis[name] = option;
            n.appendChild(select, option);
        }
        n.setAttribute(b, 'disabled', '');
        n.setStyle(d, 'display', 'none');
        watch(select, ['input', 'change'], '');
    ";

    fn choose(
        cx: &mut TestAppContext,
        sender: &async_channel::Sender<String>,
        window: WindowHandle<HostedApp>,
        node: &str,
        option: &str,
    ) {
        let params =
            json!({ "node": id_of(cx, window, node), "option": id_of(cx, window, option) });
        request_with(sender, 1, "select", &params);
        cx.run_until_parked();
    }

    fn selected(cx: &mut TestAppContext, window: WindowHandle<HostedApp>) -> String {
        eval_in_window(
            cx,
            window,
            r"
            ['a', 'b', 'c', 'd']
                .filter((name) => __inca_native__.selectedOptions(select).includes(globalThis[name]))
                .join();
            ",
        )
    }

    fn message(cx: &mut TestAppContext, window: WindowHandle<HostedApp>, text: &str) -> Value {
        let mut text = text.to_owned();
        for name in ["select", "a", "b", "c", "d"] {
            let id = id_of(cx, window, name).to_string();
            text = text.replace(&format!("{{{name}}}"), &id);
        }
        failure(1, &text)
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::below("a", "c")]
    #[case::above("c", "a")]
    #[case::already_selected("a", "a")]
    fn select_chooses_an_option(cx: &mut TestAppContext, #[case] from: &str, #[case] to: &str) {
        let start = format!("n.setAttribute({from}, 'selected', '');");
        let (window, sender, capturing) = scene(cx, &[SELECT, &start]);

        choose(cx, &sender, window, "select", to);

        assert_eq!(written(&capturing), [null_result(1)]);
        assert_eq!(selected(cx, window), to);
        let events = if from == to { "" } else { "input,change" };
        assert_eq!(log_of(cx, window), events);
    }

    /// Opens the popup of `select` by a `click` request.
    fn open(
        cx: &mut TestAppContext,
        sender: &async_channel::Sender<String>,
        window: WindowHandle<HostedApp>,
    ) {
        let params = json!({ "node": id_of(cx, window, "select") });
        request_with(sender, 1, "click", &params);
        cx.run_until_parked();
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::not_a_select("a", "c", "", "node {a} is not a select")]
    #[case::a_disabled_option(
        "select",
        "b",
        "",
        "node {b} is not an enabled option of node {select}"
    )]
    #[case::no_option_of_the_list(
        "select",
        "select",
        "",
        "node {select} is not an enabled option of node {select}"
    )]
    #[case::a_disabled_select(
        "select",
        "c",
        "n.setAttribute(select, 'disabled', '');",
        "the popup of node {select} did not open"
    )]
    #[case::a_hidden_option("select", "d", "", "node {d} cannot be highlighted")]
    #[case::an_option_hidden_under_the_popup(
        "select",
        "c",
        r"
        n.removeAttribute(b, 'disabled');
        __inca_test_add__(select, 'mousedown', () => {
            requestAnimationFrame(() => requestAnimationFrame(() => {
                n.setStyle(c, 'display', 'none');
            }));
        });
        ",
        "node {c} cannot be highlighted"
    )]
    #[case::the_popup_closed_by_a_script(
        "select",
        "c",
        r"
        n.removeAttribute(b, 'disabled');
        watch(n.bodyElement(n.documentNodeId()), ['keydown'], '');
        __inca_test_add__(select, 'mousedown', () => {
            requestAnimationFrame(() => requestAnimationFrame(() => {
                n.setStyle(select, 'display', 'none');
            }));
        });
        ",
        "node {c} cannot be highlighted"
    )]
    #[case::a_click_on_another_select(
        "select",
        "c",
        r"
        const other = make('select');
        n.setStyle(other, 'margin-top', -20);
        ",
        "the popup of node {select} did not open"
    )]
    fn select_fails(
        cx: &mut TestAppContext,
        #[case] node: &str,
        #[case] option: &str,
        #[case] setup: &str,
        #[case] expected: &str,
    ) {
        let (window, sender, capturing) = scene(cx, &[SELECT, setup]);

        choose(cx, &sender, window, node, option);

        let expected = message(cx, window, expected);
        assert_eq!(written(&capturing), [expected]);
        assert_eq!(selected(cx, window), "a");
        assert_eq!(log_of(cx, window), "");
    }

    /// The open popup of the `select` of [`SELECT`], if it has one.
    fn popup_state(
        cx: &mut TestAppContext,
        window: WindowHandle<HostedApp>,
    ) -> Option<inca_node::SelectPopup> {
        let node = serde_json::from_value(json!(id_of(cx, window, "select"))).unwrap();
        cx.update(|cx| super::popup_of(window, cx, node).ok().flatten())
    }

    #[gpui::test]
    fn select_follows_options_that_the_opening_press_reorders(cx: &mut TestAppContext) {
        let reorder = "__inca_test_add__(select, 'mousedown', () => n.insertBefore(select, c, a));";
        let (window, sender, capturing) = scene(cx, &[SELECT, reorder]);

        choose(cx, &sender, window, "select", "c");

        assert_eq!(written(&capturing), [null_result(1)]);
        assert_eq!(selected(cx, window), "c");
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::after_one_frame(1)]
    #[case::at_the_first_arrow(3)]
    #[case::after_the_first_arrow(4)]
    #[case::after_the_choice(8)]
    fn select_answers_what_it_chose_of_an_option_hidden_during_the_request(
        cx: &mut TestAppContext,
        #[case] frames: u32,
    ) {
        let hide = format!(
            r"
            let left = {frames};
            const tick = () => {{
                if (--left) requestAnimationFrame(tick);
                else n.setStyle(c, 'display', 'none');
            }};
            __inca_test_add__(select, 'mousedown', () => requestAnimationFrame(tick));
            "
        );
        let (window, sender, capturing) = scene(cx, &[SELECT, &hide]);

        choose(cx, &sender, window, "select", "c");

        let succeeded = written(&capturing) == [null_result(1)];
        assert_eq!(selected(cx, window) == "c", succeeded);
        assert_eq!(popup_state(cx, window), None);
    }

    #[gpui::test]
    fn select_on_a_hidden_option_closes_the_popup(cx: &mut TestAppContext) {
        let (window, sender, capturing) = scene(cx, &[SELECT]);
        choose(cx, &sender, window, "select", "d");
        assert_eq!(popup_state(cx, window), None);
        capturing.clear();

        choose(cx, &sender, window, "select", "c");

        assert_eq!(written(&capturing), [null_result(1)]);
    }

    #[gpui::test]
    fn select_chooses_in_a_popup_that_is_already_open(cx: &mut TestAppContext) {
        let (window, sender, capturing) = scene(cx, &[SELECT]);
        open(cx, &sender, window);
        capturing.clear();

        choose(cx, &sender, window, "select", "c");

        assert_eq!(written(&capturing), [null_result(1)]);
        assert_eq!(selected(cx, window), "c");
    }

    #[gpui::test]
    fn select_on_a_hidden_option_leaves_a_pending_option_unchosen(cx: &mut TestAppContext) {
        let (window, sender, capturing) = scene(cx, &[SELECT]);
        open(cx, &sender, window);
        cx.update(|cx| super::press(window, cx, "down").unwrap());
        capturing.clear();

        choose(cx, &sender, window, "select", "d");

        let expected = message(cx, window, "node {d} cannot be highlighted");
        assert_eq!(written(&capturing), [expected]);
        assert_eq!(selected(cx, window), "a");
        assert_eq!(log_of(cx, window), "");
    }
}
