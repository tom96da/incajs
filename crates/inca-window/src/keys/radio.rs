// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The arrow keys in a radio button group.

use gpui::{App, Window};
use inca_document::geometry::Align;
use inca_document::{DocumentState, EventPayload, Modifiers, MousePayload};
use inca_node::form::InputKind;
use inca_node::{Direction, directionality};

use crate::dispatch::EventDispatcher;
use crate::focus::FocusRegistry;

impl EventDispatcher {
    /// Moves from the focused radio button to the next or previous member of its group that `key`,
    /// `down`, `up`, `right` or `left`, names, and clicks it. Returns false when the focus is on no
    /// radio button.
    pub(super) fn radio_arrow(
        &self,
        key: &str,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let Some(node) = self.cells.focused_node(window, cx) else {
            return false;
        };
        if self.input_kind_of(node) != Some(InputKind::Radio) {
            return false;
        }
        let direction = self
            .cells
            .document
            .with(|document, node| directionality(document.tree(), node), node);
        let forward = match key {
            "down" => true,
            "up" => false,
            "right" => direction == Direction::Ltr,
            _ => direction == Direction::Rtl,
        };
        let (member, plan) = self.cells.document.with_mut(
            |document, (node, forward)| document.plan_radio_step(node, forward),
            (node, forward),
        );
        let Some(member) = member else {
            return true;
        };
        let _ = FocusRegistry::apply(&self.cells.window, plan, window, cx);
        self.cells
            .reveal(member, Align::Reveal, Align::CenterOutside);
        self.cells
            .document
            .with_mut(DocumentState::expect_arrow_click, member);
        let payload = EventPayload::Mouse(MousePayload::keyboard_click(modifiers));
        self.fire(member, "click", &payload, window, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::TestAppContext;
    use inca_document::PointerSource;
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;

    use crate::test_support::{append, create};
    use crate::tests::Walked;
    use crate::tests::input::{input_scene, walked};
    use crate::tests::keys::{Scene, scene};

    /// Three radio buttons of one group under the parent of the scene, the one at `from` focused.
    fn group_scene(cx: &mut TestAppContext, from: usize) -> (Scene, [NodeId; 3]) {
        let s = scene(cx);
        let radios = [(); 3].map(|()| {
            let radio = create(&s.cells, "input");
            s.cells.document.with_mut(
                |document, radio| {
                    document.set_attribute(radio, "type", "radio").unwrap();
                    document.set_attribute(radio, "name", "g").unwrap();
                },
                radio,
            );
            append(&s.cells, s.parent, radio);
            s.watch(radio);
            radio
        });
        s.focus(cx, radios[from]);
        s.forget();
        (s, radios)
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::down(0, "down", "ltr", 1)]
    #[case::right(0, "right", "ltr", 1)]
    #[case::up(1, "up", "ltr", 0)]
    #[case::left(1, "left", "ltr", 0)]
    #[case::down_at_the_last(2, "down", "ltr", 0)]
    #[case::up_at_the_first(0, "up", "ltr", 2)]
    #[case::shift_down(0, "shift-down", "ltr", 1)]
    #[case::rtl_right(1, "right", "rtl", 0)]
    #[case::rtl_left(1, "left", "rtl", 2)]
    #[case::rtl_down(1, "down", "rtl", 2)]
    #[case::rtl_up(1, "up", "rtl", 0)]
    fn an_arrow_focuses_and_clicks_a_member_of_the_radio_group(
        cx: &mut TestAppContext,
        from: usize,
        key: &str,
        dir: &str,
        want: usize,
    ) {
        let (s, radios) = group_scene(cx, from);
        s.cells.document.with_mut(
            |document, (parent, dir): (NodeId, String)| {
                document.set_attribute(parent, "dir", dir.as_str()).unwrap();
            },
            (s.parent, dir.to_owned()),
        );
        s.key(cx, key, false, false);
        assert_eq!(s.focused(cx), Some(radios[want]));
        assert_eq!(s.clicks(), [radios[want]]);
    }

    #[gpui::test]
    fn the_click_of_an_arrow_carries_the_fields_of_a_key_click(cx: &mut TestAppContext) {
        let (s, _) = group_scene(cx, 0);
        s.key(cx, "down", false, false);
        let click = s
            .walks()
            .into_iter()
            .find(|walked| walked.name == "click")
            .unwrap()
            .mouse();
        assert_eq!(click.detail, 0);
        assert_eq!(click.pointer, Some(PointerSource::Keyboard));
    }

    #[gpui::test]
    fn the_focus_of_an_arrow_move_is_reported_on_the_next_frame(cx: &mut TestAppContext) {
        let (s, radios) = group_scene(cx, 0);
        s.key(cx, "down", false, false);
        s.in_window(cx, |_, window, cx| window.draw(cx).clear(cx));
        let order: Vec<_> = s
            .walks()
            .iter()
            .filter(|walked| matches!(walked.name.as_str(), "click" | "focus"))
            .map(Walked::label)
            .collect();
        let member = radios[1];
        assert_eq!(
            order,
            [format!("click@{member}"), format!("focus@{member}")]
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::control("ctrl-down", false)]
    #[case::alt("alt-down", false)]
    #[case::meta("cmd-down", false)]
    #[case::canceled_keydown("down", true)]
    fn an_arrow_with_a_modifier_or_a_canceled_keydown_moves_nothing(
        cx: &mut TestAppContext,
        key: &str,
        canceled: bool,
    ) {
        let (s, radios) = group_scene(cx, 0);
        s.key(cx, key, false, canceled);
        assert_eq!(s.focused(cx), Some(radios[0]));
        assert_eq!(s.clicks(), Vec::<NodeId>::new());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::radio_alone("radio", true)]
    #[case::checkbox("checkbox", false)]
    fn an_arrow_with_no_member_to_go_to_keeps_the_focus(
        cx: &mut TestAppContext,
        kind: &str,
        handled: bool,
    ) {
        let s = input_scene(cx, "");
        s.set_valued(cx, "type", kind);
        s.focus(cx, s.input);
        assert_eq!(s.key(cx, "down"), handled);
        assert_eq!(s.focused(cx), Some(s.input));
        assert!(!walked(&s).iter().any(|walk| walk.starts_with("click@")));
    }
}
