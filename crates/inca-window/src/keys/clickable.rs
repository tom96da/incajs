// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The node that Space and Enter click.

use gpui::{App, Window};
use inca_node::NodeId;
use inca_node::form::{input_kind, is_disabled};

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// The focused enabled node that `key`, `space` or `enter`, clicks: a `button`, an `input`
    /// that shows a button or a picker, and for Space a checkbox or radio button.
    pub(super) fn focused_clickable(&self, key: &str, window: &Window, cx: &App) -> Option<NodeId> {
        let platform = self.cells.platform_focus(window, cx);
        self.cells.document.with(
            |document, (platform, space)| {
                let focused = document.focus().held_node(platform);
                focused.filter(|&id| {
                    let tree = document.tree();
                    tree.get(id).is_some_and(|node| {
                        let clicks = node.is_html("button")
                            || node.is_html("input") && {
                                let kind = input_kind(node);
                                kind.clicks_on_enter() || space && kind.checkedness_applies()
                            };
                        clicks && !is_disabled(tree, id)
                    })
                })
            },
            (platform, key == "space"),
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::TestAppContext;
    use inca_document::{Modifiers, MousePayload};
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;

    use crate::test_support::{append, create};
    use crate::tests::SVG;
    use crate::tests::keys::{Scene, scene};

    /// A focused `input` of `kind` under the parent of the scene, after its first button in a
    /// form.
    fn control_scene(cx: &mut TestAppContext, kind: &str) -> (Scene, NodeId) {
        let s = scene(cx);
        let form = create(&s.cells, "form");
        append(&s.cells, s.parent, form);
        append(&s.cells, form, s.first);
        let control = create(&s.cells, "input");
        s.cells.document.with_mut(
            |document, (control, kind): (NodeId, String)| {
                document
                    .set_attribute(control, "type", kind.as_str())
                    .unwrap();
            },
            (control, kind.to_owned()),
        );
        append(&s.cells, form, control);
        s.watch(control);
        s.focus(cx, control);
        s.forget();
        (s, control)
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::checkbox("checkbox")]
    #[case::radio("radio")]
    #[case::submit("submit")]
    #[case::reset("reset")]
    #[case::button("button")]
    #[case::image("image")]
    #[case::color("color")]
    #[case::file("file")]
    fn space_clicks_a_control_at_key_up_after_keyup(cx: &mut TestAppContext, kind: &str) {
        let (s, control) = control_scene(cx, kind);
        s.press(cx, "space");
        assert_eq!(s.types(control, &["click"]), Vec::<String>::new());
        s.release(cx, "space");
        assert_eq!(s.types(control, &["keyup", "click"]), ["keyup", "click"]);
        assert_eq!(s.clicks(), [control]);
        let click = s.walks().into_iter().find(|walk| walk.name == "click");
        // The window fills the offsets from the box of the target.
        let mouse = MousePayload {
            offset_x: 0.0,
            offset_y: 0.0,
            ..click.unwrap().mouse()
        };
        assert_eq!(mouse, MousePayload::keyboard_click(Modifiers::none()));
    }

    #[gpui::test]
    fn space_on_a_text_input_clicks_nothing(cx: &mut TestAppContext) {
        let (s, _) = control_scene(cx, "text");
        s.press(cx, "space");
        s.release(cx, "space");
        assert_eq!(s.clicks(), Vec::<NodeId>::new());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::keydown(false, true)]
    #[case::keyup(true, false)]
    fn a_canceled_space_clicks_nothing(cx: &mut TestAppContext, up: bool, down: bool) {
        let (s, _) = control_scene(cx, "checkbox");
        s.key(cx, "space", false, down);
        s.key(cx, "space", true, up);
        assert_eq!(s.clicks(), Vec::<NodeId>::new());
    }

    #[gpui::test]
    fn a_canceled_keypress_of_space_leaves_the_click(cx: &mut TestAppContext) {
        let (s, control) = control_scene(cx, "checkbox");
        s.cancel_at(control, "keypress");
        s.press(cx, "space");
        s.release(cx, "space");
        assert_eq!(s.clicks(), [control]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::submit("submit")]
    #[case::reset("reset")]
    #[case::button("button")]
    #[case::image("image")]
    #[case::color("color")]
    #[case::file("file")]
    fn enter_clicks_a_control_at_key_down_and_not_the_default_button(
        cx: &mut TestAppContext,
        kind: &str,
    ) {
        let (s, control) = control_scene(cx, kind);
        s.key(cx, "enter", false, false);
        assert_eq!(s.clicks(), [control]);
        assert_eq!(s.take_submits(), Vec::<NodeId>::new());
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
}
