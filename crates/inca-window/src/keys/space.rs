// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The clicks that Space and Enter make on a button, and the mouse press they wait on.

use gpui::{App, Window};
use inca_node::NodeId;
use inca_node::form::is_disabled;

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    pub(super) fn focused_enabled_button(&self, window: &Window, cx: &App) -> Option<NodeId> {
        let platform = self.cells.platform_focus(window, cx);
        self.cells.document.with(
            |document, platform| {
                let focused = document.focus().held_node(platform);
                focused.filter(|id| {
                    document.tree().get(*id).is_some_and(|node| {
                        node.is_html("button") && !is_disabled(document.tree(), *id)
                    })
                })
            },
            platform,
        )
    }

    /// Records the focused enabled button a mouse press landed on.
    pub(crate) fn hold_button(&self, target: NodeId, window: &Window, cx: &App) {
        let window_id = window.window_handle().window_id();
        let held = self
            .focused_enabled_button(window, cx)
            .filter(|button| self.path_from(target).contains(button));
        self.state
            .mouse_held
            .set(held.map(|button| (window_id, button)));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::test_support::{append, create};
    use crate::tests::SVG;
    use crate::tests::keys::{Scene, scene};
    use crate::tests::{at, mouse_at};
    use gpui::{TestAppContext, WindowId};
    use inca_document::{EventPayload, EventTargetId};
    use inca_gpui::EventSink;
    use inca_node::AttributeValue;
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;

    impl Scene {
        fn mouse_up(&self, cx: &mut TestAppContext, node: NodeId) {
            let payload = mouse_at(1.0, 1.0);
            self.in_window(cx, |scene, window, cx| {
                scene
                    .dispatcher
                    .pointer_input("mouseup", node, &payload, window, cx);
            });
        }

        fn set_pending(&self, pending: Option<(WindowId, NodeId)>) {
            self.dispatcher.state.space_down.set(pending);
        }

        fn disable(&self, node: NodeId) {
            self.cells.document.with_mut(
                |document, node| document.set_attribute(node, "disabled", true).unwrap(),
                node,
            );
        }

        fn enable(&self, node: NodeId) {
            self.cells.document.with_mut(
                |document, node| document.remove_attribute(node, "disabled").unwrap(),
                node,
            );
        }
    }

    #[gpui::test]
    fn space_up_after_space_down_clicks_the_button(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui::test]
    fn space_up_without_space_down_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn space_up_with_a_modifier_clicks_the_button(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.key(cx, "ctrl-space", true, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::down(false)]
    #[case::up(true)]
    fn another_key_leaves_the_pending_press(cx: &mut TestAppContext, up: bool) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.key(cx, "a", up, false);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui::test]
    fn space_up_clicks_the_held_button_after_a_space_down_on_another(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.mouse_down(cx, s.second);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.second]);
    }

    #[gpui::test]
    fn space_up_with_a_pending_press_of_another_window_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        let other = scene(cx);
        let other_id = other.window_id(cx);
        s.focus(cx, s.first);
        s.set_pending(Some((other_id, s.first)));
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn space_up_after_space_down_while_disabled_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.disable(s.first);
        s.key(cx, "space", false, false);
        s.enable(s.first);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn space_up_after_the_button_became_disabled_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.disable(s.first);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::enter("enter")]
    #[case::space("space")]
    fn a_focused_non_button_does_not_click(cx: &mut TestAppContext, key: &str) {
        let s = scene(cx);
        s.focus(cx, s.field);
        s.key(cx, key, false, false);
        s.key(cx, key, true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn space_on_a_focused_svg_button_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        let button = s.cells.document.with_mut(
            |document, ()| {
                document
                    .create_element_ns(Some(SVG), None, "button")
                    .unwrap()
            },
            (),
        );
        {
            s.cells.document.with_mut(
                |document, button| document.set_attribute(button, "tabindex", "0").unwrap(),
                button,
            );
            append(&s.cells, s.parent, button);
        }
        s.watch(button);
        s.focus(cx, button);
        assert_eq!(s.focused(cx), Some(button));
        s.key(cx, "space", false, false);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn enter_down_on_a_focused_button_clicks_it(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "enter", false, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui::test]
    fn enter_up_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "enter", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::control("ctrl-enter")]
    #[case::alt("alt-enter")]
    #[case::platform("cmd-enter")]
    fn enter_with_a_command_modifier_clicks_nothing(cx: &mut TestAppContext, key: &str) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, key, false, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn enter_with_shift_clicks_the_button(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "shift-enter", false, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui::test]
    fn space_up_after_an_enter_click_clicks_nothing_more(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.key(cx, "enter", false, false);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui::test]
    fn space_down_after_an_enter_click_still_clicks_on_release(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "enter", false, false);
        s.key(cx, "space", false, false);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first, s.first]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::blur_of_another_node("blur", false)]
    #[case::focusout_of_the_node("focusout", true)]
    fn space_up_after_a_focus_event_that_is_no_blur_of_the_node_clicks_the_button(
        cx: &mut TestAppContext,
        event: &str,
        same_node: bool,
    ) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        let node = if same_node { s.first } else { s.second };
        s.fire(cx, node, event);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui::test]
    fn space_up_after_a_blur_of_the_node_in_another_window_clicks_the_button(
        cx: &mut TestAppContext,
    ) {
        let s = scene(cx);
        let other = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        let payload = EventPayload::Focus {
            related_target: None,
        };
        other.in_window(cx, |_, window, cx| {
            EventSink::fire(&s.dispatcher, s.first, "blur", &payload, window, cx);
        });
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::control("ctrl-enter", false)]
    #[case::alt("alt-enter", false)]
    #[case::platform("cmd-enter", false)]
    #[case::enter_up("enter", true)]
    fn enter_without_a_click_leaves_the_pending_press(
        cx: &mut TestAppContext,
        key: &str,
        up: bool,
    ) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.key(cx, key, up, false);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::enter("enter")]
    #[case::space("space")]
    fn a_key_with_nothing_focused_clicks_nothing(cx: &mut TestAppContext, key: &str) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.blur(cx, s.first);
        s.key(cx, key, false, false);
        s.key(cx, key, true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn space_up_with_a_pending_press_of_another_button_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        let window_id = s.window_id(cx);
        s.focus(cx, s.first);
        s.set_pending(Some((window_id, s.second)));
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::enter("enter")]
    #[case::space("space")]
    fn a_canceled_key_down_clicks_nothing(cx: &mut TestAppContext, key: &str) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, key, false, true);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn a_canceled_other_key_down_leaves_the_pending_press(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.key(cx, "a", false, true);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui::test]
    fn space_up_after_a_canceled_space_down_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.key(cx, "space", false, true);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn a_canceled_space_up_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.key(cx, "space", true, true);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn a_second_space_up_after_a_canceled_one_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.key(cx, "space", true, true);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn a_canceled_enter_down_leaves_the_pending_press(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.key(cx, "enter", false, true);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::enter_click("enter", 0, "disabled", AttributeValue::from(true), None)]
    #[case::tab_move("tab", 1, "tabindex", AttributeValue::from("-1"), Some(2))]
    fn a_job_queued_by_a_key_down_listener_lands_before_the_default_action(
        cx: &mut TestAppContext,
        key: &str,
        changed: usize,
        attribute: &'static str,
        value: AttributeValue,
        focused: Option<usize>,
    ) {
        let s = scene(cx);
        let nodes = [s.first, s.second, s.field];
        let first = s.first;
        let cells = s.cells.clone();
        let fake = s.queue_handle();
        s.on_walk(move |walked| {
            if walked.name == "keydown" && walked.target == EventTargetId::Node(first) {
                let (cells, value) = (cells.clone(), value.clone());
                fake(Box::new(move || {
                    cells.document.with_mut(
                        |document, (nodes, changed, attribute, value)| {
                            document
                                .set_attribute(nodes[changed], attribute, value)
                                .unwrap();
                        },
                        (nodes, changed, attribute, value),
                    );
                }));
            }
            false
        });
        s.focus(cx, s.first);
        s.key(cx, key, false, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
        assert_eq!(s.focused(cx), focused.map(|index| nodes[index]));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::enter("enter")]
    #[case::space("space")]
    fn an_ancestors_canceled_key_down_clicks_nothing(cx: &mut TestAppContext, key: &str) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.cancel_at_parent(true);
        s.key(cx, key, false, false);
        s.cancel_at_parent(false);
        s.key(cx, key, true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn a_mouse_press_on_the_button_leaves_the_pending_press(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.mouse_down(cx, s.first);
        s.mouse_up(cx, s.first);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui::test]
    fn space_up_clicks_the_focused_button_after_a_prevented_mouse_press_on_it(
        cx: &mut TestAppContext,
    ) {
        let s = scene(cx);
        s.cancel_at(s.first, "mousedown");
        s.focus(cx, s.first);
        s.mouse_down(cx, s.first);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui::test]
    fn a_held_mouse_press_takes_one_space_up_click(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.mouse_down(cx, s.first);
        s.key(cx, "space", true, false);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui::test]
    fn an_enter_click_ends_a_held_mouse_press(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.mouse_down(cx, s.first);
        s.key(cx, "enter", false, false);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui::test]
    fn losing_focus_ends_a_held_mouse_press(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.mouse_down(cx, s.first);
        s.focus(cx, s.second);
        s.focus(cx, s.first);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn a_space_press_after_a_held_mouse_click_clicks_again(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.mouse_down(cx, s.first);
        s.key(cx, "space", true, false);
        s.key(cx, "space", false, false);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.first, s.first]);
    }

    #[gpui::test]
    fn a_mouse_press_on_a_non_focusable_node_ends_the_pending_press(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.mouse_down(cx, s.plain);
        s.focus(cx, s.first);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn space_up_clicks_the_button_under_a_held_mouse_press(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.mouse_down(cx, s.second);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), [s.second]);
    }

    #[gpui::test]
    fn space_up_after_the_mouse_release_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.mouse_down(cx, s.first);
        s.mouse_up(cx, s.second);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn space_up_after_a_prevented_mouse_press_elsewhere_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.cancel_at(s.second, "mousedown");
        s.focus(cx, s.first);
        s.mouse_down(cx, s.second);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn enter_down_on_a_disabled_button_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.disable(s.first);
        s.key(cx, "enter", false, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn space_up_after_the_button_lost_focus_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.blur(cx, s.first);
        s.focus(cx, s.first);
        s.key(cx, "space", true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn enter_on_a_disabled_button_leaves_the_pending_press(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "space", false, false);
        s.in_window(cx, |s, window, cx| {
            s.disable(s.first);
            s.send_key("enter", false, window, cx);
            s.enable(s.first);
            s.send_key("space", true, window, cx);
        });
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui::test]
    fn a_key_click_reaches_the_ancestors_while_a_disabled_button_is_hovered(
        cx: &mut TestAppContext,
    ) {
        let s = scene(cx);
        {
            s.cells.document.with_mut(
                |document, first| document.set_style_prop(first, "width", 100.0).unwrap(),
                s.first,
            );
            s.cells.document.with_mut(
                |document, first| document.set_style_prop(first, "height", 50.0).unwrap(),
                s.first,
            );
        }
        s.disable(s.first);
        s.focus(cx, s.second);
        s.in_window(cx, |_, window, cx| window.draw(cx).clear(cx));
        let mut visual = gpui::VisualTestContext::from_window(s.window.into(), cx);
        visual.simulate_mouse_move(at(10.0, 10.0), None, gpui::Modifiers::none());
        s.forget();
        s.key(cx, "enter", false, false);
        let clicks: Vec<_> = s
            .walks()
            .into_iter()
            .filter(|walked| walked.name == "click")
            .collect();
        assert_eq!(clicks.len(), 1);
        assert_eq!(clicks[0].target, EventTargetId::Node(s.second));
        assert!(clicks[0].bubbles);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::enter("enter")]
    #[case::space("space")]
    fn a_focused_descendant_of_a_button_does_not_click_it(cx: &mut TestAppContext, key: &str) {
        let s = scene(cx);
        let inner = {
            let inner = create(&s.cells, "div");
            s.cells.document.with_mut(
                |document, inner| document.set_attribute(inner, "tabindex", "-1").unwrap(),
                inner,
            );
            append(&s.cells, s.first, inner);
            inner
        };
        s.focus(cx, inner);
        assert_eq!(s.focused(cx), Some(inner));
        s.key(cx, key, false, false);
        s.key(cx, key, true, false);
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn a_press_on_a_disabled_button_focuses_its_focusable_ancestor(cx: &mut TestAppContext) {
        let s = scene(cx);
        {
            s.cells.document.with_mut(
                |document, parent| document.set_attribute(parent, "tabindex", "0").unwrap(),
                s.parent,
            );
        }
        s.disable(s.first);
        s.focus(cx, s.second);
        s.mouse_down(cx, s.first);
        assert_eq!(s.focused(cx), Some(s.parent));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::pointerdown("pointerdown")]
    #[case::mousedown("mousedown")]
    fn a_canceled_press_does_not_focus(cx: &mut TestAppContext, event: &str) {
        let s = scene(cx);
        s.cancel_at(s.field, event);
        s.mouse_down(cx, s.field);
        assert_eq!(s.focused(cx), None);
    }

    #[gpui::test]
    fn a_press_on_a_button_focuses_it_right_after_mousedown(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.mouse_down(cx, s.first);
        assert_eq!(
            s.types(s.first, &["mousedown", "focus"]),
            ["mousedown", "focus"]
        );
        assert_eq!(s.focused(cx), Some(s.first));
    }

    #[gpui::test]
    fn a_press_on_a_disabled_button_with_no_focusable_ancestor_blurs(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.disable(s.first);
        s.focus(cx, s.second);
        s.mouse_down(cx, s.first);
        assert_eq!(s.focused(cx), None);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::enter("enter", &["keydown", "keypress", "click", "keyup"])]
    #[case::space("space", &["keydown", "keypress", "keyup", "click"])]
    fn a_key_clicks_a_button_in_its_place_among_the_key_events(
        cx: &mut TestAppContext,
        key: &str,
        want: &[&str],
    ) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.forget();
        s.press(cx, key);
        s.release(cx, key);
        assert_eq!(
            s.types(s.first, &["keydown", "keypress", "click", "keyup"]),
            want
        );
    }

    #[gpui::test]
    fn a_canceled_keypress_of_enter_clicks_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.cancel_at(s.first, "keypress");
        s.focus(cx, s.first);
        s.press(cx, "enter");
        s.release(cx, "enter");
        assert_eq!(s.clicks(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn a_canceled_enter_up_leaves_the_click_of_the_key_down(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        s.key(cx, "enter", false, false);
        s.key(cx, "enter", true, true);
        assert_eq!(s.clicks(), [s.first]);
    }
}
