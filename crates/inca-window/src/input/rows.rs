// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The keys of a multi-line text control that read its rows.

use crate::dispatch::EventDispatcher;
use gpui::{App, Keystroke, Window};
use inca_document::Motion;
use inca_gpui::Reveal;
use inca_node::NodeId;

impl EventDispatcher {
    /// Runs the key `keystroke` asks of the multi-line control `node` that an `input` does not
    /// have: a line break, the vertical and page moves, the row bounds and the text bounds. Tab
    /// and Enter with Control, Alt or Meta are consumed with no effect. Returns whether the key
    /// was one.
    pub(super) fn rows_key(
        &self,
        node: NodeId,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if !self.is_multiline(node) {
            return false;
        }
        let modifiers = keystroke.modifiers;
        let macos = cfg!(target_os = "macos");
        let plain = !(modifiers.control || modifiers.alt || modifiers.platform);
        let edge = !modifiers.alt
            && if macos {
                modifiers.platform && !modifiers.control
            } else {
                modifiers.control && !modifiers.platform
            };
        let shift = modifiers.shift;
        match keystroke.key.as_str() {
            "enter" if plain => {
                if self.editable(node)
                    && let Some(edit) = self.text_control_state(node).line_break()
                {
                    self.run_edit(node, &edit, None, window, cx);
                }
            }
            "tab" | "enter" if !plain => {}
            key @ ("up" | "down") if plain => {
                let rows = if key == "up" { -1 } else { 1 };
                self.move_across_rows(node, rows, shift, window, cx);
            }
            key @ ("pageup" | "pagedown") if plain => {
                let line_height = self.with_text_layout(node, |layout, ()| layout.line_height, ());
                let rows = page_rows(self.client_height(node), line_height);
                let rows = if key == "pageup" { -rows } else { rows };
                self.move_across_rows(node, rows, shift, window, cx);
                self.state.caret_reveal.set(Some((node, Reveal::Top)));
            }
            "home" if plain => {
                let state = self.text_control_state(node);
                let (caret, upstream) = (state.caret(), state.upstream());
                let start = self.with_text_layout(
                    node,
                    |layout, (caret, upstream)| layout.row_start(caret, upstream),
                    (caret, upstream),
                );
                self.move_caret(node, Motion::RowStart(start), shift, window, cx);
            }
            "end" if plain => {
                let state = self.text_control_state(node);
                let (caret, upstream) = (state.caret(), state.upstream());
                let (at, soft) = self.with_text_layout(
                    node,
                    |layout, (caret, upstream)| layout.row_end(caret, upstream),
                    (caret, upstream),
                );
                let motion = Motion::RowEnd { at, upstream: soft };
                self.move_caret(node, motion, shift, window, cx);
            }
            "home" if edge && !macos => self.move_caret(node, Motion::Start, shift, window, cx),
            "end" if edge && !macos => self.move_caret(node, Motion::End, shift, window, cx),
            "up" if edge && macos => self.move_caret(node, Motion::Start, shift, window, cx),
            "down" if edge && macos => self.move_caret(node, Motion::End, shift, window, cx),
            _ => return false,
        }
        true
    }

    /// Moves the caret of `node` by `motion`, and the selection end with it while `extend` holds.
    fn move_caret(
        &self,
        node: NodeId,
        motion: Motion,
        extend: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.cells.document.with_mut(
            |document, (node, motion, extend)| {
                let macos = cfg!(target_os = "macos");
                document.move_text_control_caret(node, motion, extend, macos);
            },
            (node, motion, extend),
        );
        self.text_changed(node, window, cx);
    }

