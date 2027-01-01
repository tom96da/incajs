// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The requests of assistive technology at a text control.

use gpui::{App, Window};
use inca_document::AccessibleAction;
use inca_gpui::InputRequest;
use inca_node::NodeId;

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Sets the selection of the text control `node` to the bytes from `anchor` to `focus`.
    pub(crate) fn a11y_select(
        &self,
        node: NodeId,
        anchor: usize,
        focus: usize,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.cells.document.with_mut(
            |document, (node, anchor, focus)| {
                document.select_text_control_bytes(node, anchor, focus);
            },
            (node, anchor, focus),
        );
        self.text_changed(node, window, cx);
    }

    /// Runs the change `act` that assistive technology asks of `node` with `action`, after its
    /// composition ends. A control without the focus commits at once, so its `change` fires.
    pub(crate) fn a11y_commit(
        &self,
        node: NodeId,
        action: AccessibleAction,
        window: &mut Window,
        cx: &mut App,
        act: impl FnOnce(&Self, &mut Window, &mut App),
    ) {
        self.apply_unmark(node, window, cx);
        // A `compositionend` listener may have changed what the node takes.
        if !self.a11y_supports(node, action) {
            return;
        }
        let focused = self.cells.focused_node(window, cx) == Some(node);
        if !focused {
            // `commit_text_control` reports no `change` without the baseline of a focus.
            self.cells
                .document
                .with_mut(inca_document::DocumentState::begin_text_control_focus, node);
        }
        act(self, window, cx);
        if focused {
            return;
        }
        let change = self
            .cells
            .document
            .with_mut(inca_document::DocumentState::end_text_control_focus, node);
        if change {
            self.fire_change(node, window, cx);
        }
    }

    /// Puts `text` over the whole value of `node`, or without `whole` over its selection. An
    /// empty text deletes. A control without the focus commits at once, so its `change` fires.
    pub(crate) fn a11y_edit(
        &self,
        node: NodeId,
        text: &str,
        whole: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let action = if whole {
            AccessibleAction::SetValue
        } else {
            AccessibleAction::ReplaceSelectedText
        };
        self.a11y_commit(node, action, window, cx, |this, window, cx| {
            let text = this.lines_of(node).typed(text);
            let state = this.text_control_state(node);
            let range = if whole {
                0..state.value().len()
            } else {
                state.selection()
            };
            if text.is_empty() {
                // The typed path of `apply_input_request` returns without an edit for no text.
                if let Some(edit) = state.delete_range(range) {
                    this.run_edit_into(node, &edit, None, Self::value_settable, window, cx);
                }
            } else if this.editable(node) {
                let range = Some(state.range_to_utf16(&range));
                let request = InputRequest::Replace { range, text };
                this.apply_input_request(node, request, window, cx);
            } else if let Some(edit) = state.replace(Some(state.range_to_utf16(&range)), &text) {
                // No key types into this control, so `apply_input_request` refuses it.
                this.run_edit_into(node, &edit, None, Self::value_settable, window, cx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::test_support::remove;
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::TestAppContext;
    use inca_gpui::{A11yRequest, EventSink};
    use inca_test_macros::gpui_cases;

    use crate::tests::input::{
        InputScene, act_at, cancel_beforeinput, edited, input_scene, log, mark, record, row,
        set_maxlength, textarea_scene, types, user_valid,
    };

    const EVENTS: &[&str] = &["beforeinput", "input", "change"];

    fn act(s: &InputScene, cx: &mut TestAppContext, request: A11yRequest) {
        s.in_window(cx, |s, window, cx| {
            EventSink::a11y_action(&s.dispatcher, s.input, request, window, cx);
        });
        cx.run_until_parked();
    }

    fn set_value(s: &InputScene, cx: &mut TestAppContext, text: &str) {
        act(s, cx, A11yRequest::SetValue(text.to_owned()));
    }

    #[gpui::test]
    fn a_step_is_dropped_when_ending_the_composition_locks_the_input(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.set_valued(cx, "type", "number");
        s.set_valued(cx, "min", "5");
        s.focus(cx, s.input);
        let input = s.input;
        act_at(&s, input, "compositionend", move |cells| {
            cells.document.with_mut(
                |document, input| document.set_attribute(input, "readonly", "").unwrap(),
                input,
            );
        });
        s.in_window(cx, |s, window, cx| {
            EventSink::input_request(&s.dispatcher, s.input, mark("2"), window, cx);
        });

        act(&s, cx, A11yRequest::Increment);

        assert_eq!(s.state().value(), "2");
    }

    #[gpui::test]
    fn a_step_is_dropped_when_ending_the_composition_disables_the_input_for_aria(
        cx: &mut TestAppContext,
    ) {
        let s = input_scene(cx, "");
        s.set_valued(cx, "type", "number");
        s.set_valued(cx, "min", "5");
        s.focus(cx, s.input);
        let input = s.input;
        act_at(&s, input, "compositionend", move |cells| {
            cells.document.with_mut(
                |document, input| {
                    document
                        .set_attribute(input, "aria-disabled", "true")
                        .unwrap();
                },
                input,
            );
        });
        s.in_window(cx, |s, window, cx| {
            EventSink::input_request(&s.dispatcher, s.input, mark("2"), window, cx);
        });

        act(&s, cx, A11yRequest::Increment);

        assert_eq!(s.state().value(), "2");
    }

    #[gpui::test]
    fn a_step_moves_a_readonly_range(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.set_valued(cx, "type", "range");
        s.write_value("50");
        s.set_valued(cx, "readonly", "");

        act(&s, cx, A11yRequest::Increment);

        assert_eq!(s.state().value(), "51");
    }

    #[gpui::test]
    fn a_value_set_on_the_focused_input_fires_change_at_the_blur(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.focus(cx, s.input);
        record(&s, s.input, EVENTS);

        set_value(&s, cx, "xy");

        assert_eq!(types(&s), ["beforeinput", "input"]);
        assert_eq!(s.state().value(), "xy");
        s.focus(cx, s.button);
        assert_eq!(types(&s), ["change"]);
    }

    #[gpui::test]
    fn a_value_set_on_an_unfocused_input_fires_change_at_once(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        record(&s, s.input, EVENTS);

        set_value(&s, cx, "xy");

        assert_eq!(types(&s), ["beforeinput", "input", "change"]);
        assert_eq!(s.state().value(), "xy");
    }

    #[gpui::test]
    fn a_value_past_maxlength_is_cut_to_the_text_that_fits(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        set_maxlength(&s, "4");

        set_value(&s, cx, "cdefgh");

        assert_eq!(s.state().value(), "cdef");
    }

    #[gpui::test]
    fn an_empty_set_value_of_assistive_technology_reaches_a_range_input(cx: &mut TestAppContext) {
        let s = input_scene(cx, "10");
        s.cells.document.with_mut(
            |document, input| document.set_attribute(input, "type", "range").unwrap(),
            s.input,
        );

        set_value(&s, cx, "");

        assert_eq!(s.state().value(), "");
    }

    #[gpui::test]
    fn a_set_value_of_assistive_technology_reaches_a_range_input(cx: &mut TestAppContext) {
        let s = input_scene(cx, "10");
        s.cells.document.with_mut(
            |document, input| document.set_attribute(input, "type", "range").unwrap(),
            s.input,
        );

        set_value(&s, cx, "30");

        assert_eq!(s.state().value(), "30");
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::input_drops_it("input", "a\nb", "ab")]
    #[case::textarea_keeps_it("textarea", "a\nb", "a\nb")]
    #[case::textarea_normalizes_it("textarea", "a\r\nb", "a\nb")]
    fn a_line_break_of_a_value_follows_the_control(
        cx: &mut TestAppContext,
        tag: &str,
        text: &str,
        value: &str,
    ) {
        let s = if tag == "input" {
            input_scene(cx, "z")
        } else {
            textarea_scene(cx, "z")
        };

        set_value(&s, cx, text);

        assert_eq!(s.state().value(), value);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::set_value(A11yRequest::SetValue("z".to_owned()), "z")]
    #[case::replace_selected(A11yRequest::ReplaceSelectedText("z".to_owned()), "abkz")]
    fn a_text_request_ends_the_composition_first(
        cx: &mut TestAppContext,
        request: A11yRequest,
        value: &str,
    ) {
        let s = input_scene(cx, "ab");
        s.focus(cx, s.input);
        s.select(2, 2);
        s.request(cx, mark("k"));
        record(&s, s.input, &["compositionend", "beforeinput"]);

        act(&s, cx, request);

        assert_eq!(types(&s), ["compositionend", "beforeinput"]);
        assert_eq!(s.state().value(), value);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::empty("")]
    #[case::only_a_line_break("\n")]
    fn an_empty_value_deletes_the_content(cx: &mut TestAppContext, text: &str) {
        let s = input_scene(cx, "ab");
        s.focus(cx, s.input);
        record(&s, s.input, EVENTS);

        set_value(&s, cx, text);

        let line = |kind, cancelable, value| {
            row(
                kind,
                Some("deleteContent"),
                None,
                Some(false),
                cancelable,
                value,
            )
        };
        assert_eq!(
            log(&s),
            [line("beforeinput", true, "ab"), line("input", false, "")]
        );
        assert_eq!(s.state().value(), "");
    }

    #[gpui::test]
    fn an_empty_value_on_an_empty_input_fires_nothing(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        record(&s, s.input, EVENTS);

        set_value(&s, cx, "");

        assert_eq!(types(&s), Vec::<String>::new());
    }

    #[gpui::test]
    fn an_empty_value_on_an_unfocused_input_fires_change(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        record(&s, s.input, EVENTS);

        set_value(&s, cx, "");

        assert_eq!(types(&s), ["beforeinput", "input", "change"]);
        assert_eq!(s.state().value(), "");
    }

    #[gpui::test]
    fn an_unfocused_input_has_its_user_validity_when_change_fires(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.set_attribute("required");
        let seen = Rc::new(Cell::new(false));
        let (input, seen_in) = (s.input, Rc::clone(&seen));
        act_at(&s, input, "change", move |cells| {
            seen_in.set(user_valid(cells, input));
        });

        set_value(&s, cx, "");

        assert!(seen.get());
    }

    #[gpui::test]
    fn a_canceled_value_on_an_unfocused_input_changes_nothing(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        record(&s, s.input, EVENTS);
        cancel_beforeinput(&s);

        set_value(&s, cx, "xy");

        assert_eq!(types(&s), ["beforeinput"]);
        assert_eq!(s.state().value(), "ab");
        assert!(!s.user_valid());
    }

    #[gpui::test]
    fn a_focus_and_blur_after_an_unfocused_value_fire_no_change(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        set_value(&s, cx, "xy");
        record(&s, s.input, EVENTS);

        s.focus(cx, s.input);
        s.focus(cx, s.button);

        assert_eq!(types(&s), Vec::<String>::new());
    }

    #[gpui::test]
    fn a_beforeinput_listener_that_removes_the_input_fires_no_change(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        record(&s, s.input, EVENTS);
        let (parent, input) = (s.parent, s.input);
        act_at(&s, input, "beforeinput", move |cells| {
            remove(cells, parent, input);
        });

        set_value(&s, cx, "xy");

        assert_eq!(types(&s), ["beforeinput"]);
    }

    #[gpui::test]
    fn a_beforeinput_listener_that_destroys_the_input_leaves_it_no_text_state(
        cx: &mut TestAppContext,
    ) {
        let s = input_scene(cx, "ab");
        record(&s, s.input, EVENTS);
        let input = s.input;
        act_at(&s, input, "beforeinput", move |cells| {
            let _ = cells.document.with_mut_both(
                &cells.window,
                |document, window, input| document.destroy_node(window, input),
                input,
            );
        });

        set_value(&s, cx, "xy");

        assert_eq!(types(&s), ["beforeinput"]);
        assert!(s.cells.document.with(
            |document, input| document.text_control(input).is_none(),
            input
        ));
    }

    #[gpui::test]
    fn one_undo_restores_a_deleted_value(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.focus(cx, s.input);

        set_value(&s, cx, "");
        s.key(cx, "secondary-z");

        assert_eq!(s.state().value(), "ab");
    }

    #[gpui::test]
    fn a_value_set_on_a_readonly_input_does_nothing(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.set_attribute("readonly");
        record(&s, s.input, EVENTS);

        set_value(&s, cx, "xy");

        assert_eq!(types(&s), Vec::<String>::new());
        assert_eq!(s.state().value(), "ab");
    }

    #[gpui::test]
    fn replace_selected_text_replaces_the_selection_only(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        s.select(1, 2);

        act(&s, cx, A11yRequest::ReplaceSelectedText("X".to_owned()));

        assert_eq!(edited(&s), ("aXc".to_owned(), 2..2, false));
    }

    #[gpui::test]
    fn an_empty_selected_text_replacement_deletes_the_selection(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        s.focus(cx, s.input);
        s.select(1, 2);
        record(&s, s.input, EVENTS);

        act(&s, cx, A11yRequest::ReplaceSelectedText(String::new()));

        assert_eq!(types(&s), ["beforeinput", "input"]);
        assert_eq!(edited(&s), ("ac".to_owned(), 1..1, false));
    }

    #[gpui::test]
    fn selected_text_replaced_on_an_unfocused_input_fires_change(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abc");
        s.select(1, 2);
        record(&s, s.input, EVENTS);

        act(&s, cx, A11yRequest::ReplaceSelectedText("X".to_owned()));

        assert_eq!(types(&s), ["beforeinput", "input", "change"]);
        assert!(s.user_valid());
    }

    #[gpui::test]
    fn a_text_selection_request_selects_from_anchor_to_focus(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.focus(cx, s.input);
        record(&s, s.input, &["select", "selectionchange"]);

        let request = A11yRequest::SetTextSelection {
            anchor: 3,
            focus: 1,
        };
        act(&s, cx, request);

        assert_eq!(edited(&s), ("abcd".to_owned(), 1..3, true));
        assert_eq!(types(&s), ["select", "selectionchange"]);
    }
}
