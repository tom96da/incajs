// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pressed state: the active path of a press and its end.

use gpui::Window;
use inca_node::NodeId;

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Marks the path from `target` as pressed and redraws when a rule or a range reads it.
    pub(super) fn set_press(&self, target: NodeId, window: &mut Window) {
        let path = self.path_from(target);
        let changed = self.cells.document.with_mut(
            |document, path: Vec<NodeId>| document.set_active_path(&path),
            path,
        );
        self.restyle_path(changed, Some(target), &self.state.pressed_deepest, window);
    }

    /// Clears the pressed path and redraws when a rule or a range reads it.
    pub(crate) fn clear_press(&self, window: &mut Window) {
        let changed = self
            .cells
            .document
            .with_mut(|document, ()| document.set_active_path(&[]), ());
        self.restyle_path(changed, None, &self.state.pressed_deepest, window);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::test_support::{append, body_of, create, has_state, remove};
    use inca_jsfence::ScopedCell;
    use std::rc::Rc;

    use crate::tests::pointer::{Scene, scene};
    use crate::tests::state;
    use gpui::TestAppContext;
    use inca_document::{EventPayload, MousePayload};
    use inca_gpui::EventSink as _;
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;

    fn pressed(s: &Scene, node: NodeId) -> bool {
        s.cells
            .document
            .with(|document, node| state(document, node, ":active"), node)
    }

    /// Records into the returned cell whether `node` is `:active` at each walk of `name`.
    fn active_at(s: &Scene, name: &'static str, node: NodeId) -> Rc<ScopedCell<Vec<bool>>> {
        let seen = Rc::new(ScopedCell::new(Vec::new()));
        let (cells, log) = (Rc::clone(&s.cells), Rc::clone(&seen));
        s.on_walk(move |walked| {
            if walked.name == name {
                let now = cells
                    .document
                    .with(|document, node| state(document, node, ":active"), node);
                log.with_mut(std::vec::Vec::push, now);
            }
            false
        });
        seen
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::left(0)]
    #[case::middle(1)]
    fn a_press_marks_the_node_before_pointerdown_fires(
        cx: &mut TestAppContext,
        #[case] button: u8,
    ) {
        let mut s = scene(cx);
        let seen = active_at(&s, "pointerdown", s.a);
        s.down(s.a, button);

        assert_eq!(seen.with(|seen, ()| seen.clone(), ()), [true]);
    }

    #[gpui::test]
    fn the_last_release_clears_the_press_before_pointerup_fires(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        let seen = active_at(&s, "pointerup", s.a);
        s.down(s.a, 0);
        s.up(s.a, s.a, 0);

        assert_eq!(seen.with(|seen, ()| seen.clone(), ()), [false]);
    }

    #[gpui::test]
    fn a_right_press_marks_nothing(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.down(s.a, 2);

        assert!(!pressed(&s, s.a));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::the_button(false)]
    #[case::a_child_of_the_button(true)]
    fn a_press_on_a_disabled_button_marks_it_and_its_ancestors(
        cx: &mut TestAppContext,
        #[case] on_child: bool,
    ) {
        let mut s = scene(cx);
        let (button, child) = {
            let button = create(&s.cells, "button");
            let child = create(&s.cells, "span");
            s.cells.document.with_mut(
                |document, button| document.set_attribute(button, "disabled", true).unwrap(),
                button,
            );
            append(&s.cells, button, child);
            let root = body_of(&s.cells);
            append(&s.cells, root, button);
            (button, child)
        };
        s.down(if on_child { child } else { button }, 0);

        assert!(pressed(&s, button));
        assert!(pressed(&s, body_of(&s.cells)));
    }

    #[gpui::test]
    fn a_second_left_press_replaces_the_pressed_path(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.down(s.a, 0);
        s.down(s.b, 0);

        assert!(!pressed(&s, s.a));
        assert!(pressed(&s, s.b));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::left_then_middle(0, 1)]
    #[case::middle_then_left(1, 0)]
    #[case::left_then_right(0, 2)]
    fn a_second_press_elsewhere_leaves_the_press_on_the_first_element(
        cx: &mut TestAppContext,
        #[case] first: u8,
        #[case] second: u8,
    ) {
        let mut s = scene(cx);
        s.down(s.a, first);
        s.down(s.b, second);
        let held = (pressed(&s, s.a), pressed(&s, s.b));

        s.up(s.b, s.b, second);

        assert_eq!((held, pressed(&s, s.a)), ((true, false), false));
    }

    #[gpui::test]
    fn a_press_while_only_the_right_button_is_held_marks_its_element(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.down(s.b, 2);
        s.down(s.a, 0);

        assert!(pressed(&s, s.a));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::middle(1)]
    #[case::right(2)]
    fn a_press_on_a_bar_leaves_the_pressed_path_as_it_is(
        cx: &mut TestAppContext,
        #[case] button: u8,
    ) {
        let mut s = scene(cx);
        s.down(s.a, 0);
        s.bar_down(s.b, button);

        assert_eq!((pressed(&s, s.a), pressed(&s, s.b)), (true, false));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::middle(1, 1)]
    #[case::right(2, 2)]
    #[case::left_before_the_bar_button(1, 0)]
    fn a_release_on_a_bar_ends_the_press_with_a_button_still_held(
        cx: &mut TestAppContext,
        #[case] second: u8,
        #[case] released: u8,
    ) {
        let mut s = scene(cx);
        s.down(s.a, 0);
        s.bar_down(s.b, second);
        s.bar_up(s.b, released);

        assert!(!pressed(&s, s.a));
    }

    #[gpui::test]
    fn a_move_with_no_button_clears_a_press_whose_release_was_lost(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.down(s.a, 0);
        s.moved(s.a, (3.0, 3.0));

        assert!(!pressed(&s, s.a));
    }

    /// Presses `a` and moves the pointer to `b` with the button still held.
    fn drag_out(s: &mut Scene) {
        s.hover(s.a);
        s.down(s.a, 0);
        let sink = s.dispatcher.clone();
        let b = s.b;
        let held = EventPayload::Mouse(MousePayload {
            buttons: 1,
            ..MousePayload::at(5.0, 5.0, inca_document::Modifiers::none())
        });
        s.cx.update(|window, cx| {
            sink.pointer_over(b, window, cx);
            sink.pointer_input("mousemove", b, &held, window, cx);
        });
    }

    #[gpui::test]
    fn a_move_out_of_the_pressed_node_moves_the_hover(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        drag_out(&mut s);

        assert!(has_state(&s.cells, s.b, ":hover"));
        assert!(!has_state(&s.cells, s.a, ":hover"));
    }

    #[gpui::test]
    fn a_move_out_of_the_pressed_node_keeps_the_press(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        drag_out(&mut s);

        assert!(pressed(&s, s.a));
        assert!(!pressed(&s, s.b));
    }

    #[gpui::test]
    fn a_pressed_node_moved_inside_its_parent_keeps_the_press_state(cx: &mut TestAppContext) {
        let mut s = scene(cx);
        s.down(s.a, 0);
        let root = body_of(&s.cells);
        remove(&s.cells, root, s.a);
        s.cells.document.with_mut_viewing(
            &s.cells.window,
            |document, window, (root, a, b)| {
                document.insert_before(window, root, a, Some(b)).unwrap()
            },
            (root, s.a, s.b),
        );

        assert!(pressed(&s, s.a));
    }
}
