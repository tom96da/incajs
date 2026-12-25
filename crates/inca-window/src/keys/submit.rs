// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The implicit submission that Enter runs at a field of a form.

use gpui::{App, Window};
use inca_document::{EventPayload, Modifiers, MousePayload};
use inca_node::NodeId;
use inca_node::form::{Implicit, implicit_submission};

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Clicks the default button of the form of `field`, or submits a form with no submit button,
    /// as Enter at `field` does.
    pub(crate) fn submit_implicitly(
        &self,
        field: NodeId,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut App,
    ) {
        let action = self.cells.document.with(
            |document, field| implicit_submission(document.tree(), field),
            field,
        );
        match action {
            Some(Implicit::Click(button)) => {
                let payload = EventPayload::Mouse(MousePayload::keyboard_click(modifiers));
                self.fire(button, "click", &payload, window, cx);
            }
            Some(Implicit::Submit(form)) => self.turn(window, cx, |_, _| {
                if self.script.submit(form) {
                    self.drain_observed();
                }
            }),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::TestAppContext;
    use inca_document::Modifiers;
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;

    use crate::test_support::{append, create};
    use crate::tests::input::{InputScene, act_at, cancel, input_scene, record, types, walked};
    use crate::tests::keys::{Scene, scene};

    /// A form around the input of an [`input_scene`] and, with `button`, around its button.
    fn form_scene(cx: &mut TestAppContext, button: bool) -> (InputScene, NodeId) {
        let s = input_scene(cx, "");
        let form = create(&s.cells, "form");
        append(&s.cells, s.parent, form);
        append(&s.cells, form, s.input);
        if button {
            append(&s.cells, form, s.button);
        }
        (s, form)
    }

    /// Records the `change` of the input and the `click` of the button, then types into the input
    /// and presses Enter.
    fn type_and_enter(cx: &mut TestAppContext, s: &InputScene) {
        s.focus(cx, s.input);
        record(s, s.input, &["change"]);
        s.key(cx, "x enter");
    }

    fn clicks_of_button(s: &InputScene) -> usize {
        let click = format!("click@{}", s.button);
        walked(s).iter().filter(|walk| **walk == click).count()
    }

    #[gpui::test]
    fn enter_in_a_field_clicks_the_default_button_after_change(cx: &mut TestAppContext) {
        let (s, _) = form_scene(cx, true);
        type_and_enter(cx, &s);
        let walks = walked(&s);
        let change = format!("change@{}", s.input);
        let click = format!("click@{}", s.button);
        let at = |want: &str| walks.iter().position(|walk| walk == want);
        assert!(at(&change).unwrap() < at(&click).unwrap());
        assert_eq!(s.focused(cx), Some(s.input));
    }

    #[gpui::test]
    fn enter_submits_once_when_a_change_listener_retypes_the_field(cx: &mut TestAppContext) {
        let (s, _) = form_scene(cx, true);
        let input = s.input;
        act_at(&s, input, "change", move |cells| {
            cells.document.with_mut(
                |document, input| document.set_attribute(input, "type", "checkbox").unwrap(),
                input,
            );
        });
        type_and_enter(cx, &s);
        assert_eq!(clicks_of_button(&s), 1);
    }

    #[gpui::test]
    fn enter_in_a_field_with_a_disabled_default_button_clicks_nothing(cx: &mut TestAppContext) {
        let (s, _) = form_scene(cx, true);
        s.cells.document.with_mut(
            |document, button| document.set_attribute(button, "disabled", true).unwrap(),
            s.button,
        );
        type_and_enter(cx, &s);
        assert_eq!(clicks_of_button(&s), 0);
        assert_eq!(s.fake.take_submits(), Vec::<NodeId>::new());
    }

    #[gpui::test]
    fn enter_in_the_only_field_of_a_buttonless_form_submits_it(cx: &mut TestAppContext) {
        let (s, form) = form_scene(cx, false);
        type_and_enter(cx, &s);
        assert_eq!(s.fake.take_submits(), [form]);
    }

    #[gpui::test]
    fn an_implicit_submission_of_a_buttonless_form_drains_the_jobs(cx: &mut TestAppContext) {
        let (s, _) = form_scene(cx, false);
        let ran = Rc::new(Cell::new(false));
        let job = Rc::clone(&ran);
        s.fake.queue_job(move || job.set(true));
        // A key press would also drain the jobs through its own events.
        s.in_window(cx, |s, window, cx| {
            s.dispatcher
                .submit_implicitly(s.input, Modifiers::none(), window, cx);
        });
        assert!(ran.get());
    }

    #[gpui::test]
    fn enter_in_a_buttonless_form_with_two_fields_submits_nothing(cx: &mut TestAppContext) {
        let (s, form) = form_scene(cx, false);
        let other = create(&s.cells, "input");
        append(&s.cells, form, other);
        type_and_enter(cx, &s);
        assert_eq!(s.fake.take_submits(), Vec::<NodeId>::new());
    }

    #[gpui::test]
    fn enter_in_a_textarea_of_a_form_submits_nothing(cx: &mut TestAppContext) {
        let s = crate::tests::input::textarea_scene(cx, "");
        let form = create(&s.cells, "form");
        append(&s.cells, s.parent, form);
        append(&s.cells, form, s.input);
        append(&s.cells, form, s.button);
        type_and_enter(cx, &s);
        assert_eq!(clicks_of_button(&s), 0);
        assert_eq!(s.fake.take_submits(), Vec::<NodeId>::new());
    }

    #[gpui::test]
    fn a_canceled_enter_that_retypes_the_field_submits_nothing(cx: &mut TestAppContext) {
        let (s, _) = form_scene(cx, true);
        let input = s.input;
        s.focus(cx, input);
        act_at(&s, input, "beforeinput", move |cells| {
            cells.document.with_mut(
                |document, input| document.set_attribute(input, "type", "checkbox").unwrap(),
                input,
            );
        });
        cancel(&s, input, "beforeinput");
        s.key(cx, "enter");
        assert_eq!(clicks_of_button(&s), 0);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::keydown("keydown")]
    #[case::keypress("keypress")]
    #[case::beforeinput("beforeinput")]
    fn a_canceled_enter_fires_no_change_and_submits_nothing(cx: &mut TestAppContext, event: &str) {
        let (s, _) = form_scene(cx, true);
        s.focus(cx, s.input);
        s.key(cx, "x");
        record(&s, s.input, &["change"]);
        cancel(&s, s.input, event);
        s.key(cx, "enter");
        assert_eq!(clicks_of_button(&s), 0);
        assert_eq!(types(&s), Vec::<String>::new());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::with_button(true, 1)]
    #[case::buttonless(false, 0)]
    fn enter_in_a_date_field_fires_change_and_no_beforeinput(
        cx: &mut TestAppContext,
        button: bool,
        clicks: usize,
    ) {
        let (s, _) = form_scene(cx, button);
        s.cells.document.with_mut(
            |document, input| document.set_attribute(input, "type", "date").unwrap(),
            s.input,
        );
        s.focus(cx, s.input);
        s.key(cx, "2 0 2 6 - 0 1 - 0 2");
        record(&s, s.input, &["beforeinput", "change"]);
        s.key(cx, "enter");
        assert_eq!(clicks_of_button(&s), clicks);
        assert_eq!(types(&s), ["change"]);
        assert_eq!(s.fake.take_submits(), Vec::<NodeId>::new());
    }

    /// An `input` of `kind` in a form with the first button of the scene, focused.
    fn control_scene(cx: &mut TestAppContext, kind: &str, button: bool) -> (Scene, NodeId) {
        let s = scene(cx);
        let form = create(&s.cells, "form");
        append(&s.cells, s.parent, form);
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
        if button {
            append(&s.cells, form, s.first);
        }
        s.watch(control);
        s.focus(cx, control);
        (s, control)
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::checkbox("checkbox")]
    #[case::radio("radio")]
    #[case::range("range")]
    fn enter_on_a_control_clicks_the_default_button_and_not_itself(
        cx: &mut TestAppContext,
        kind: &str,
    ) {
        let (s, _) = control_scene(cx, kind, true);
        s.key(cx, "enter", false, false);
        assert_eq!(s.clicks(), [s.first]);
    }

    #[gpui::test]
    fn enter_on_a_checkbox_of_a_form_with_no_submit_button_does_nothing(cx: &mut TestAppContext) {
        let (s, _) = control_scene(cx, "checkbox", false);
        s.key(cx, "enter", false, false);
        assert_eq!(s.clicks(), Vec::<NodeId>::new());
        assert_eq!(s.take_submits(), Vec::<NodeId>::new());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::checkbox("checkbox")]
    #[case::range("range")]
    #[case::color("color")]
    #[case::submit("submit")]
    fn enter_on_a_control_that_takes_no_text_fires_no_beforeinput(
        cx: &mut TestAppContext,
        kind: &str,
    ) {
        let (s, control) = control_scene(cx, kind, false);
        s.forget();
        s.press(cx, "enter");
        assert_eq!(s.types(control, &["beforeinput"]), Vec::<String>::new());
    }
}
