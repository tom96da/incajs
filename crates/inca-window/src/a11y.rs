// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The actions that assistive technology requests, run through the events and default actions.

use gpui::{App, Window};
use inca_document::{EventPayload, KeyPayload, Modifiers, MousePayload};
use inca_gpui::A11yRequest;
use inca_node::NodeId;

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Runs `request` at `node`. Nothing happens for a node that left the accessibility tree or
    /// that no longer supports the action.
    pub(crate) fn a11y_action(
        &self,
        node: NodeId,
        request: A11yRequest,
        window: &mut Window,
        cx: &mut App,
    ) {
        let supported = self.cells.document.with(
            |document, (node, action)| {
                document.accessibility_tree().node(node).is_some()
                    && document.accessible_actions(node).contains(action)
            },
            (node, request.action()),
        );
        if !supported {
            return;
        }
        match request {
            A11yRequest::Click => {
                let click = MousePayload::keyboard_click(Modifiers::none());
                self.fire(node, "click", &EventPayload::Mouse(click), window, cx);
            }
            A11yRequest::Focus => {
                let requested = self.cells.document.with_mut(
                    |document, node| {
                        let target = document.focus_target(node);
                        if let Some(target) = target {
                            document.request_focus_visible(target, true, true);
                        }
                        target.is_some()
                    },
                    node,
                );
                if requested {
                    window.refresh();
                }
            }
            A11yRequest::SetValue(text) => self.a11y_edit(node, &text, true, window, cx),
            A11yRequest::ReplaceSelectedText(text) => {
                self.a11y_edit(node, &text, false, window, cx);
            }
            A11yRequest::SetTextSelection { anchor, focus } => {
                self.a11y_select(node, anchor, focus, window, cx);
            }
            A11yRequest::ScrollIntoView { block, inline } => {
                self.cells.reveal(node, block, inline);
                window.refresh();
            }
            A11yRequest::Increment => self.a11y_arrow(node, "ArrowUp", window, cx),
            A11yRequest::Decrement => self.a11y_arrow(node, "ArrowDown", window, cx),
            A11yRequest::ShowContextMenu => {
                self.fire_context_menu(Some(node), gpui::Modifiers::none(), window, cx);
            }
        }
    }

    /// Fires `keydown` then `keyup` of `key` at `node`, without `keypress` or a default action.
    fn a11y_arrow(&self, node: NodeId, key: &str, window: &mut Window, cx: &mut App) {
        let payload = EventPayload::Key(KeyPayload {
            key: key.to_owned(),
            printed: key.to_owned(),
            repeat: false,
            modifiers: Modifiers::none(),
            is_composing: false,
        });
        for event in ["keydown", "keyup"] {
            self.fire(node, event, &payload, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::test_support::{append, body_of, create, html_of, mount_root, remove};
    use gpui::{AppContext as _, TestAppContext};
    use inca_document::{Align, EventPayload, EventTargetId, PointerSource};
    use inca_gpui::{A11yRequest, EventSink};
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;

    use crate::tests::Walked;
    use crate::tests::fake_dispatcher;
    use crate::tests::input::{input_scene as text_scene, record, types};
    use crate::tests::keys::{Scene, scene};

    fn act(s: &Scene, cx: &mut TestAppContext, node: NodeId, request: A11yRequest) {
        s.in_window(cx, |s, window, cx| {
            EventSink::a11y_action(&s.dispatcher, node, request, window, cx);
        });
        cx.run_until_parked();
    }

    fn set(s: &Scene, node: NodeId, name: &str, value: &str) {
        s.cells.document.with_mut(
            |document, (node, name, value): (_, String, String)| {
                document.set_attribute(node, &name, value.as_str()).unwrap();
            },
            (node, name.to_owned(), value.to_owned()),
        );
    }

    fn names_at(walks: &[Walked], node: NodeId) -> Vec<&str> {
        walks
            .iter()
            .filter(|walked| walked.target == EventTargetId::Node(node))
            .map(|walked| walked.name.as_str())
            .collect()
    }

    #[gpui::test]
    fn a_click_fires_one_keyboard_click_without_a_mousedown(cx: &mut TestAppContext) {
        let s = scene(cx);
        set(&s, s.plain, "role", "button");
        s.forget();

        act(&s, cx, s.plain, A11yRequest::Click);

        let walks = s.walks();
        assert_eq!(names_at(&walks, s.plain), ["click"]);
        let click = walks[0].mouse();
        assert_eq!(click.pointer, Some(PointerSource::Keyboard));
        assert_eq!((click.client_x, click.client_y), (0.0, 0.0));
    }

    #[gpui::test]
    fn a_click_leaves_the_focus(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.field);

        act(&s, cx, s.first, A11yRequest::Click);

        assert_eq!(s.focused(cx), Some(s.field));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::click_on_a_disabled_button("button", "disabled", "", A11yRequest::Click)]
    #[case::click_on_an_aria_disabled_button("div", "aria-disabled", "true", A11yRequest::Click)]
    #[case::increment_on_a_button("button", "title", "t", A11yRequest::Increment)]
    #[case::click_on_a_hidden_button("div", "aria-hidden", "true", A11yRequest::Click)]
    fn an_unsupported_action_fires_nothing(
        cx: &mut TestAppContext,
        tag: &str,
        name: &str,
        value: &str,
        request: A11yRequest,
    ) {
        let s = scene(cx);
        let node = if tag == "div" { s.plain } else { s.first };
        set(&s, node, "role", "button");
        set(&s, node, name, value);
        s.forget();

        act(&s, cx, node, request);

        assert_eq!(names_at(&s.walks(), node), Vec::<&str>::new());
    }

    #[gpui::test]
    fn a_focus_request_focuses_the_node_at_the_next_frame(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.forget();

        act(&s, cx, s.field, A11yRequest::Focus);

        assert_eq!(s.focused(cx), Some(s.field));
        assert!(s.cells.document.with(
            |document, field| document.tree().is_focus_indicated(field),
            s.field
        ));
        assert_eq!(s.types(s.field, &["focus"]), ["focus"]);
    }

    #[gpui::test]
    fn a_focus_request_at_an_option_focuses_its_listbox(cx: &mut TestAppContext) {
        let s = scene(cx);
        set(&s, s.field, "role", "listbox");
        set(&s, s.field, "aria-activedescendant", "");
        let option = {
            let option = create(&s.cells, "div");
            s.cells.document.with_mut(
                |document, option| document.set_attribute(option, "id", "o").unwrap(),
                option,
            );
            s.cells.document.with_mut(
                |document, option| document.set_attribute(option, "role", "option").unwrap(),
                option,
            );
            append(&s.cells, s.field, option);
            option
        };
        s.in_window(cx, |_, window, cx| window.draw(cx).clear(cx));

        act(&s, cx, option, A11yRequest::Focus);

        assert_eq!(s.focused(cx), Some(s.field));
    }

    #[gpui::test]
    fn a_focus_request_at_a_removed_node_does_nothing(cx: &mut TestAppContext) {
        let s = scene(cx);
        // A script holds the node, so it outlives its removal.
        s.cells
            .document
            .with_mut(|document, field| document.hold(field).unwrap(), s.field);
        remove(&s.cells, s.parent, s.field);

        // The node returns before a frame runs, so only the request itself can focus it.
        s.in_window(cx, |s, window, cx| {
            s.dispatcher
                .a11y_action(s.field, A11yRequest::Focus, window, cx);
            append(&s.cells, s.parent, s.field);
            window.draw(cx).clear(cx);
        });

        assert_eq!(s.focused(cx), None);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::increment(A11yRequest::Increment, "ArrowUp")]
    #[case::decrement(A11yRequest::Decrement, "ArrowDown")]
    fn a_step_presses_an_arrow_at_the_node_without_a_keypress(
        cx: &mut TestAppContext,
        request: A11yRequest,
        key: &str,
    ) {
        let s = scene(cx);
        set(&s, s.plain, "role", "slider");
        s.focus(cx, s.field);
        s.forget();

        act(&s, cx, s.plain, request);

        let walks: Vec<_> = s
            .walks()
            .iter()
            .filter_map(|walked| match &walked.payload {
                EventPayload::Key(pressed) => Some(format!("{}:{}", walked.label(), pressed.key)),
                _ => None,
            })
            .collect();
        let plain = s.plain;
        assert_eq!(
            walks,
            [
                format!("keydown@{plain}:{key}"),
                format!("keyup@{plain}:{key}")
            ]
        );
    }

    #[gpui::test]
    fn an_increment_on_a_number_input_fires_no_key(cx: &mut TestAppContext) {
        let s = text_scene(cx, "5");
        s.set_valued(cx, "type", "number");
        record(&s, s.input, &["keydown", "keyup"]);
        let before = s.state();

        s.in_window(cx, |s, window, cx| {
            let request = A11yRequest::Increment;
            s.dispatcher.a11y_action(s.input, request, window, cx);
        });

        assert_eq!(types(&s), Vec::<String>::new());
        assert_eq!(s.state(), before);
    }

    #[gpui::test]
    fn a_context_menu_request_targets_the_node_at_its_center(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        let center = s
            .cells
            .window
            .with(|window, field| window.layout_of(field).unwrap(), s.field);
        let center = center.bounds.center();
        s.forget();

        act(&s, cx, s.field, A11yRequest::ShowContextMenu);

        let walks = s.walks();
        assert_eq!(names_at(&walks, s.field), ["contextmenu"]);
        let menu = walks[0].mouse();
        assert_eq!(
            (menu.client_x, menu.client_y),
            (f32::from(center.x), f32::from(center.y))
        );
    }

    #[gpui::test]
    fn a_context_menu_request_at_a_node_without_a_box_targets_the_container_at_1_1(
        cx: &mut TestAppContext,
    ) {
        let s = scene(cx);
        let html = html_of(&s.cells);
        s.cells.window.with(
            |window, field| {
                window
                    .layout
                    .with_mut(|layout, field| layout.remove(&field), field)
            },
            s.field,
        );
        s.forget();

        act(&s, cx, s.field, A11yRequest::ShowContextMenu);

        let walks = s.walks();
        assert_eq!(names_at(&walks, html), ["contextmenu"]);
        let menu = walks[0].mouse();
        assert_eq!((menu.client_x, menu.client_y), (1.0, 1.0));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::scroll_into_view(A11yRequest::ScrollIntoView {
        block: Align::End,
        inline: Align::Nearest,
    })]
    #[case::focus(A11yRequest::Focus)]
    fn a_request_brings_the_node_into_view(cx: &mut TestAppContext, request: A11yRequest) {
        let (dispatcher, cells, fake) = fake_dispatcher();
        let (root, scroller, last) = {
            let [root, scroller] = ["div", "div"].map(|tag| create(&cells, tag));
            cells.document.with_mut(
                |document, scroller| document.set_style_prop(scroller, "width", 100.0).unwrap(),
                scroller,
            );
            cells.document.with_mut(
                |document, scroller| document.set_style_prop(scroller, "height", 100.0).unwrap(),
                scroller,
            );
            cells.document.with_mut(
                |document, scroller| {
                    document
                        .set_style_prop(scroller, "overflow_y", "scroll")
                        .unwrap();
                },
                scroller,
            );
            let mut last = scroller;
            for _ in 0..10 {
                last = create(&cells, "div");
                cells.document.with_mut(
                    |document, last| document.set_style_prop(last, "height", 30.0).unwrap(),
                    last,
                );
                append(&cells, scroller, last);
            }
            append(&cells, root, scroller);
            let parent = body_of(&cells);
            append(&cells, parent, root);
            cells.document.with_mut(
                |document, scroller| {
                    document.add_plain_listener(EventTargetId::Node(scroller), "scroll", 1)
                },
                scroller,
            );
            cells.document.with_mut(
                |document, last| document.set_attribute(last, "tabindex", "0").unwrap(),
                last,
            );
            (root, scroller, last)
        };
        let window = mount_root(cx, &dispatcher, root);
        fake.take();

        cx.update_window(window.into(), |_, window, cx| {
            dispatcher.a11y_action(last, request, window, cx);
        })
        .unwrap();
        cx.run_until_parked();

        let item = cells.window.with(
            |window, scroller| window.scroll_handle(scroller).offset().y,
            scroller,
        );
        assert!(f32::from(item) < 0.0);
        assert!(fake.take().iter().any(|walked| walked.name == "scroll"));
    }
}
