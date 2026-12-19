// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The composition events of a text control.

use crate::dispatch::EventDispatcher;
use gpui::App;
use gpui::Window;
use inca_document::EventPayload;
use inca_node::NodeId;
impl EventDispatcher {
    /// Fires the composition event `event` at `node` with `data`.
    pub(super) fn fire_composition(
        &self,
        node: NodeId,
        event: &str,
        data: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        let payload = EventPayload::Composition {
            data: data.to_owned(),
        };
        self.fire(node, event, &payload, window, cx);
    }

    /// Applies a mark of the platform's text input at `node`: the composition starts or updates
    /// with `text`, and an empty `text` ends it.
    pub(super) fn apply_mark(
        &self,
        node: NodeId,
        range: Option<std::ops::Range<usize>>,
        text: &str,
        selected: Option<std::ops::Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let lines = self.lines_of(node);
        let selected = selected.map(|selected| lines.composed_selection(text, selected));
        let text = lines.composed(text);
        let state = self.text_control_state(node);
        let composing = state.composition().is_some();
        if text.is_empty() && !composing {
            return;
        }
        if !composing {
            let selected_text = state.selected_text().to_owned();
            self.fire_composition(node, "compositionstart", &selected_text, window, cx);
        }
        self.fire_composition(node, "compositionupdate", &text, window, cx);
        let edit = self
            .text_control_state(node)
            .compose(range, &text, selected);
        self.run_edit(node, &edit, None, window, cx);
        if text.is_empty() {
            self.fire_composition(node, "compositionend", "", window, cx);
        }
    }

