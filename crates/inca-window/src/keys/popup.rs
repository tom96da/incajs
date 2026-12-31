// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The keys of the open popup of a `select`, per platform.

use gpui::{App, Keystroke, Window};
use inca_document::{Close, Closed, EventPayload, MousePayload, platform};
use inca_gpui::modifiers_of;
use inca_node::SelectPopup;

use super::type_ahead::search_option;
use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Handles the key that the open popup takes, and the `keyup` of the key that closed it.
    /// Returns false for a key that the page gets.
    pub(crate) fn popup_takes_key(
        &self,
        keystroke: &Keystroke,
        up: bool,
        repeat: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let popup = self.popup();
        // Only macOS reads the repeat flag, since gpui on X11 reports each repeat as a new press.
        let new_press = !up && !repeat && platform::macos();
        // A `keyup` whose key sent no repeat to a node reaches none either.
        let unseen = self.state.popup_closing_key.with_mut(
            |closing, (pressed, up, open, new_press): (String, bool, bool, bool)| {
                let Some((_, repeated)) = closing.as_mut().filter(|(key, _)| *key == pressed)
                else {
                    return false;
                };
                // The `keyup` of the closing press may never have come.
                if new_press {
                    *closing = None;
                    return false;
                }
                if !up {
                    *repeated |= !open;
                    return false;
                }
                let unseen = !*repeated;
                *closing = None;
                unseen
            },
            (keystroke.key.clone(), up, popup.is_some(), new_press),
        );
        let Some(popup) = popup else {
            return unseen;
        };
        if !up {
            self.popup_key(popup, keystroke, window, cx);
        }
        true
    }

    /// Whether `keystroke` is of the key that closed a popup and is still held. It opens no popup
    /// and submits nothing.
    pub(super) fn holds_closing_key(&self, keystroke: &Keystroke) -> bool {
        self.state.popup_closing_key.with(
            |closing, pressed: String| closing.as_ref().is_some_and(|(key, _)| *key == pressed),
            keystroke.key.clone(),
        )
    }

    fn popup_key(
        &self,
        popup: SelectPopup,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(search) = self.search_text(popup.select, keystroke, cx) {
            let moved = self.cells.document.with_mut(
                |document, (popup, search): (SelectPopup, String)| {
                    search_option(document, popup.select, popup.highlighted, &search, true)
                        .is_some_and(|option| document.highlight(option, true))
                },
                (popup, search),
            );
            if moved {
                window.refresh();
            }
            return;
        }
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
        self.state.popup_closing_key.with_mut(
            |closing, key| *closing = Some((key, false)),
            keystroke.key.clone(),
        );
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

    /// Moves the highlight and the pending option `step` rows of the popup on, to a choosable
    /// option, stopping at the first or the last one.
    fn move_highlight(&self, popup: SelectPopup, step: isize, window: &mut Window) {
        let moved = self.cells.document.with_mut(
            |document, (popup, step): (SelectPopup, isize)| {
                let next = document
                    .option_step(popup.select, popup.highlighted, step)
                    .or_else(|| {
                        let choosable = document.choosable_options(popup.select);
                        let edge = if step > 0 {
                            choosable.last()
                        } else {
                            choosable.first()
                        };
                        edge.copied()
                    });
                next.is_some_and(|next| document.highlight(next, true))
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

    const CLICKED: &[&str] = &["input", "change", "click"];
    const UNCLICKED: &[&str] = &["input", "change"];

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

    #[gpui::test]
    fn a_backward_key_at_the_first_option_makes_it_pending(cx: &mut TestAppContext) {
        let mut s = open_at(cx, 3, 1);
        let row = s.row(0);
        s.move_to(row);

        s.key("up");

        assert_eq!(s.highlighted(), Some(0));
        assert_eq!(s.dispatcher.popup().unwrap().pending, Some(s.options[0]));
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
    #[case::down_over_disabled_rows(0, "pagedown", 19)]
    #[case::up_over_disabled_rows(20, "pageup", 1)]
    fn a_page_key_of_the_popup_counts_a_disabled_row(
        cx: &mut TestAppContext,
        #[case] from: usize,
        #[case] key: &str,
        #[case] want: usize,
    ) {
        let mut s = open_at(cx, 40, from);
        s.set_attribute(s.options[5], "disabled", "");
        s.set_attribute(s.options[6], "disabled", "");

        s.key(key);

        assert_eq!(s.highlighted(), Some(want));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::a_group_heading("optgroup", 2, 18)]
    #[case::an_empty_group("optgroup", 0, 19)]
    #[case::a_separator("hr", 0, 19)]
    fn a_page_key_of_the_popup_counts_each_row(
        cx: &mut TestAppContext,
        #[case] tag: &str,
        #[case] held: usize,
        #[case] want: usize,
    ) {
        let mut s = open_at(cx, 40, 0);
        s.insert_before_option(tag, 5, held);

        s.key("pagedown");

        assert_eq!(s.highlighted(), Some(want));
    }

    #[gpui::test]
    fn a_page_key_of_the_popup_counts_no_hidden_option(cx: &mut TestAppContext) {
        let mut s = open_at(cx, 40, 0);
        s.set_attribute(s.options[5], "hidden", "");

        s.key("pagedown");

        assert_eq!(s.highlighted(), Some(20));
    }

    #[gpui::test]
    fn an_arrow_leaves_a_hidden_highlight_from_its_place(cx: &mut TestAppContext) {
        let mut s = open_at(cx, 40, 10);
        s.set_attribute(s.options[10], "hidden", "");

        s.key("down");

        assert_eq!(s.highlighted(), Some(11));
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
    #[case::enter_after_a_hover(false, &[], Some(3), "enter", 3, CLICKED)]
    #[case::tab_after_a_hover(false, &[], Some(3), "tab", 3, CLICKED)]
    #[case::enter_after_a_key(false, &["down"], None, "enter", 1, UNCLICKED)]
    #[case::tab_after_a_key(false, &["down"], None, "tab", 1, UNCLICKED)]
    #[case::enter_after_a_key_and_a_hover(false, &["down"], Some(3), "enter", 3, CLICKED)]
    #[case::tab_after_a_key_and_a_hover(false, &["down"], Some(3), "tab", 3, CLICKED)]
    #[case::mac_enter_after_a_key(true, &["down"], None, "enter", 1, CLICKED)]
    fn a_choice_by_enter_or_tab_clicks_the_select(
        cx: &mut TestAppContext,
        #[case] macos: bool,
        #[case] moves: &[&str],
        #[case] hovered: Option<usize>,
        #[case] key: &str,
        #[case] want: usize,
        #[case] expected: &[&str],
    ) {
        let _platform = force_macos(macos);
        let mut s = open_at(cx, 4, 0);
        for key in moves {
            s.key(key);
        }
        for index in hovered.iter().copied() {
            let row = s.row(index);
            s.move_to(row);
        }
        s.fake.take();

        s.key(key);

        let mut walks = s.walks();
        walks.retain(|walked| !walked.name.ends_with("move") && !is_boundary(&walked.name));
        let names: Vec<_> = walks.iter().map(|walked| walked.name.as_str()).collect();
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

    #[gpui_cases]
    #[gpui::test]
    #[case::enter(false, "enter", &["keydown", "keypress"])]
    #[case::alt_down(false, "alt-down", &["keydown"])]
    #[case::alt_up(false, "alt-up", &["keydown"])]
    #[case::mac_space(true, "space-> ", &["keydown", "keypress"])]
    fn a_repeat_of_the_closing_key_opens_no_popup(
        cx: &mut TestAppContext,
        #[case] macos: bool,
        #[case] key: &str,
        #[case] events: &[&str],
    ) {
        let _platform = force_macos(macos);
        let mut s = open_at(cx, 3, 0);
        s.send(key, false);
        s.fake.take();

        s.hold(key, macos);

        assert!(!s.is_open());
        assert_eq!(s.only(&["keydown", "keypress"]), events);
    }

    #[gpui::test]
    fn the_keyup_of_a_repeated_closing_key_reaches_the_page(cx: &mut TestAppContext) {
        let mut s = open_at(cx, 3, 0);
        s.send("escape", false);
        s.hold("escape", true);
        s.fake.take();

        s.send("escape", true);

        assert_eq!(s.only(&["keyup"]), ["keyup"]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::released("release")]
    #[case::window_deactivated("deactivate")]
    fn the_closing_key_opens_the_popup_once_it_is_no_longer_held(
        cx: &mut TestAppContext,
        #[case] end: &str,
    ) {
        let _platform = force_macos(false);
        let mut s = open_at(cx, 3, 0);
        s.send("enter", false);
        let dispatcher = s.dispatcher.clone();

        match end {
            "release" => s.send("enter", true),
            _ => s.cx.update(|window, cx| {
                dispatcher.window_activated(false, window, cx);
                dispatcher.window_activated(true, window, cx);
            }),
        }
        s.draw();
        s.send("enter", false);

        assert!(s.is_open());
    }

    #[gpui::test]
    fn a_new_space_without_the_closing_keyup_opens_the_popup_on_macos(cx: &mut TestAppContext) {
        let _platform = force_macos(true);
        let mut s = open_at(cx, 3, 0);
        s.send("space-> ", false);

        s.send("space-> ", false);

        assert!(s.is_open());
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
