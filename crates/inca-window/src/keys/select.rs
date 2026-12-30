// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The keys of the popup of a `select`, per platform.

use std::collections::HashMap;

use gpui::{App, Keystroke, Window};
use inca_document::{Close, Closed, EventPayload, MousePayload, platform};
use inca_gpui::modifiers_of;
use inca_node::SelectPopup;
use inca_node::form::options;

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Handles the key that the open popup takes, and the `keyup` of the key that closed it.
    /// Returns false for a key that the page gets.
    pub(crate) fn popup_takes_key(
        &self,
        keystroke: &Keystroke,
        up: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let closing = self.state.popup_closing_key.with_mut(
            |key, pressed: String| {
                let same = key.as_ref() == Some(&pressed);
                if same {
                    *key = None;
                }
                same
            },
            keystroke.key.clone(),
        );
        let Some(popup) = self.popup() else {
            return up && closing;
        };
        if !up {
            self.popup_key(popup, keystroke, window, cx);
        }
        true
    }

    fn popup_key(
        &self,
        popup: SelectPopup,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut App,
    ) {
        let macos = platform::macos();
        let modifiers = keystroke.modifiers;
        let plain = !(modifiers.control || modifiers.alt || modifiers.platform);
        let ends = modifiers.alt || (macos && modifiers.platform);
        let page = self.state.popup_rows.get().saturating_sub(1).max(1);
        let page = isize::try_from(page).unwrap_or(isize::MAX);
        let choice = match keystroke.key.as_str() {
            "up" if ends && macos => return self.move_highlight(popup, isize::MIN, window),
            "down" if ends && macos => return self.move_highlight(popup, isize::MAX, window),
            "up" | "down" if ends => Close::Pending,
            "up" if plain => return self.move_highlight(popup, -1, window),
            "down" if plain => return self.move_highlight(popup, 1, window),
            "left" if plain && !macos => return self.move_highlight(popup, -1, window),
            "right" if plain && !macos => return self.move_highlight(popup, 1, window),
            "home" if plain => return self.move_highlight(popup, isize::MIN, window),
            "end" if plain => return self.move_highlight(popup, isize::MAX, window),
            "pageup" if plain => return self.move_highlight(popup, -page, window),
            "pagedown" if plain => return self.move_highlight(popup, page, window),
            "tab" if macos => return self.move_highlight(popup, isize::MIN, window),
            "tab" | "enter" => Close::Highlighted,
            "space" if macos => Close::Highlighted,
            "escape" if macos => Close::Nothing,
            "escape" => Close::Pending,
            _ => return,
        };
        self.state
            .popup_closing_key
            .with_mut(|closing, key| *closing = Some(key), keystroke.key.clone());
        let closed = self.close_popup_and_fire(choice, window, cx);
        // On macOS each choice of the highlight clicks, a changed one or not.
        let clicks = if macos {
            choice == Close::Highlighted
        } else {
            closed == Closed::ChosenByPointer
        };
        if clicks {
            let payload =
                EventPayload::Mouse(MousePayload::keyboard_click(modifiers_of(modifiers)));
            self.fire(popup.select, "click", &payload, window, cx);
        }
    }

    /// Moves the highlight and the pending option `step` choosable options on, stopping at the
    /// first or the last one.
    fn move_highlight(&self, popup: SelectPopup, step: isize, window: &mut Window) {
        let moved = self.cells.document.with_mut(
            |document, (popup, step): (SelectPopup, isize)| {
                let list = options(document.tree(), popup.select);
                let choosable = document.choosable_options(popup.select);
                let positions: HashMap<_, _> = list.iter().copied().zip(0_usize..).collect();
                let position = |id| positions.get(&id).copied();
                let here = popup.highlighted.and_then(position);
                let count = step.unsigned_abs() - 1;
                let next = if step > 0 {
                    let mut after = choosable
                        .iter()
                        .filter(|&&id| here.is_none_or(|here| position(id) > Some(here)));
                    after.nth(count).or(choosable.last())
                } else {
                    let mut before = choosable
                        .iter()
                        .rev()
                        .filter(|&&id| here.is_none_or(|here| position(id) < Some(here)));
                    before.nth(count).or(choosable.first())
                };
                next.is_some_and(|&next| document.highlight(next, true))
            },
            (popup, step),
        );
        if moved {
            window.refresh();
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::{Modifiers, TestAppContext};
    use inca_document::EventPayload;
    use inca_document::platform::force_macos;
    use inca_gpui::EventSink as _;
    use inca_test_macros::gpui_cases;

    use crate::test_support::has_state;
    use crate::tests::select::{SelectScene, select_scene};

    fn is_boundary(name: &str) -> bool {
        ["out", "leave", "over", "enter"]
            .iter()
            .any(|end| name.ends_with(end))
    }

    /// A scene of `count` options with its popup open and the option at `from` highlighted.
    fn open_at(cx: &mut TestAppContext, count: usize, from: usize) -> SelectScene {
        let mut s = select_scene(cx, count);
        s.cells.document.with_mut(
            |document, (select, from)| document.set_selected_index(select, Some(from)),
            (s.select, from),
        );
        s.open();
        s
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::down(false, &["down"], 3)]
    #[case::right(false, &["right"], 3)]
    #[case::up(false, &["up"], 1)]
    #[case::left(false, &["left"], 1)]
    #[case::home(false, &["home"], 0)]
    #[case::end(false, &["end"], 39)]
    #[case::page_down_stops_at_the_last(false, &["end", "pagedown"], 39)]
    #[case::page_up_stops_at_the_first(false, &["pageup"], 0)]
    #[case::mac_down(true, &["down"], 3)]
    #[case::mac_alt_up(true, &["alt-up"], 0)]
    #[case::mac_alt_down(true, &["alt-down"], 39)]
    #[case::mac_command_down(true, &["cmd-down"], 39)]
    #[case::mac_tab(true, &["tab"], 0)]
    fn a_key_of_the_open_popup_moves_the_highlight(
        cx: &mut TestAppContext,
        #[case] macos: bool,
        #[case] keys: &[&str],
        #[case] want: usize,
    ) {
        let _platform = force_macos(macos);
        let mut s = open_at(cx, 40, 2);

        for key in keys {
            s.key(key);
        }

        assert_eq!(s.highlighted(), Some(want));
        assert_eq!(s.dispatcher.popup().unwrap().pending, Some(s.options[want]));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::right("right")]
    #[case::left("left")]
    fn a_horizontal_arrow_does_nothing_on_macos(cx: &mut TestAppContext, #[case] key: &str) {
        let _platform = force_macos(true);
        let mut s = open_at(cx, 3, 1);

        s.key(key);

        assert_eq!(s.highlighted(), Some(1));
        assert_eq!(s.dispatcher.popup().unwrap().pending, None);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::down_from_the_first(0, &["pagedown"], 19)]
    #[case::down_from_the_twentieth(20, &["pagedown"], 39)]
    #[case::down_twice(10, &["pagedown", "pagedown"], 39)]
    #[case::up_from_the_twentieth(20, &["pageup"], 1)]
    #[case::up_from_the_last(39, &["pageup"], 20)]
    fn a_page_key_moves_by_the_rows_shown_minus_one(
        cx: &mut TestAppContext,
        #[case] from: usize,
        #[case] keys: &[&str],
        #[case] want: usize,
    ) {
        let mut s = open_at(cx, 40, from);

        for key in keys {
            s.key(key);
        }

        assert_eq!(s.highlighted(), Some(want));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::enter(false, "enter", 1)]
    #[case::tab(false, "tab", 1)]
    #[case::escape(false, "escape", 1)]
    #[case::mac_enter(true, "enter", 1)]
    #[case::mac_space(true, "space", 1)]
    #[case::mac_escape(true, "escape", 0)]
    fn a_closing_key_closes_the_popup_with_its_choice(
        cx: &mut TestAppContext,
        #[case] macos: bool,
        #[case] key: &str,
        #[case] selected: usize,
    ) {
        let _platform = force_macos(macos);
        let mut s = open_at(cx, 3, 0);
        s.key("down");

        s.key(key);

        assert!(!s.is_open());
        assert_eq!(s.selected(), [selected]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::enter_after_a_hover(false, false, true, "enter", true)]
    #[case::tab_after_a_hover(false, false, true, "tab", true)]
    #[case::enter_after_a_key(false, true, false, "enter", false)]
    #[case::tab_after_a_key(false, true, false, "tab", false)]
    #[case::enter_after_a_key_and_a_hover(false, true, true, "enter", true)]
    #[case::tab_after_a_key_and_a_hover(false, true, true, "tab", true)]
    #[case::mac_enter_after_a_key(true, true, false, "enter", true)]
    fn a_choice_by_enter_or_tab_clicks_the_select(
        cx: &mut TestAppContext,
        #[case] macos: bool,
        #[case] moved_by_key: bool,
        #[case] hovered: bool,
        #[case] key: &str,
        #[case] clicked: bool,
    ) {
        let _platform = force_macos(macos);
        let mut s = open_at(cx, 4, 0);
        let mut want = 0;
        if moved_by_key {
            s.key("down");
            want = 1;
        }
        if hovered {
            let row = s.row(3);
            s.move_to(row);
            want = 3;
        }
        s.fake.take();

        s.key(key);

        let mut walks = s.walks();
        walks.retain(|walked| !walked.name.ends_with("move") && !is_boundary(&walked.name));
        let names: Vec<_> = walks.iter().map(|walked| walked.name.as_str()).collect();
        let mut expected = vec!["input", "change"];
        expected.extend(clicked.then_some("click"));
        assert_eq!(names, expected);
        assert!(
            walks
                .iter()
                .skip(2)
                .all(|walked| walked.mouse().button == 0)
        );
        assert_eq!(s.selected(), [want]);
        assert!(has_state(&s.cells, s.select, ":focus"));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::space("space")]
    #[case::letter("x")]
    fn a_key_the_popup_has_no_use_for_keeps_it_open(cx: &mut TestAppContext, #[case] key: &str) {
        let _platform = force_macos(false);
        let mut s = open_at(cx, 3, 1);

        s.key(key);

        assert_eq!((s.is_open(), s.highlighted()), (true, Some(1)));
        assert_eq!(s.events(), Vec::<String>::new());
    }

    #[gpui::test]
    fn the_keyup_of_the_closing_key_alone_reaches_no_node(cx: &mut TestAppContext) {
        let mut s = open_at(cx, 3, 0);

        s.key("escape");
        let closing = s.only(&["keydown", "keyup"]);
        s.key("escape");

        assert_eq!(closing, Vec::<String>::new());
        assert_eq!(s.only(&["keydown", "keyup"]), ["keydown", "keyup"]);
    }

    #[gpui::test]
    fn modifier_keys_reach_no_node_while_the_popup_is_open(cx: &mut TestAppContext) {
        let mut s = open_at(cx, 3, 0);
        let shift = Modifiers {
            shift: true,
            ..Modifiers::none()
        };
        let control = Modifiers {
            control: true,
            ..shift
        };
        let dispatcher = s.dispatcher.clone();
        s.cx.update(|window, cx| {
            dispatcher.modifiers_changed(Modifiers::none(), window, cx);
            dispatcher.modifiers_changed(shift, window, cx);
        });
        let open = s.names();
        s.key("escape");
        s.fake.take();

        s.cx.update(|window, cx| dispatcher.modifiers_changed(control, window, cx));

        assert_eq!(open, Vec::<String>::new());
        let walks = s.walks();
        assert_eq!(
            walks
                .iter()
                .map(|walked| walked.name.as_str())
                .collect::<Vec<_>>(),
            ["keydown"]
        );
        assert!(matches!(
            &walks[0].payload,
            EventPayload::Key(key) if key.modifiers.shift() && key.modifiers.control()
        ));
    }
}
