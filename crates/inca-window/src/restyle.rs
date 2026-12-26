// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Redraws the window when a pointer or focus state change reaches a style rule or the drawing of
//! a range `input`.

use std::cell::Cell;

use gpui::Window;
use inca_node::NodeId;
use inca_node::form::InputKind;

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Redraws the window when `changed`, and for the pointer state (`pointer`) only when a
    /// connected rule names it. Returns whether it requested the redraw.
    pub(crate) fn restyle(&self, changed: bool, pointer: bool, window: &mut Window) -> bool {
        let redraw = changed
            && (!pointer
                || self.cells.document.with(
                    |document, ()| document.style().uses_pointer_state(document.tree()),
                    (),
                ));
        if redraw {
            window.refresh();
        }
        redraw
    }

    /// [`Self::restyle`] for a pointer path that now starts at `deepest`, where `last` holds where
    /// it started before. A range `input` is drawn from the path, so the window also redraws when
    /// one joins or leaves it.
    pub(crate) fn restyle_path(
        &self,
        changed: bool,
        deepest: Option<NodeId>,
        last: &Cell<Option<NodeId>>,
        window: &mut Window,
    ) {
        // A range draws no children, so it is only ever the deepest container. The node is kept
        // whatever its type, which a script can change under the pointer.
        let previous = last.replace(deepest);
        let crossed = previous != deepest
            && [previous, deepest]
                .into_iter()
                .flatten()
                .any(|id| self.input_kind_of(id) == Some(InputKind::Range));
        self.restyle(changed, !crossed, window);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{App, TestAppContext, Window};
    use inca_document::{EventPayload, MousePayload};
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;

    use crate::EventDispatcher;
    use crate::test_support::{append, body_of, create, has_state};
    use crate::tests::{add_sheet, fake_dispatcher};

    const FOCUS_RULE: &str = "input:focus { width: 60px }";
    const HOVER_RULE: &str = "div:hover { width: 60px }";

    #[gpui_cases]
    #[gpui::test]
    #[case::focus_changed_without_an_author_rule(true, false, "", true)]
    #[case::focus_unchanged_with_a_focus_rule(false, false, FOCUS_RULE, false)]
    #[case::pointer_changed_with_a_hover_rule(true, true, HOVER_RULE, true)]
    #[case::pointer_changed_with_only_a_focus_rule(true, true, FOCUS_RULE, false)]
    fn restyle_redraws_only_for_a_changed_value_a_rule_reads(
        cx: &mut TestAppContext,
        #[case] changed: bool,
        #[case] pointer: bool,
        #[case] css: &str,
        #[case] expected: bool,
    ) {
        let (dispatcher, cells, _fake) = fake_dispatcher();
        add_sheet(&cells, css);
        let cx = cx.add_empty_window();

        let redrawn = cx.update(|window, _| dispatcher.restyle(changed, pointer, window));

        assert_eq!(redrawn, expected);
    }

    /// A window root that counts its draws.
    struct Draws(Rc<Cell<u32>>);

    impl gpui::Render for Draws {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            self.0.set(self.0.get() + 1);
            gpui::Empty
        }
    }

    /// A step run in a window, reporting whether the window drew again after it.
    type Step<'a> = &'a dyn Fn(&mut Window, &mut App);

    fn redraw_probe(cx: &mut TestAppContext) -> impl FnMut(Step<'_>) -> bool {
        let draws = Rc::new(Cell::new(0));
        let window = cx.add_window(|_, _| Draws(Rc::clone(&draws)));
        move |step| {
            cx.run_until_parked();
            let before = draws.get();
            gpui::AppContext::update_window(cx, window.into(), |_, window, cx| step(window, cx))
                .unwrap();
            cx.run_until_parked();
            draws.get() > before
        }
    }

    /// A dispatcher with a `tag` element of `type` `kind` under `body`, which takes pointer input.
    fn pointed(tag: &str, kind: &'static str) -> (EventDispatcher, NodeId) {
        let (dispatcher, cells, fake) = fake_dispatcher();
        let node = create(&cells, tag);
        set_type(&dispatcher, node, kind);
        append(&cells, body_of(&cells), node);
        // A canceled press moves no focus, whose change would redraw by itself.
        fake.on_walk(|walked| walked.name == "mousedown");
        (dispatcher, node)
    }

    fn set_type(dispatcher: &EventDispatcher, node: NodeId, kind: &'static str) {
        dispatcher.cells.document.with_mut(
            |document, (node, kind)| document.set_attribute(node, "type", kind).unwrap(),
            (node, kind),
        );
    }

    fn payload() -> EventPayload {
        EventPayload::Mouse(MousePayload::at(1.0, 1.0, inca_document::Modifiers::none()))
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::range("input", true)]
    #[case::plain_element("div", false)]
    fn a_range_redraws_for_the_pointer_state_with_no_style_rule(
        cx: &mut TestAppContext,
        tag: &str,
        expected: bool,
    ) {
        let (dispatcher, node) = pointed(tag, "range");
        let mut redraws = redraw_probe(cx);
        let got = [
            redraws(&|window, cx| dispatcher.report_hover(Some(node), window, cx)),
            redraws(&|window, cx| dispatcher.report_hover(None, window, cx)),
            redraws(&|window, cx| dispatcher.pointer_down(node, 0, &payload(), window, cx)),
            redraws(&|window, _| dispatcher.clear_press(window)),
        ];

        assert_eq!(got, [expected; 4]);
    }

    #[gpui::test]
    fn an_input_turned_into_a_range_under_the_pointer_redraws_when_left(cx: &mut TestAppContext) {
        let (dispatcher, node) = pointed("input", "text");
        let mut redraws = redraw_probe(cx);
        redraws(&|window, cx| dispatcher.report_hover(Some(node), window, cx));
        set_type(&dispatcher, node, "range");

        assert!(redraws(
            &|window, cx| dispatcher.report_hover(None, window, cx)
        ));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::the_primary_one_before_the_middle_one(1, 0)]
    #[case::the_right_one_after_the_primary_one(2, 2)]
    fn releasing_one_of_two_held_buttons_ends_the_press(
        cx: &mut TestAppContext,
        #[case] second: u8,
        #[case] released: u8,
    ) {
        let (dispatcher, node) = pointed("input", "range");
        let mut redraws = redraw_probe(cx);
        for button in [0, second] {
            redraws(&|window, cx| {
                dispatcher.pointer_down(node, button, &payload(), window, cx);
            });
        }

        let redrawn = redraws(&|window, cx| {
            dispatcher.pointer_up(node, released, &payload(), window, cx);
        });

        assert_eq!(
            (has_state(&dispatcher.cells, node, ":active"), redrawn),
            (false, true)
        );
    }
}
