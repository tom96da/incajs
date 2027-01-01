// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The requests of assistive technology: whether a node supports one, and what runs it.

use gpui::{App, Window};
use inca_document::AccessibleAction;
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
        let action = request.action();
        if !self.a11y_supports(node, action) {
            return;
        }
        match request {
            A11yRequest::Click => self.a11y_click(node, window, cx),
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
            A11yRequest::Increment | A11yRequest::Decrement => {
                self.a11y_step(node, action, window, cx);
            }
            A11yRequest::ShowContextMenu => {
                self.fire_context_menu(Some(node), gpui::Modifiers::none(), window, cx);
            }
        }
    }

    pub(crate) fn a11y_supports(&self, node: NodeId, action: AccessibleAction) -> bool {
        self.cells.document.with(
            |document, (node, action)| {
                document.accessibility_tree().node(node).is_some()
                    && document.accessible_actions(node).contains(action)
            },
            (node, action),
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::test_support::{append, body_of, create, html_of, mount_root, remove};
    use crate::tests::fake_dispatcher;
    use crate::tests::keys::{act, names_at, scene, set};
    use gpui::{AppContext as _, TestAppContext};
    use inca_document::{Align, EventTargetId};
    use inca_gpui::A11yRequest;
    use inca_test_macros::gpui_cases;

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