    /// Moves the caret `rows` rows down at the goal x, to the start or the end of the text past
    /// the first or the last row. The goal holds while the caret stays where this move left it.
    fn move_across_rows(
        &self,
        node: NodeId,
        rows: isize,
        extend: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let state = self.text_control_state(node);
        let (caret, upstream) = (state.caret(), state.upstream());
        let held = self
            .state
            .vertical_goal
            .get()
            .filter(|&(held, at, _)| held == node && at == caret);
        let past = if rows < 0 { 0 } else { state.value().len() };
        let (goal, target) = self.with_text_layout(
            node,
            |layout, (held, caret, upstream, rows): (Option<(_, _, f32)>, _, _, _)| {
                let goal = held.map_or_else(|| layout.point_of(caret, upstream).0, |(_, _, x)| x);
                (goal, layout.vertical(caret, upstream, goal, rows))
            },
            (held, caret, upstream, rows),
        );
        let target = target.unwrap_or(past);
        self.move_caret(node, Motion::To(target), extend, window, cx);
        let moved = self.text_control_state(node).caret();
        self.state.vertical_goal.set(Some((node, moved, goal)));
    }

    /// The height of the client rectangle that the last frame recorded for `node`.
    fn client_height(&self, node: NodeId) -> f32 {
        let layout = self
            .cells
            .window
            .with(super::super::view::WindowState::layout_of, node);
        layout.map_or(0.0, |l| l.client_rect().height)
    }
}

