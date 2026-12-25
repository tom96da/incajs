// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The state reads of a text control, its editing keys and the clipboard.

use gpui::{App, ClipboardItem, Keystroke, Window};
use inca_document::{
    EventPayload, InputPayload, InputType, Motion, TextControlState, Unit, platform,
};
use inca_gpui::{Reveal, TextControlLayout, TextInputHandler, modifiers_of};
use inca_node::form::{InputKind, input_kind, is_disabled, is_read_only_control};
use inca_node::{LineBreaks, NodeId, VirtualNode};

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Whether `node` is an HTML `input`.
    pub(crate) fn is_input(&self, node: NodeId) -> bool {
        self.cells.document.with(
            |document, node| {
                let element = document.tree().get(node);
                element.is_some_and(|node| node.is_html("input"))
            },
            node,
        )
    }

    /// Whether `node` is a text control: an HTML `input` or an HTML `textarea`.
    pub(crate) fn is_text_control(&self, node: NodeId) -> bool {
        matches!(self.input_flags(node), Some((Some(_), _, _)))
    }

    /// Whether `node` is a multi-line text control.
    pub(crate) fn is_multiline(&self, node: NodeId) -> bool {
        self.lines_of(node) == LineBreaks::Keep
    }

    /// What `node` does with line breaks, `Strip` for a node that is no text control.
    pub(super) fn lines_of(&self, node: NodeId) -> LineBreaks {
        let lines = self.input_flags(node).and_then(|(lines, ..)| lines);
        lines.unwrap_or(LineBreaks::Strip)
    }

    /// Whether a user types into `node`: a `textarea` or an `input` edited as text.
    pub(crate) fn takes_text(&self, node: NodeId) -> bool {
        self.cells.document.with(
            |document, node| {
                let element = document.tree().get(node);
                element.is_some_and(VirtualNode::takes_text)
            },
            node,
        )
    }

    /// The kind of `node` when it is an HTML `input`.
    pub(crate) fn input_kind_of(&self, node: NodeId) -> Option<InputKind> {
        self.cells.document.with(
            |document, node| {
                let element = document.tree().get(node);
                element.filter(|node| node.is_html("input")).map(input_kind)
            },
            node,
        )
    }

    /// The input handler of the focused node and whether that node takes edits, `None` when the
    /// focus is not on a `textarea` or an `input` edited as text.
    #[must_use]
    pub fn focused_text_handler(
        &self,
        window: &Window,
        cx: &App,
    ) -> Option<(TextInputHandler<Self>, bool)> {
        let node = self.cells.focused_node(window, cx)?;
        if !self.takes_text(node) {
            return None;
        }
        let (Some(_), read_only, _) = self.input_flags(node)? else {
            return None;
        };
        let editable = !read_only;
        Some((
            TextInputHandler::new(self.clone(), node, editable),
            editable,
        ))
    }

    /// Reads `node` once: what it does with line breaks when it is a text control, whether it
    /// takes no edits, and whether it is a disabled control.
    pub(super) fn input_flags(&self, node: NodeId) -> Option<(Option<LineBreaks>, bool, bool)> {
        self.cells.document.with(
            |document, node| {
                let tree = document.tree();
                tree.get(node).map(|element| {
                    (
                        element.text_control(),
                        is_read_only_control(tree, node),
                        is_disabled(tree, node),
                    )
                })
            },
            node,
        )
    }

    /// Whether `node` is a `textarea` or an `input` edited as text that is not disabled, `readonly`
    /// or not.
    pub(super) fn selectable(&self, node: NodeId) -> bool {
        self.takes_text(node) && matches!(self.input_flags(node), Some((Some(_), _, false)))
    }

    /// Whether `node` is a `readonly` `textarea` or `input` edited as text, not disabled and with
    /// no composition.
    pub(super) fn readonly_idle(&self, node: NodeId) -> bool {
        let readonly =
            self.takes_text(node) && matches!(self.input_flags(node), Some((Some(_), true, false)));
        readonly && !self.composing(node)
    }

    /// Whether `node` is a `textarea` or an `input` edited as text that takes edits: neither
    /// `readonly` nor disabled.
    pub(super) fn editable(&self, node: NodeId) -> bool {
        self.takes_text(node) && matches!(self.input_flags(node), Some((Some(_), false, false)))
    }

    /// Whether a value is set into `node` as a whole: [`Self::editable`], or a Range `input`.
    pub(super) fn value_settable(&self, node: NodeId) -> bool {
        let takes_value = self.cells.document.with(
            |document, node| {
                document
                    .tree()
                    .get(node)
                    .is_some_and(VirtualNode::takes_value)
            },
            node,
        );
        takes_value && matches!(self.input_flags(node), Some((Some(_), false, false)))
    }

    /// Whether the text state of `node` has a composition.
    pub(super) fn composing(&self, node: NodeId) -> bool {
        self.cells.document.with(
            |document, node| {
                let state = document.text_control(node);
                state.is_some_and(|state| state.composition().is_some())
            },
            node,
        )
    }

    /// A copy of the text state of `node`, the default state without one.
    pub(crate) fn text_control_state(&self, node: NodeId) -> TextControlState {
        self.cells.document.with(
            |document, node| document.text_control(node).cloned().unwrap_or_default(),
            node,
        )
    }

    /// A copy of where the last frame drew the text of `node`, empty without one.
    pub(crate) fn text_control_layout(&self, node: NodeId) -> TextControlLayout {
        self.with_text_layout(node, |layout, ()| layout.clone(), ())
    }

    /// Calls `read` with the layout the last frame drew the text of `node` in, or with an empty
    /// layout without one, and returns its result.
    pub(super) fn with_text_layout<A: Send + 'static, R: 'static>(
        &self,
        node: NodeId,
        read: fn(&TextControlLayout, A) -> R,
        arg: A,
    ) -> R {
        self.cells.window.with(
            |window, (node, read, arg)| {
                window.text_control_layouts.with(
                    |layouts, (node, read, arg): (NodeId, fn(&TextControlLayout, A) -> R, A)| {
                        match layouts.get(&node) {
                            Some(layout) => read(layout, arg),
                            None => read(&TextControlLayout::default(), arg),
                        }
                    },
                    (node, read, arg),
                )
            },
            (node, read, arg),
        )
    }

    /// The offset and the soft-row end of the stop of `node` nearest to the window point `(x, y)`,
    /// `(0, false)` without a layout.
    pub(super) fn text_control_offset_at(&self, node: NodeId, x: f32, y: f32) -> (usize, bool) {
        self.cells.window.with(
            |window, (node, x, y)| {
                window.text_control_layouts.with(
                    |layouts, (node, x, y)| {
                        let layout = layouts.get(&node);
                        layout.map_or((0, false), |layout| layout.offset_at(x, y))
                    },
                    (node, x, y),
                )
            },
            (node, x, y),
        )
    }

    /// Redraws after an edit or a selection change of `node`, scrolls it to its caret in the next
    /// frame, and tells the platform to ask again where the text is.
    pub(super) fn text_changed(&self, node: NodeId, window: &mut Window, cx: &mut App) {
        self.state.caret_reveal.set(Some((node, Reveal::Nearest)));
        self.state.vertical_goal.set(None);
        window.invalidate_character_coordinates();
        window.refresh();
        self.schedule_selection_events(window, cx);
    }

    /// Whether the focused node is a text control with a composition.
    pub(crate) fn composing_at_focus(&self, window: &Window, cx: &App) -> bool {
        let focused = self.cells.focused_node(window, cx);
        focused.is_some_and(|node| self.composing(node))
    }

    /// Runs the default action of a key press at the focused `textarea` or `input` edited as text.
    /// Returns whether the key was handled. A composition leaves every key to the platform's input
    /// method.
    pub(crate) fn input_key(
        &self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let focused = self.cells.focused_node(window, cx);
        let Some(node) = focused.filter(|&node| self.takes_text(node) && !self.composing(node))
        else {
            return false;
        };
        if self.word_key(node, keystroke, window, cx)
            || self.history_key(node, keystroke, window, cx)
            || self.rows_key(node, keystroke, window, cx)
        {
            return true;
        }
        let modifiers = keystroke.modifiers;
        let plain = !(modifiers.control || modifiers.alt || modifiers.platform);
        let secondary = if platform::macos() {
            modifiers.platform
        } else {
            modifiers.control
        };
        let editable = self.editable(node);
        let key = keystroke.key.as_str();
        match key {
            "left" | "right" | "home" | "end" | "up" | "down" if plain => {
                let motion = match key {
                    "left" => Motion::Back,
                    "right" => Motion::Forward,
                    "home" | "up" => Motion::Start,
                    _ => Motion::End,
                };
                self.cells.document.with_mut(
                    |document, (node, motion, extend)| {
                        document.move_text_control_caret(node, motion, extend);
                    },
                    (node, motion, modifiers.shift),
                );
                self.text_changed(node, window, cx);
            }
            key @ ("backspace" | "delete") if plain => {
                if editable {
                    let edit = self
                        .text_control_state(node)
                        .delete(key == "delete", Unit::Grapheme);
                    self.run_edit(node, &edit, None, window, cx);
                }
            }
            "a" if secondary => {
                self.cells.document.with_mut(
                    |document, node| {
                        document.select_all_text_control(node);
                    },
                    node,
                );
                self.text_changed(node, window, cx);
            }
            "c" if secondary => {
                if !self.is_password(node) {
                    self.copy(node, cx);
                }
            }
            "x" if secondary => {
                if editable && !self.is_password(node) {
                    self.copy(node, cx);
                    if let Some(edit) = self.text_control_state(node).cut() {
                        self.run_edit(node, &edit, None, window, cx);
                    }
                }
            }
            "v" if secondary => {
                if editable {
                    self.paste(node, window, cx);
                }
            }
            "enter" if plain => {
                let kind = self.input_kind_of(node);
                if kind.is_none_or(InputKind::fires_line_break) {
                    let payload = EventPayload::Input(InputPayload {
                        data: None,
                        input_type: InputType::InsertLineBreak,
                        is_composing: false,
                    });
                    if self.fire(node, "beforeinput", &payload, window, cx) {
                        // The canceled Enter is consumed, whatever type a listener left the field.
                        return true;
                    }
                }
                if kind.is_some() {
                    if self.commit_control(node, false) {
                        self.fire_change(node, window, cx);
                    }
                    self.submit_implicitly(node, modifiers_of(modifiers), window, cx);
                    return true;
                }
                return false;
            }
            _ => return false,
        }
        true
    }

    /// Whether `node` is an `input` whose text must not reach the clipboard.
    fn is_password(&self, node: NodeId) -> bool {
        self.input_kind_of(node) == Some(InputKind::Password)
    }

    /// Writes the selected text of `node` to the clipboard. An empty selection leaves it.
    fn copy(&self, node: NodeId, cx: &mut App) {
        let text = self.text_control_state(node).selected_text().to_owned();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Inserts the clipboard text at the caret of `node`, with the line breaks of its kind.
    fn paste(&self, node: NodeId, window: &mut Window, cx: &mut App) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let pasted = self.lines_of(node).pasted(&text);
        let edit = self
            .text_control_state(node)
            .insert(&pasted, InputType::InsertFromPaste);
        if let Some(mut edit) = edit {
            edit.data = Some(text);
            self.run_edit(node, &edit, None, window, cx);
        }
    }

    /// Selects all the text of `node` when it is an `input` edited as text.
    pub(crate) fn select_input(&self, node: NodeId) {
        if self.is_input(node) && self.takes_text(node) {
            self.cells.document.with_mut(
                |document, node| {
                    document.select_all_text_control(node);
                },
                node,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::test_support::append;
    use crate::tests::SVG;
    use crate::tests::input::input_scene;
    use crate::tests::input::{InputScene, forget, mouse_at, replace, set_attributes, walked};
    use gpui::TestAppContext;
    use inca_document::SelectionMode;
    use inca_gpui::{EventSink as _, InputRequest, Row, TextControlLayout};
    use inca_test_macros::gpui_cases;

    #[gpui_cases]
    #[gpui::test]
    #[case::readonly("readonly")]
    #[case::disabled("disabled")]
    fn a_write_to_a_readonly_or_disabled_input_changes_nothing(
        cx: &mut TestAppContext,
        attribute: &str,
    ) {
        let s = input_scene(cx, "abcd");
        s.set_attribute(attribute);
        let before = s.state();
        s.request(cx, replace("x"));
        assert_eq!(s.state(), before);
    }

    #[gpui::test]
    fn a_write_to_an_input_in_a_disabled_fieldset_changes_nothing(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.disable_by_fieldset();
        let before = s.state();
        s.request(cx, replace("x"));
        assert_eq!(s.state(), before);
    }

    #[gpui::test]
    fn tab_into_an_input_selects_its_text(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.focus(cx, s.button);
        s.key(cx, "shift-tab");
        assert_eq!(s.state().selection(), 0..4);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::editable(&[])]
    #[case::readonly(&["readonly"])]
    fn a_select_request_sets_the_selection(cx: &mut TestAppContext, attributes: &[&str]) {
        let s = input_scene(cx, "ab");
        set_attributes(&s, attributes);
        s.request(cx, InputRequest::Select(0..1));
        assert_eq!(s.state().selection(), 0..1);
    }

    #[gpui::test]
    fn the_sink_reports_input_state_for_an_input_node(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        assert!(s.dispatcher.text_control(s.input).is_some());
    }

    #[gpui::test]
    fn the_sink_reports_no_input_state_for_a_div(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        assert!(s.dispatcher.text_control(s.parent).is_none());
    }

    #[gpui::test]
    fn record_text_control_stores_the_layout(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        let layout = TextControlLayout {
            x: 1.0,
            y: 2.0,
            line_height: 3.0,
            scroll: 4.0,
            multiline: false,
            rows: vec![Row {
                start: 0,
                end: 0,
                soft: false,
                stops: vec![(0, 0.0)],
            }],
        };
        s.dispatcher.record_text_control(s.input, layout.clone());
        assert_eq!(s.dispatcher.text_control_layout(s.input), layout);
    }

    #[gpui::test]
    fn an_svg_input_takes_no_edit_request(cx: &mut TestAppContext) {
        let s = input_scene(cx, "");
        let svg_input = s.cells.document.with_mut(
            |document, ()| {
                document
                    .create_element_ns(Some(SVG), None, "input")
                    .unwrap()
            },
            (),
        );
        append(&s.cells, s.parent, svg_input);
        s.cells.document.with_mut(
            |document, svg_input| document.seed_text_control_value(svg_input, ""),
            svg_input,
        );
        forget(&s);
        s.in_window(cx, |scene, window, cx| {
            scene
                .dispatcher
                .input_request(svg_input, replace("x"), window, cx);
        });
        assert_eq!(walked(&s), Vec::<String>::new());
    }

    #[gpui::test]
    fn the_focused_input_has_a_handler_that_takes_edits(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.focus(cx, s.input);
        let found = s.in_window(cx, |s, window, cx| {
            s.dispatcher
                .focused_text_handler(window, cx)
                .map(|(_, editable)| editable)
        });
        assert_eq!(found, Some(true));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::readonly("readonly")]
    #[case::disabled("disabled")]
    fn a_readonly_or_disabled_focused_input_reports_no_edits(
        cx: &mut TestAppContext,
        attribute: &str,
    ) {
        let s = input_scene(cx, "abcd");
        s.focus(cx, s.input);
        s.set_attribute(attribute);
        let found = s.in_window(cx, |s, window, cx| {
            s.dispatcher
                .focused_text_handler(window, cx)
                .map(|(_, editable)| editable)
        });
        assert_eq!(found, Some(false));
    }

    #[gpui::test]
    fn a_focused_node_that_is_no_input_has_no_handler(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.focus(cx, s.button);
        let found = s.in_window(cx, |s, window, cx| {
            s.dispatcher.focused_text_handler(window, cx).is_some()
        });
        assert!(!found);
    }

    const LINES: &str = "0\n1\n2\n3\n4\n5\n6\n7";

    /// Whether the text control of `s` shows its first row.
    fn at_top(s: &crate::tests::input::InputScene) -> bool {
        s.cells.window.with(
            |window, input| window.scroll_handle(input).offset().y,
            s.input,
        ) == gpui::px(0.0)
    }

    #[gpui::test]
    fn focusing_a_textarea_scrolls_to_its_caret(cx: &mut TestAppContext) {
        let s = crate::tests::input::textarea_scene(cx, LINES);
        s.focus(cx, s.input);
        assert!(s.scrolled() < 0.0);
    }

    #[gpui::test]
    fn focusing_a_textarea_by_tab_scrolls_to_its_caret(cx: &mut TestAppContext) {
        let s = crate::tests::input::textarea_scene(cx, LINES);
        s.focus(cx, s.button);
        s.key(cx, "shift-tab");
        assert!(s.scrolled() < 0.0);
    }

    #[gpui::test]
    fn a_key_scrolls_a_textarea_to_its_caret(cx: &mut TestAppContext) {
        let s = crate::tests::input::textarea_scene(cx, LINES);
        s.select(0, 0);
        s.focus(cx, s.input);
        assert!(at_top(&s));
        s.key(cx, "down down down down down");
        assert!(s.scrolled() < 0.0);
    }

    #[gpui::test]
    fn an_edit_scrolls_a_textarea_to_its_caret(cx: &mut TestAppContext) {
        let s = crate::tests::input::textarea_scene(cx, LINES);
        s.select(0, 0);
        s.focus(cx, s.input);
        s.request(cx, replace("\n\n\n\n\n\n\n\n\n"));
        s.draw(cx);
        assert!(s.scrolled() < 0.0);
    }

    #[gpui::test]
    fn a_press_below_the_rows_scrolls_a_textarea_to_its_caret(cx: &mut TestAppContext) {
        let s = crate::tests::input::textarea_scene(cx, LINES);
        s.set_valued(cx, "rows", "3");
        s.focus(cx, s.input);
        s.select(0, 0);
        s.draw(cx);
        let y = s.layout().y + s.layout().line_height * 2.5;
        s.pointer(cx, "mousedown", s.input, mouse_at(0.0, y));
        s.draw(cx);
        assert!(s.scrolled() < 0.0);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::selection(|s: &InputScene| s.select(14, 14))]
    #[case::value(|s: &InputScene| s.write_value("0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10"))]
    #[case::range_text(|s: &InputScene| {
                let all = Some((0, 15));
        let mode = SelectionMode::End;
        s.cells.document.with_mut(|document, (input, all, mode)| document
            .set_text_control_range_text(input, "0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10", all, mode)
            .unwrap(), (s.input, all, mode));
    })]
    fn a_script_write_scrolls_nothing(cx: &mut TestAppContext, write: fn(&InputScene)) {
        let s = crate::tests::input::textarea_scene(cx, LINES);
        s.select(0, 0);
        s.focus(cx, s.input);
        write(&s);
        s.draw(cx);
        assert!(at_top(&s));
    }

    #[gpui::test]
    fn focusing_an_input_does_not_scroll_it(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.focus(cx, s.input);
        assert!(at_top(&s));
    }

    #[gpui::test]
    fn focusing_a_div_sets_no_caret_reveal(cx: &mut TestAppContext) {
        let s = input_scene(cx, "ab");
        s.cells.document.with_mut(
            |document, parent| document.set_attribute(parent, "tabindex", "0").unwrap(),
            s.parent,
        );
        s.focus(cx, s.parent);
        assert_eq!(s.dispatcher.state.caret_reveal.get(), None);
    }

    #[gpui::test]
    fn blur_after_an_edit_fires_change_at_a_textarea(cx: &mut TestAppContext) {
        let s = crate::tests::input::textarea_scene(cx, "");
        crate::tests::input::record(&s, s.input, &["change"]);
        s.focus(cx, s.input);
        s.key(cx, "x");
        s.focus(cx, s.button);
        assert_eq!(crate::tests::input::types(&s), ["change"]);
    }

    /// The selection of the text state of the input, `0..0` without one.
    fn selection_of(s: &InputScene) -> std::ops::Range<usize> {
        s.dispatcher.text_control_state(s.input).selection()
    }

    /// An [`input_scene`] whose input holds `value` and is of `kind`, focused.
    fn focused_control(cx: &mut TestAppContext, kind: &str) -> InputScene {
        let s = input_scene(cx, "ab");
        s.set_valued(cx, "type", kind);
        s.focus(cx, s.input);
        forget(&s);
        s
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::checkbox_backspace("checkbox", "backspace")]
    #[case::checkbox_delete("checkbox", "delete")]
    #[case::checkbox_paste("checkbox", "secondary-v")]
    #[case::checkbox_cut("checkbox", "secondary-x")]
    #[case::submit_backspace("submit", "backspace")]
    #[case::submit_delete("submit", "delete")]
    #[case::submit_paste("submit", "secondary-v")]
    #[case::submit_cut("submit", "secondary-x")]
    #[case::submit_space("submit", "space")]
    fn an_edit_key_at_an_input_that_takes_no_text_edits_nothing(
        cx: &mut TestAppContext,
        kind: &str,
        key: &str,
    ) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("xyz".to_owned()));
        let s = focused_control(cx, kind);
        s.select(0, 2);
        let before = s.dispatcher.text_control_state(s.input);
        s.key(cx, key);
        let edits: Vec<_> = walked(&s)
            .into_iter()
            .filter(|walk| walk.starts_with("beforeinput@") || walk.starts_with("input@"))
            .collect();
        assert_eq!(edits, Vec::<String>::new());
        assert_eq!(s.dispatcher.text_control_state(s.input), before);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::plain(|_: &InputScene| {})]
    #[case::readonly(|s: &InputScene| s.set_attribute("readonly"))]
    fn a_text_request_at_a_submit_input_changes_nothing(
        cx: &mut TestAppContext,
        prepare: fn(&InputScene),
    ) {
        let s = focused_control(cx, "submit");
        prepare(&s);
        let before = s.dispatcher.text_control_state(s.input);
        s.request(cx, replace("x"));
        assert!(!walked(&s).contains(&format!("beforeinput@{}", s.input)));
        assert_eq!(s.dispatcher.text_control_state(s.input), before);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::checkbox("checkbox")]
    #[case::submit("submit")]
    fn a_select_request_at_an_input_that_takes_no_text_selects_nothing(
        cx: &mut TestAppContext,
        kind: &str,
    ) {
        let s = focused_control(cx, kind);
        let before = selection_of(&s);
        s.request(cx, InputRequest::Select(0..1));
        assert_eq!(selection_of(&s), before);
    }

    #[gpui::test]
    fn a_submit_input_has_no_text_handler(cx: &mut TestAppContext) {
        let s = focused_control(cx, "submit");
        let handler = s.in_window(cx, |s, window, cx| {
            s.dispatcher.focused_text_handler(window, cx).is_some()
        });
        assert!(!handler);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::submit("submit")]
    #[case::checkbox("checkbox")]
    #[case::range("range")]
    fn tab_into_an_input_that_takes_no_text_selects_nothing(cx: &mut TestAppContext, kind: &str) {
        let s = input_scene(cx, "abcd");
        s.set_valued(cx, "type", kind);
        s.focus(cx, s.button);
        let before = selection_of(&s);
        s.key(cx, "shift-tab");
        assert_eq!(s.focused(cx), Some(s.input));
        assert_eq!(selection_of(&s), before);
    }

    #[gpui::test]
    fn a_press_on_a_submit_input_places_no_caret(cx: &mut TestAppContext) {
        let s = focused_control(cx, "submit");
        let before = selection_of(&s);
        s.press(cx, 1.0, false);
        s.release(cx, 1.0);
        assert_eq!(selection_of(&s), before);
    }
}