    /// Ends the composition of `node` and keeps its text. A text past the `maxlength` of an
    /// editable `node` is first committed, which cuts it.
    pub(super) fn apply_unmark(&self, node: NodeId, window: &mut Window, cx: &mut App) {
        let state = self.text_control_state(node);
        let Some(range) = state.composition() else {
            return;
        };
        let composed = state.value()[range].to_owned();
        let max = self
            .cells
            .document
            .with(inca_document::DocumentState::max_length, node);
        let over = max.is_some_and(|max| state.len_utf16() > max as usize);
        if over && self.editable(node) {
            self.fire_composition(node, "compositionupdate", &composed, window, cx);
            if let Some(edit) = self.text_control_state(node).replace(None, &composed) {
                self.run_edit(node, &edit, None, window, cx);
            }
        }
        // A commit ends the composition itself, and then this changes nothing.
        self.cells
            .document
            .with_mut(inca_document::DocumentState::unmark_text_control, node);
        self.text_changed(node, window, cx);
        self.fire_composition(node, "compositionend", &composed, window, cx);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::tests::input::cancel;
    use crate::tests::input::{InputScene, edited, input_scene, log, on_walk, record};
    use crate::tests::input::{mark, replace, row};
    use crate::tests::input::{set_maxlength, types};
    use gpui::TestAppContext;
    use inca_document::EventPayload;
    use inca_gpui::{EventSink as _, InputRequest};
    use inca_test_macros::gpui_cases;
    use serde_json::json;

    /// The value and composition of the input.
    fn edited_text(s: &InputScene) -> (String, Option<std::ops::Range<usize>>) {
        let state = s.state();
        (state.value().to_owned(), state.composition())
    }

    #[gpui::test]
    fn a_composition_text_drops_line_breaks(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        s.request(cx, mark("a\nb"));
        assert_eq!(s.state().value(), "ab");
        assert_eq!(s.state().composition(), Some(0..2));
    }

    #[gpui::test]
    fn a_mark_request_marks_the_text(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.request(cx, mark("k"));
        assert_eq!(s.state().value(), "abk");
        assert_eq!(s.state().composition(), Some(2..3));
    }

    #[gpui::test]
    fn a_replace_while_composing_commits(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.request(cx, mark("k"));
        s.request(cx, replace("か"));
        assert_eq!(s.state().value(), "abか");
        assert_eq!(s.state().composition(), None);
    }

    #[gpui::test]
    fn an_unmark_keeps_the_composed_text(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.request(cx, mark("k"));
        s.request(cx, InputRequest::Unmark);
        assert_eq!(s.state().value(), "abk");
        assert_eq!(s.state().composition(), None);
    }

    #[gpui::test]
    fn an_empty_mark_ends_a_composition(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.request(cx, mark("k"));
        s.request(cx, mark(""));
        assert_eq!(s.state().value(), "ab");
        assert_eq!(s.state().composition(), None);
    }

    #[gpui::test]
    fn an_empty_mark_without_a_composition_changes_nothing(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.select(0, 1);
        let before = s.state();
        s.request(cx, mark(""));
        assert_eq!(s.state(), before);
    }

    #[gpui::test]
    fn a_commit_ends_the_composition(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.request(cx, mark("k"));
        record(
            &s,
            s.input,
            &[
                "compositionupdate",
                "beforeinput",
                "input",
                "compositionend",
            ],
        );
        s.request(cx, replace("か"));
        let edit = |kind, cancelable, value| {
            row(
                kind,
                Some("insertCompositionText"),
                Some("か"),
                Some(true),
                cancelable,
                value,
            )
        };
        assert_eq!(
            log(&s),
            [
                row("compositionupdate", None, Some("か"), None, false, "abk"),
                edit("beforeinput", false, "abk"),
                edit("input", false, "abか"),
                row("compositionend", None, Some("か"), None, false, "abか"),
            ]
        );
    }

    #[gpui::test]
    fn compositionstart_carries_the_selected_text(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        record(&s, s.input, &["compositionstart"]);
        s.select(1, 3);
        s.request(cx, mark("x"));
        assert_eq!(
            log(&s),
            [row(
                "compositionstart",
                None,
                Some("bc"),
                None,
                true,
                "abcd"
            )]
        );
    }

    #[gpui::test]
    fn an_empty_mark_ends_the_composition_with_no_text(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.request(cx, mark("k"));
        record(
            &s,
            s.input,
            &[
                "compositionupdate",
                "beforeinput",
                "input",
                "compositionend",
            ],
        );
        s.request(cx, mark(""));
        assert_eq!(
            log(&s),
            [
                row("compositionupdate", None, Some(""), None, false, "abk"),
                row(
                    "beforeinput",
                    Some("insertCompositionText"),
                    Some(""),
                    Some(true),
                    false,
                    "abk"
                ),
                row(
                    "input",
                    Some("insertCompositionText"),
                    None,
                    Some(true),
                    false,
                    "ab"
                ),
                row("compositionend", None, Some(""), None, false, "ab"),
            ]
        );
    }

    #[gpui::test]
    fn an_unmark_fires_only_compositionend(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.request(cx, mark("k"));
        record(
            &s,
            s.input,
            &[
                "compositionupdate",
                "beforeinput",
                "input",
                "compositionend",
            ],
        );
        s.request(cx, InputRequest::Unmark);
        assert_eq!(
            log(&s),
            [row("compositionend", None, Some("k"), None, false, "abk")]
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::compositionstart("compositionstart")]
    #[case::compositionupdate("compositionupdate")]
    fn canceling_a_composition_start_or_update_keeps_the_mark(
        cx: &mut TestAppContext,
        event: &str,
    ) {
        let s = input_scene(cx, "ab");
        cancel(&s, s.input, event);
        s.request(cx, mark("k"));
        assert_eq!(edited_text(&s), ("abk".to_owned(), Some(2..3)));
    }

    #[gpui::test]
    fn canceling_compositionend_keeps_the_commit(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        cancel(&s, s.input, "compositionend");
        s.request(cx, mark("k"));
        s.request(cx, replace("か"));
        assert_eq!(edited_text(&s), ("abか".to_owned(), None));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::unmark(InputRequest::Unmark)]
    #[case::replace(replace("か"))]
    #[case::mark(mark("c"))]
    #[case::empty_mark(mark(""))]
    fn a_request_to_a_readonly_input_with_a_composition_changes_nothing(
        cx: &mut TestAppContext,
        request: InputRequest,
    ) {
        let s = input_scene(cx, "ab");
        s.request(cx, mark("k"));
        record(
            &s,
            s.input,
            &[
                "compositionstart",
                "compositionupdate",
                "compositionend",
                "beforeinput",
                "input",
            ],
        );
        s.set_attribute("readonly");
        s.request(cx, request);
        assert_eq!(types(&s), Vec::<String>::new());
        assert_eq!(edited_text(&s), ("abk".to_owned(), Some(2..3)));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::own_attribute(false)]
    #[case::disabled_fieldset(true)]
    fn an_unmark_ends_the_composition_of_a_disabled_input(
        cx: &mut TestAppContext,
        by_fieldset: bool,
    ) {
        let s = input_scene(cx, "ab");
        s.request(cx, mark("k"));
        record(&s, s.input, &["compositionend"]);
        if by_fieldset {
            s.disable_by_fieldset();
        } else {
            s.set_attribute("disabled");
        }
        s.request(cx, InputRequest::Unmark);
        assert_eq!(types(&s), ["compositionend"]);
        assert_eq!(edited_text(&s), ("abk".to_owned(), None));
    }

    /// Presses Shift, which fires a `keydown` at the focused input.
    fn press_shift(s: &InputScene, cx: &mut TestAppContext) {
        s.in_window(cx, |scene, window, cx| {
            let shift = gpui::Modifiers {
                shift: true,
                ..gpui::Modifiers::none()
            };
            scene.dispatcher.modifiers_changed(shift, window, cx);
        });
    }

    #[gpui::test]
    fn a_key_event_reports_an_active_composition(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        record(&s, s.input, &["keydown"]);
        s.focus(cx, s.input);
        s.request(cx, mark("k"));
        s.key(cx, "f5");
        assert_eq!(log(&s)[0][3], json!(true));
    }

    #[gpui::test]
    fn a_key_event_reports_no_composition_when_idle(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        record(&s, s.input, &["keydown"]);
        s.focus(cx, s.input);
        s.key(cx, "f5");
        assert_eq!(log(&s)[0][3], json!(false));
    }

    #[gpui::test]
    fn a_modifier_key_event_reports_an_active_composition(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        record(&s, s.input, &["keydown"]);
        s.focus(cx, s.input);
        s.request(cx, mark("k"));
        press_shift(&s, cx);
        assert_eq!(log(&s)[0][3], json!(true));
    }

    #[gpui::test]
    fn a_modifier_key_event_names_the_modifier_as_key_and_printed(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        let keys = std::rc::Rc::new(inca_jsfence::ScopedCell::new(Vec::new()));
        let seen = std::rc::Rc::clone(&keys);
        on_walk(&s, move |walked| {
            if let EventPayload::Key(key) = &walked.payload {
                let row = (walked.name.clone(), key.key.clone(), key.printed.clone());
                seen.with_mut(std::vec::Vec::push, row);
            }
            false
        });
        s.focus(cx, s.input);
        press_shift(&s, cx);
        assert_eq!(
            keys.with(|keys, ()| keys.clone(), ()),
            [("keydown".to_owned(), "Shift".to_owned(), "Shift".to_owned())]
        );
    }

    #[gpui::test]
    fn a_composition_ends_before_change_on_blur(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        record(&s, s.input, &["compositionend", "change", "blur"]);
        s.focus(cx, s.input);
        s.request(cx, mark("k"));
        log(&s);
        s.focus(cx, s.button);
        assert_eq!(types(&s), ["compositionend", "change", "blur"]);
    }

    #[gpui::test]
    fn a_composition_commit_past_maxlength_keeps_the_text_that_fits(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        set_maxlength(&s, "4");
        s.focus(cx, s.input);
        s.select(2, 2);
        s.request(cx, mark("cdef"));
        s.request(cx, replace("cdef"));
        assert_eq!(edited(&s), ("abcd".to_owned(), 4..4, false));
        assert_eq!(s.state().composition(), None);
    }

    #[gpui::test]
    fn a_marked_composition_shows_past_maxlength(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        set_maxlength(&s, "4");
        s.focus(cx, s.input);
        s.select(2, 2);
        s.request(cx, mark("cdef"));
        assert_eq!(s.state().value(), "abcdef");
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::unmark(false)]
    #[case::blur(true)]
    fn ending_a_composition_past_maxlength_commits_the_text_that_fits(
        cx: &mut TestAppContext,
        blur: bool,
    ) {
        let s = input_scene(cx, "ab");
        set_maxlength(&s, "4");
        s.focus(cx, s.input);
        s.select(2, 2);
        s.request(cx, mark("cde"));
        record(
            &s,
            s.input,
            &[
                "compositionupdate",
                "beforeinput",
                "input",
                "compositionend",
            ],
        );
        if blur {
            s.focus(cx, s.button);
        } else {
            s.request(cx, InputRequest::Unmark);
        }
        assert_eq!(
            log(&s),
            [
                row("compositionupdate", None, Some("cde"), None, false, "abcde"),
                row(
                    "beforeinput",
                    Some("insertCompositionText"),
                    Some("cde"),
                    Some(true),
                    false,
                    "abcde"
                ),
                row(
                    "input",
                    Some("insertCompositionText"),
                    Some("cd"),
                    Some(true),
                    false,
                    "abcd"
                ),
                row("compositionend", None, Some("cde"), None, false, "abcd"),
            ]
        );
        assert_eq!(edited_text(&s), ("abcd".to_owned(), None));
    }

    #[gpui::test]
    fn a_commit_with_no_room_removes_the_marked_text(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        set_maxlength(&s, "4");
        s.focus(cx, s.input);
        s.select(4, 4);
        s.request(cx, mark("x"));
        assert_eq!(s.state().value(), "abcdx");
        record(&s, s.input, &["beforeinput", "input"]);
        s.request(cx, replace("x"));
        assert_eq!(
            log(&s),
            [
                row(
                    "beforeinput",
                    Some("insertCompositionText"),
                    Some("x"),
                    Some(true),
                    false,
                    "abcdx"
                ),
                row(
                    "input",
                    Some("insertCompositionText"),
                    Some(""),
                    Some(true),
                    false,
                    "abcd"
                ),
            ]
        );
        s.request(cx, InputRequest::Unmark);
        assert_eq!(edited(&s), ("abcd".to_owned(), 4..4, false));
        log(&s);
        s.key(cx, "secondary-z");
        assert_eq!(
            log(&s),
            [
                row(
                    "beforeinput",
                    Some("historyUndo"),
                    None,
                    Some(false),
                    true,
                    "abcd"
                ),
                row(
                    "input",
                    Some("historyUndo"),
                    None,
                    Some(false),
                    false,
                    "abcd"
                ),
            ]
        );
        assert_eq!(edited(&s), ("abcd".to_owned(), 4..4, false));
    }

    #[gpui::test]
    fn a_composition_text_keeps_line_breaks_in_a_textarea(cx: &mut TestAppContext) {
        let s = crate::tests::input::textarea_scene(cx, "");
        s.request(cx, mark("a\r\nb"));
        assert_eq!(s.state().value(), "a\nb");
        assert_eq!(s.state().composition(), Some(0..3));
    }

    #[gpui::test]
    fn a_composition_selection_follows_the_normalized_line_breaks(cx: &mut TestAppContext) {
        let s = crate::tests::input::textarea_scene(cx, "");
        s.request(
            cx,
            InputRequest::Mark {
                range: None,
                text: "a\r\nb".to_owned(),
                selected: Some(3..3),
            },
        );
        assert_eq!(s.state().value(), "a\nb");
        assert_eq!(s.state().selection(), 2..2);
    }

    #[gpui::test]
    fn an_empty_commit_without_a_composition_fires_nothing(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        record(
            &s,
            s.input,
            &[
                "compositionstart",
                "compositionupdate",
                "beforeinput",
                "input",
                "compositionend",
            ],
        );
        s.request(cx, replace(""));
        assert_eq!(log(&s), Vec::<serde_json::Value>::new());
        assert_eq!(edited_text(&s), ("ab".to_owned(), None));
    }
}