/// The rows of a page: 7/8 of the client height, at least one.
#[allow(clippy::cast_possible_truncation)]
fn page_rows(client_height: f32, line_height: f32) -> isize {
    if line_height <= 0.0 {
        return 1;
    }
    let rows = (0.875 * client_height / line_height)
        .floor()
        .clamp(1.0, 65535.0);
    rows as isize
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::tests::input::{
        InputScene, edited, input_scene, keydown, log, mouse_at, record, row,
    };
    use crate::tests::input::{cancel_beforeinput, set_maxlength, textarea_scene, types};
    use gpui::TestAppContext;
    use inca_test_macros::gpui_cases;
    use rstest::rstest;

    /// A focused `textarea` of `value` with a caret at `caret`.
    fn focused(cx: &mut TestAppContext, value: &str, caret: usize) -> InputScene {
        let s = textarea_scene(cx, value);
        s.focus(cx, s.input);
        s.select(caret, caret);
        s.draw(cx);
        cx.run_until_parked();
        s
    }

    /// A focused `textarea` of `count` rows holding one number per row, `rows` of them visible.
    fn numbered(cx: &mut TestAppContext, count: usize, rows: &str) -> InputScene {
        let text: Vec<String> = (0..count).map(|n| (n % 10).to_string()).collect();
        let s = textarea_scene(cx, &text.join("\n"));
        s.set_valued(cx, "rows", rows);
        s.focus(cx, s.input);
        s.select(0, 0);
        s
    }

    /// The offset of the start of row `n` of a text of one-character rows.
    fn row_start(n: usize) -> usize {
        n * 2
    }

    /// Whether `a` and `b` are the same scroll offset.
    fn same(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::enter("enter")]
    #[case::shift_enter("shift-enter")]
    fn enter_inserts_a_line_break_with_its_events(cx: &mut TestAppContext, keys: &str) {
        let s = focused(cx, "ab", 1);
        record(&s, s.input, &["beforeinput", "input", "change"]);
        s.key(cx, keys);
        let line = |kind, cancelable, value| {
            row(
                kind,
                Some("insertLineBreak"),
                None,
                Some(false),
                cancelable,
                value,
            )
        };
        assert_eq!(
            log(&s),
            [
                line("beforeinput", true, "ab"),
                line("input", false, "a\nb")
            ]
        );
        assert_eq!(edited(&s), ("a\nb".to_owned(), 2..2, false));
    }

    #[gpui::test]
    fn a_canceled_enter_inserts_nothing(cx: &mut TestAppContext) {
        let s = focused(cx, "ab", 1);
        cancel_beforeinput(&s);
        s.key(cx, "enter");
        assert_eq!(s.state().value(), "ab");
    }

    #[gpui::test]
    fn enter_in_a_readonly_textarea_fires_nothing(cx: &mut TestAppContext) {
        let s = focused(cx, "ab", 1);
        s.set_attribute("readonly");
        record(&s, s.input, &["keydown", "beforeinput", "input"]);
        assert!(s.key(cx, "enter"));
        assert_eq!(log(&s), [keydown(false, "ab")]);
    }

    #[gpui::test]
    fn enter_at_maxlength_fires_beforeinput_and_no_input(cx: &mut TestAppContext) {
        let s = focused(cx, "ab", 2);
        set_maxlength(&s, "2");
        record(
            &s,
            s.input,
            &["keydown", "keypress", "beforeinput", "input"],
        );
        assert!(s.key(cx, "enter"));
        let rows = log(&s);
        let kinds: Vec<_> = rows.iter().map(|row| row[0].as_str().unwrap()).collect();
        assert_eq!(kinds, ["keydown", "keypress", "beforeinput"]);
        assert_eq!(rows[0], keydown(false, "ab"));
        assert_eq!(
            rows[1],
            serde_json::json!(["keypress", null, null, false, true, "ab"])
        );
    }

    #[gpui::test]
    fn enter_at_maxlength_keeps_the_value_and_the_caret(cx: &mut TestAppContext) {
        let s = focused(cx, "ab", 2);
        set_maxlength(&s, "2");
        s.key(cx, "enter");
        assert_eq!(edited(&s), ("ab".to_owned(), 2..2, false));
    }

    #[gpui::test]
    fn backspace_at_a_line_start_removes_the_line_break(cx: &mut TestAppContext) {
        let s = focused(cx, "a\nb", 2);
        s.key(cx, "backspace");
        assert_eq!(edited(&s), ("ab".to_owned(), 1..1, false));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::down_to_the_next_row("down", (1, 1), 5..5, false)]
    #[case::up_to_the_row_above("up", (6, 6), 2..2, false)]
    #[case::up_on_the_first_row("up", (2, 2), 0..0, false)]
    #[case::down_on_the_last_row("down", (10, 10), 11..11, false)]
    #[case::forward_selection_down("down", (1, 6), 11..11, false)]
    #[case::backward_selection_up("up", (9, 5), 1..1, false)]
    #[case::shift_down_extends("shift-down", (1, 1), 1..5, false)]
    fn a_vertical_move_goes_from_the_caret(
        cx: &mut TestAppContext,
        keys: &str,
        (anchor, focus): (usize, usize),
        selection: std::ops::Range<usize>,
        reversed: bool,
    ) {
        let s = textarea_scene(cx, "abc\ndefg\nhi");
        s.focus(cx, s.input);
        s.select(anchor, focus);
        s.key(cx, keys);
        assert_eq!(
            edited(&s),
            ("abc\ndefg\nhi".to_owned(), selection, reversed)
        );
    }

    #[gpui::test]
    fn vertical_moves_keep_the_goal_x_through_a_shorter_row(cx: &mut TestAppContext) {
        let s = focused(cx, "abcd\nx\nabcd", 3);
        s.key(cx, "down down");
        assert_eq!(s.state().selection(), 10..10);
    }

    #[gpui::test]
    fn a_press_between_vertical_moves_ends_the_goal_x(cx: &mut TestAppContext) {
        let s = focused(cx, "abcd\nx\nabcd", 3);
        s.key(cx, "down");
        let y = s.layout().y + s.layout().line_height * 1.5;
        s.pointer(
            cx,
            "mousedown",
            s.input,
            crate::tests::input::mouse_at(0.0, y),
        );
        s.key(cx, "down");
        assert_eq!(s.state().selection(), 7..7);
    }

    #[gpui::test]
    fn a_horizontal_round_trip_between_vertical_moves_ends_the_goal_x(cx: &mut TestAppContext) {
        let s = focused(cx, "abcd\nx\nabcd", 3);
        s.key(cx, "down left right down");
        assert_eq!(s.state().selection(), 8..8);
    }

    #[gpui::test]
    fn shift_down_queues_select_before_selectionchange(cx: &mut TestAppContext) {
        let s = focused(cx, "abc\ndefg\nhi", 1);
        record(&s, s.input, &["select", "selectionchange"]);
        s.key(cx, "shift-down");
        assert_eq!(types(&s), ["select", "selectionchange"]);
    }

    #[gpui::test]
    fn shift_up_back_to_the_caret_queues_no_select(cx: &mut TestAppContext) {
        let s = focused(cx, "abc\ndefg\nhi", 1);
        s.key(cx, "shift-down");
        record(&s, s.input, &["select", "selectionchange"]);
        s.key(cx, "shift-up");
        assert_eq!(types(&s), ["selectionchange"]);
    }

    #[gpui::test]
    fn a_plain_down_queues_no_select(cx: &mut TestAppContext) {
        let s = focused(cx, "abc\ndefg\nhi", 1);
        record(&s, s.input, &["select", "selectionchange"]);
        s.key(cx, "down");
        assert_eq!(types(&s), ["selectionchange"]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::home("home", 6, 4..4)]
    #[case::end("end", 6, 8..8)]
    #[case::shift_home("shift-home", 6, 4..6)]
    fn home_and_end_go_to_the_bounds_of_the_row(
        cx: &mut TestAppContext,
        keys: &str,
        caret: usize,
        selection: std::ops::Range<usize>,
    ) {
        let s = focused(cx, "abc\ndefg\nhi", caret);
        s.key(cx, keys);
        assert_eq!(s.state().selection(), selection);
    }

    const SOFT: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";

    #[gpui::test]
    fn end_on_a_soft_row_stops_at_its_end(cx: &mut TestAppContext) {
        let s = focused(cx, SOFT, 1);
        let end = s.layout().rows[0].end;
        s.key(cx, "end");
        assert_eq!(s.state().selection(), end..end);
    }

    #[gpui::test]
    fn home_after_end_on_a_soft_row_goes_to_its_start(cx: &mut TestAppContext) {
        let s = focused(cx, SOFT, 1);
        s.key(cx, "end home");
        assert_eq!(s.state().selection(), 0..0);
    }

    #[gpui::test]
    fn home_at_the_offset_a_press_set_on_the_next_row_stays(cx: &mut TestAppContext) {
        let s = focused(cx, SOFT, 1);
        let end = s.layout().rows[0].end;
        let y = s.layout().y + s.layout().line_height * 1.5;
        s.pointer(cx, "mousedown", s.input, mouse_at(0.0, y));
        s.key(cx, "home");
        assert_eq!(s.state().selection(), end..end);
    }

    /// The key that goes to the `bound` of the text, with the platform's modifier.
    fn bound_key(bound: &str, shift: bool) -> String {
        let (modifier, key) = if cfg!(target_os = "macos") {
            ("cmd", if bound == "start" { "up" } else { "down" })
        } else {
            ("ctrl", if bound == "start" { "home" } else { "end" })
        };
        let shift = if shift { "shift-" } else { "" };
        format!("{modifier}-{shift}{key}")
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::start("start", false, 0..0)]
    #[case::end("end", false, 11..11)]
    #[case::extend("start", true, 0..6)]
    fn the_text_bound_key_goes_to_the_bounds_of_the_text(
        cx: &mut TestAppContext,
        bound: &str,
        shift: bool,
        selection: std::ops::Range<usize>,
    ) {
        let s = focused(cx, "abc\ndefg\nhi", 6);
        s.key(cx, &bound_key(bound, shift));
        assert_eq!(s.state().selection(), selection);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::tab("ctrl-tab")]
    #[case::enter("ctrl-enter")]
    #[case::alt_enter("alt-enter")]
    fn a_tab_or_enter_with_a_modifier_is_consumed_with_no_effect(
        cx: &mut TestAppContext,
        keys: &str,
    ) {
        let s = focused(cx, "ab", 1);
        assert!(s.key(cx, keys));
        assert_eq!(edited(&s), ("ab".to_owned(), 1..1, false));
    }

    #[rstest]
    #[case::box_of_100(100.0, 16.0, 5)]
    #[case::box_of_200(200.0, 16.0, 10)]
    #[case::box_of_480(480.0, 16.0, 26)]
    #[case::box_below_a_row(10.0, 16.0, 1)]
    #[case::no_line_height_yet(100.0, 0.0, 1)]
    fn a_page_is_seven_eighths_of_the_client_height(
        #[case] client_height: f32,
        #[case] line_height: f32,
        #[case] want: isize,
    ) {
        assert_eq!(super::page_rows(client_height, line_height), want);
    }

    #[gpui::test]
    fn page_down_in_three_visible_rows_moves_two_rows(cx: &mut TestAppContext) {
        let s = numbered(cx, 10, "3");
        s.key(cx, "pagedown");
        assert_eq!(s.state().selection(), row_start(2)..row_start(2));
    }

    #[gpui::test]
    fn page_down_past_the_end_goes_to_the_length(cx: &mut TestAppContext) {
        let s = numbered(cx, 10, "3");
        s.key(cx, "pagedown pagedown pagedown pagedown pagedown");
        assert_eq!(s.state().selection(), 19..19);
    }

    #[gpui::test]
    fn page_down_makes_the_row_of_the_caret_the_top_row(cx: &mut TestAppContext) {
        let s = numbered(cx, 30, "12");
        let lh = s.layout().line_height;
        s.cells.window.with(
            |window, (input, lh)| {
                window
                    .scroll_handle(input)
                    .set_offset(gpui::point(gpui::px(0.0), gpui::px(-5.0 * lh)));
            },
            (s.input, lh),
        );
        s.select(row_start(7), row_start(7));
        s.key(cx, "pagedown");
        assert_eq!(s.state().selection(), row_start(17)..row_start(17));
        assert!(same(s.scrolled(), -17.0 * lh));
    }

    #[gpui::test]
    fn page_up_from_the_last_row_at_the_maximum_scroll_moves_two_rows(cx: &mut TestAppContext) {
        let s = numbered(cx, 10, "3");
        s.select(19, 19);
        s.key(cx, "pageup");
        assert_eq!(s.state().selection(), row_start(7) + 1..row_start(7) + 1);
    }

    #[gpui::test]
    fn page_up_from_the_last_row_at_the_maximum_scroll_keeps_the_scroll(cx: &mut TestAppContext) {
        let s = numbered(cx, 10, "3");
        s.select(19, 19);
        s.draw(cx);
        let before = s.scrolled();
        s.key(cx, "pageup");
        assert!(same(s.scrolled(), before));
    }

    #[gpui::test]
    fn page_up_goes_to_the_start_past_the_first_row(cx: &mut TestAppContext) {
        let s = textarea_scene(cx, "0\n1\n2\n3\n4\n5");
        s.focus(cx, s.input);
        s.select(2, 2);
        s.key(cx, "pageup");
        assert_eq!(s.state().selection(), 0..0);
    }

    #[gpui::test]
    fn shift_page_down_extends_with_select_before_selectionchange(cx: &mut TestAppContext) {
        let s = textarea_scene(cx, "abc\ndefg\nhi");
        s.set_valued(cx, "rows", "4");
        s.focus(cx, s.input);
        s.select(1, 1);
        s.draw(cx);
        cx.run_until_parked();
        record(&s, s.input, &["select", "selectionchange"]);
        s.key(cx, "shift-pagedown");
        assert_eq!(s.state().selection(), 1..11);
        assert_eq!(types(&s), ["select", "selectionchange"]);
    }

    #[gpui::test]
    fn an_input_keeps_up_and_down_as_the_text_bounds(cx: &mut TestAppContext) {
        let s = input_scene(cx, "abcd");
        s.focus(cx, s.input);
        s.select(2, 2);
        s.key(cx, "down");
        assert_eq!(s.state().selection(), 4..4);
    }
}
