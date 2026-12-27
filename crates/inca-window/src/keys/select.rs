// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The keys of a closed `select`, per platform, and its type-ahead.

use gpui::{App, Keystroke, Window};
use inca_document::{DocumentState, EventPayload, MousePayload, SelectStep, platform};
use inca_gpui::modifiers_of;
use inca_node::NodeId;
use inca_node::form::{default_button, form_owner, is_actually_disabled, selected_options};

use super::type_ahead::search_option;
use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// The focused node when it is a `select` that is not disabled.
    pub(crate) fn focused_select(&self, window: &Window, cx: &App) -> Option<NodeId> {
        let focused = self.cells.focused_node(window, cx)?;
        self.cells.document.with(
            |document, node| {
                let tree = document.tree();
                let select = tree.get(node).is_some_and(|node| node.is_html("select"));
                (select && !is_actually_disabled(tree, node)).then_some(node)
            },
            focused,
        )
    }

    /// Runs the default action of a key press at the focused closed `select`. Returns whether the
    /// key had one.
    pub(super) fn select_key(
        &self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let Some(select) = self.focused_select(window, cx) else {
            return false;
        };
        if let Some(search) = self.search_text(select, keystroke, cx) {
            let changed = self.cells.document.with_mut(
                |document, (select, search): (NodeId, String)| {
                    let current = selected_options(document.tree(), select).first().copied();
                    search_option(document, select, current, &search, false)
                        .is_some_and(|option| document.choose_option(select, option))
                },
                (select, search),
            );
            if changed {
                window.refresh();
                self.fire_choice(select, window, cx);
            }
            return true;
        }
        let macos = platform::macos();
        let modifiers = keystroke.modifiers;
        let plain = !(modifiers.control || modifiers.alt || modifiers.platform);
        let opening = !modifiers.control && (modifiers.alt || (macos && modifiers.platform));
        let step = match keystroke.key.as_str() {
            "up" | "down" if opening || (plain && macos) => {
                return self.open_popup_by_key(select, keystroke, window);
            }
            "space" if plain => return self.open_popup_by_key(select, keystroke, window),
            "enter" if plain && !macos => {
                return self.open_popup_by_key(select, keystroke, window);
            }
            "enter" if plain => {
                if !self.holds_closing_key(keystroke) {
                    self.click_default_button(select, modifiers, window, cx);
                }
                return true;
            }
            "down" if plain => SelectStep::Next,
            "up" if plain => SelectStep::Previous,
            "right" if plain && !macos => SelectStep::Next,
            "left" if plain && !macos => SelectStep::Previous,
            "home" if plain && !macos => SelectStep::First,
            "end" if plain && !macos => SelectStep::Last,
            "pagedown" if plain && !macos => SelectStep::PageDown,
            "pageup" if plain && !macos => SelectStep::PageUp,
            _ => return false,
        };
        if self.cells.document.with_mut(
            |document, (select, step)| document.step_select(select, step),
            (select, step),
        ) {
            window.refresh();
            self.fire_choice(select, window, cx);
        }
        true
    }

    fn open_popup_by_key(
        &self,
        select: NodeId,
        keystroke: &Keystroke,
        window: &mut Window,
    ) -> bool {
        if !self.holds_closing_key(keystroke)
            && !self.select_out_of_view(select, window)
            && self
                .cells
                .document
                .with_mut(DocumentState::open_popup, select)
        {
            window.refresh();
        }
        true
    }

    /// Clicks the default button of the form of `select`, as Enter does on macOS. A form with no
    /// submit button is not submitted.
    fn click_default_button(
        &self,
        select: NodeId,
        modifiers: gpui::Modifiers,
        window: &mut Window,
        cx: &mut App,
    ) {
        let button = self.cells.document.with(
            |document, select| {
                let tree = document.tree();
                form_owner(tree, select)
                    .and_then(|form| default_button(tree, form))
                    .filter(|&button| !is_actually_disabled(tree, button))
            },
            select,
        );
        if let Some(button) = button {
            let payload =
                EventPayload::Mouse(MousePayload::keyboard_click(modifiers_of(modifiers)));
            self.fire(button, "click", &payload, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::TestAppContext;
    use inca_document::platform::force_macos;
    use inca_document::{EventTargetId, View as _};
    use inca_node::NodeId;
    use inca_test_macros::gpui_cases;

    use crate::test_support::{append, body_of, create};
    use crate::tests::Walked;
    use crate::tests::select::{SelectScene, closed_at, select_scene};

    const SIX: &[&str] = &["a", "b", "c", "d", "e", "f"];
    const CHANGE: &[&str] = &["keydown", "input", "change", "keyup"];
    const NO_CHANGE: &[&str] = &["keydown", "keyup"];

    #[gpui_cases]
    #[gpui::test]
    #[case::down("down", 2, 3, CHANGE)]
    #[case::right("right", 2, 3, CHANGE)]
    #[case::up("up", 2, 1, CHANGE)]
    #[case::left("left", 2, 1, CHANGE)]
    #[case::home("home", 2, 0, CHANGE)]
    #[case::end("end", 2, 5, CHANGE)]
    #[case::page_down("pagedown", 1, 4, CHANGE)]
    #[case::page_down_stops_at_the_last("pagedown", 4, 5, CHANGE)]
    #[case::page_up("pageup", 4, 1, CHANGE)]
    #[case::page_up_stops_at_the_first("pageup", 1, 0, CHANGE)]
    #[case::up_at_the_first("up", 0, 0, NO_CHANGE)]
    #[case::left_at_the_first("left", 0, 0, NO_CHANGE)]
    #[case::home_at_the_first("home", 0, 0, NO_CHANGE)]
    #[case::page_up_at_the_first("pageup", 0, 0, NO_CHANGE)]
    #[case::down_at_the_last("down", 5, 5, NO_CHANGE)]
    #[case::right_at_the_last("right", 5, 5, NO_CHANGE)]
    #[case::end_at_the_last("end", 5, 5, NO_CHANGE)]
    #[case::page_down_at_the_last("pagedown", 5, 5, NO_CHANGE)]
    fn a_key_at_a_closed_select_moves_the_selection(
        cx: &mut TestAppContext,
        #[case] key: &str,
        #[case] from: usize,
        #[case] want: usize,
        #[case] events: &[&str],
    ) {
        let _platform = force_macos(false);
        let mut s = closed_at(cx, SIX, from);

        s.key(key);

        assert_eq!(s.selected(), [want]);
        assert!(!s.is_open());
        assert_eq!(s.names(), events);
    }

    const TWO: &[&str] = &["a", "b"];
    const TEN: &[&str] = &["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];

    #[gpui_cases]
    #[gpui::test]
    #[case::up(SIX, &[], "up", &[], NO_CHANGE)]
    #[case::left(SIX, &[], "left", &[], NO_CHANGE)]
    #[case::page_up(SIX, &[], "pageup", &[], NO_CHANGE)]
    #[case::down(SIX, &[], "down", &[0], CHANGE)]
    #[case::page_down(SIX, &[], "pagedown", &[2], CHANGE)]
    #[case::home(SIX, &[], "home", &[0], CHANGE)]
    #[case::end(SIX, &[], "end", &[5], CHANGE)]
    #[case::down_with_disabled_ends(SIX, &[0, 5], "down", &[1], CHANGE)]
    #[case::page_down_with_disabled_ends(SIX, &[0, 5], "pagedown", &[2], CHANGE)]
    #[case::page_down_in_a_short_list(TWO, &[], "pagedown", &[1], CHANGE)]
    fn a_key_at_a_closed_select_with_no_selection_starts_before_the_list(
        cx: &mut TestAppContext,
        #[case] labels: &[&'static str],
        #[case] disabled: &[usize],
        #[case] key: &str,
        #[case] want: &[usize],
        #[case] events: &[&str],
    ) {
        let _platform = force_macos(false);
        let mut s = closed_at(cx, labels, 0);
        s.cells.document.with_mut(
            |document, select| document.set_selected_index(select, None),
            s.select,
        );
        for &index in disabled {
            s.set_attribute(s.options[index], "disabled", "");
        }

        s.key(key);

        assert_eq!(s.selected(), want);
        assert_eq!(s.names(), events);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::down_counts_a_disabled_one(&[3], "pagedown", 2, 5)]
    #[case::up_counts_a_disabled_one(&[3], "pageup", 5, 2)]
    #[case::up_passes_disabled_ones(&[3, 4], "pageup", 6, 2)]
    #[case::down_goes_on_from_a_disabled_one(&[5], "pagedown", 2, 6)]
    #[case::down_comes_back_from_a_disabled_end(&[5, 6, 7, 8, 9], "pagedown", 2, 4)]
    #[case::up_comes_back_from_a_disabled_end(&[0, 1, 2], "pageup", 5, 3)]
    fn a_page_key_at_a_closed_select_counts_disabled_options(
        cx: &mut TestAppContext,
        #[case] disabled: &[usize],
        #[case] key: &str,
        #[case] from: usize,
        #[case] want: usize,
    ) {
        let _platform = force_macos(false);
        let mut s = closed_at(cx, TEN, from);
        for &index in disabled {
            s.set_attribute(s.options[index], "disabled", "");
        }

        s.key(key);

        assert_eq!(s.selected(), [want]);
    }

    #[gpui::test]
    fn a_page_key_at_a_closed_select_counts_a_hidden_option(cx: &mut TestAppContext) {
        let _platform = force_macos(false);
        let mut s = closed_at(cx, TEN, 2);
        s.set_attribute(s.options[4], "hidden", "");

        s.key("pagedown");

        assert_eq!(s.selected(), [5]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::a_group_heading("optgroup", 4, 2)]
    #[case::a_separator("hr", 3, 0)]
    fn a_page_key_at_a_closed_select_counts_what_is_no_option(
        cx: &mut TestAppContext,
        #[case] tag: &str,
        #[case] at: usize,
        #[case] held: usize,
    ) {
        let _platform = force_macos(false);
        let mut s = closed_at(cx, TEN, 2);
        s.insert_before_option(tag, at, held);

        s.key("pagedown");

        assert_eq!(s.selected(), [4]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::disabled("disabled", "", 2)]
    #[case::not_displayed("style", "display: none", 2)]
    #[case::hidden("hidden", "", 2)]
    #[case::invisible("style", "visibility: hidden", 1)]
    fn a_key_skips_an_option_that_cannot_be_chosen(
        cx: &mut TestAppContext,
        #[case] name: &'static str,
        #[case] value: &'static str,
        #[case] want: usize,
    ) {
        let _platform = force_macos(false);
        let mut s = closed_at(cx, SIX, 0);
        s.set_attribute(s.options[1], name, value);

        s.key("down");

        assert_eq!(s.selected(), [want]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::space(false, "space-> ", &["keydown", "keypress"])]
    #[case::enter(false, "enter", &["keydown", "keypress"])]
    #[case::alt_down(false, "alt-down", &["keydown"])]
    #[case::alt_up(false, "alt-up", &["keydown"])]
    #[case::mac_down(true, "down", &["keydown"])]
    #[case::mac_up(true, "up", &["keydown"])]
    #[case::mac_space(true, "space-> ", &["keydown", "keypress"])]
    #[case::mac_alt_down(true, "alt-down", &["keydown"])]
    #[case::mac_alt_up(true, "alt-up", &["keydown"])]
    #[case::mac_command_down(true, "cmd-down", &["keydown"])]
    #[case::mac_command_up(true, "cmd-up", &["keydown"])]
    fn a_key_opens_the_popup_of_a_closed_select(
        cx: &mut TestAppContext,
        #[case] macos: bool,
        #[case] key: &str,
        #[case] events: &[&str],
    ) {
        let _platform = force_macos(macos);
        let mut s = closed_at(cx, SIX, 2);

        s.key(key);

        assert!(s.is_open());
        assert_eq!(s.selected(), [2]);
        assert_eq!(s.names(), events);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::right("right")]
    #[case::left("left")]
    #[case::home("home")]
    #[case::end("end")]
    #[case::page_down("pagedown")]
    #[case::page_up("pageup")]
    fn a_key_does_nothing_to_a_closed_select_on_macos(cx: &mut TestAppContext, #[case] key: &str) {
        let _platform = force_macos(true);
        let mut s = closed_at(cx, SIX, 2);

        s.key(key);

        assert!(!s.is_open());
        assert_eq!(s.selected(), [2]);
        assert_eq!(s.names(), NO_CHANGE);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::down("keydown", "down")]
    #[case::home("keydown", "home")]
    #[case::space("keydown", "space-> ")]
    #[case::enter("keydown", "enter")]
    #[case::keypress_of_space("keypress", "space-> ")]
    #[case::keypress_of_enter("keypress", "enter")]
    fn a_canceled_key_does_nothing_to_a_closed_select(
        cx: &mut TestAppContext,
        #[case] canceled: &'static str,
        #[case] key: &str,
    ) {
        let _platform = force_macos(false);
        let mut s = closed_at(cx, SIX, 2);
        s.fake.on_walk(move |walked| walked.name == canceled);

        s.key(key);

        assert!(!s.is_open());
        assert_eq!(s.selected(), [2]);
    }

    #[gpui::test]
    fn a_disabled_select_takes_no_key(cx: &mut TestAppContext) {
        let mut s = closed_at(cx, SIX, 2);
        s.set_attribute(s.select, "disabled", "");

        s.key("down");
        s.key("space-> ");

        assert!(!s.is_open());
        assert_eq!(s.selected(), [2]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::off_macos(false, 0)]
    #[case::macos(true, 1)]
    fn enter_at_a_closed_select_in_a_form_submits_on_macos_only(
        cx: &mut TestAppContext,
        #[case] macos: bool,
        #[case] clicks: usize,
    ) {
        let _platform = force_macos(macos);
        let mut s = select_scene(cx, 3);
        let (form, button) = (create(&s.cells, "form"), create(&s.cells, "button"));
        append(&s.cells, body_of(&s.cells), form);
        append(&s.cells, form, s.select);
        append(&s.cells, form, button);
        s.cells.document.with_mut(
            |document, select| document.request_focus(select, false),
            s.select,
        );
        s.draw();
        s.fake.take();

        s.key("enter");

        let clicked = s.fake.take();
        let clicked = clicked.iter().filter(|walked| {
            walked.name == "click" && walked.target == EventTargetId::Node(button)
        });
        assert_eq!(clicked.count(), clicks);
        assert_eq!(s.is_open(), !macos);
    }

    /// A scene on macOS of a `select` in a form with a submit button, whose popup `enter` closed
    /// with no `keyup` yet.
    fn closed_by_a_held_enter(cx: &mut TestAppContext, enter: &str) -> (SelectScene, NodeId) {
        let mut s = select_scene(cx, 3);
        let (form, button) = (create(&s.cells, "form"), create(&s.cells, "button"));
        append(&s.cells, body_of(&s.cells), form);
        append(&s.cells, form, s.select);
        append(&s.cells, form, button);
        // The `select` stays where a press opens it.
        append(&s.cells, body_of(&s.cells), s.other);
        s.draw();
        s.open();
        s.send(enter, false);
        s.fake.take();
        (s, button)
    }

    /// `type@target` of each of `keydown`, `keypress`, `keyup` and `click` since the last call.
    fn keys_and_clicks(s: &SelectScene) -> Vec<String> {
        s.fake
            .take()
            .iter()
            .filter(|walked| {
                ["keydown", "keypress", "keyup", "click"].contains(&walked.name.as_str())
            })
            .map(Walked::label)
            .collect()
    }

    #[gpui::test]
    fn a_held_enter_that_closed_the_popup_submits_nothing_on_macos(cx: &mut TestAppContext) {
        let _platform = force_macos(true);
        let (mut s, _) = closed_by_a_held_enter(cx, "enter");

        s.hold("enter", true);
        s.hold("enter", true);

        let select = s.select;
        let want = ["keydown", "keypress", "keydown", "keypress"];
        assert_eq!(
            keys_and_clicks(&s),
            want.map(|name| format!("{name}@{select}"))
        );
        assert!(!s.is_open());
    }

    #[gpui::test]
    fn a_new_enter_after_the_closing_one_submits_on_macos(cx: &mut TestAppContext) {
        let _platform = force_macos(true);
        let (mut s, button) = closed_by_a_held_enter(cx, "enter");
        s.send("enter", true);
        s.fake.take();

        s.key("enter");

        let click = format!("click@{button}");
        let clicks = keys_and_clicks(&s);
        assert_eq!(clicks.iter().filter(|&label| *label == click).count(), 1);
    }

    #[gpui::test]
    fn a_new_enter_without_the_closing_keyup_submits_on_macos(cx: &mut TestAppContext) {
        let _platform = force_macos(true);
        let (mut s, button) = closed_by_a_held_enter(cx, "cmd-enter");

        s.send("enter", false);

        let click = format!("click@{button}");
        let clicks = keys_and_clicks(&s);
        assert_eq!(clicks.iter().filter(|&label| *label == click).count(), 1);
    }

    /// A scene of a focused closed `select` in a scroll box at the top of the window, scrolled
    /// `scroll` px down, and that box. The `select` is 20px high.
    fn scrolled_select(cx: &mut TestAppContext, scroll: f64) -> (SelectScene, NodeId) {
        let mut s = select_scene(cx, 3);
        let body = body_of(&s.cells);
        let (scroller, tall) = (create(&s.cells, "div"), create(&s.cells, "div"));
        append(&s.cells, body, scroller);
        append(&s.cells, scroller, s.select);
        append(&s.cells, scroller, tall);
        append(&s.cells, body, s.other);
        s.set_attribute(tall, "style", "height: 500px; flex-shrink: 0");
        s.set_attribute(scroller, "style", "height: 40px; overflow: scroll");
        s.cells.document.with_mut(
            |document, select| document.request_focus(select, false),
            s.select,
        );
        s.draw();
        s.cells.window.with_mut_viewing(
            &s.cells.document,
            |window, document, (node, top)| {
                window.scroll_to(document.tree(), node, None, Some(top));
            },
            (scroller, scroll),
        );
        s.cx.update(|window, _| window.refresh());
        s.draw();
        s.fake.take();
        (s, scroller)
    }

    fn scroll_offset(s: &SelectScene, node: NodeId) -> f32 {
        s.cells.window.with(
            |window, node| f32::from(window.scroll_handle(node).offset().y),
            node,
        )
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::space(false, "space-> ", &["keydown", "keypress", "keyup"])]
    #[case::enter(false, "enter", &["keydown", "keypress", "keyup"])]
    #[case::alt_down(false, "alt-down", NO_CHANGE)]
    #[case::mac_down(true, "down", NO_CHANGE)]
    fn a_key_opens_no_popup_of_a_select_out_of_view(
        cx: &mut TestAppContext,
        #[case] macos: bool,
        #[case] key: &str,
        #[case] events: &[&str],
    ) {
        let _platform = force_macos(macos);
        let (mut s, scroller) = scrolled_select(cx, 30.0);

        s.key(key);

        assert!(!s.is_open());
        assert_eq!(s.selected(), [0]);
        assert_eq!(scroll_offset(&s, scroller), -30.0);
        assert_eq!(s.names(), events);
    }

    #[gpui::test]
    fn an_arrow_still_chooses_the_next_option_of_a_select_out_of_view(cx: &mut TestAppContext) {
        let _platform = force_macos(false);
        let (mut s, _) = scrolled_select(cx, 30.0);

        s.key("down");

        assert_eq!(s.selected(), [1]);
        assert_eq!(s.names(), CHANGE);
    }

    #[gpui::test]
    fn a_key_opens_the_popup_of_a_partly_visible_select(cx: &mut TestAppContext) {
        let (mut s, _) = scrolled_select(cx, 10.0);

        s.key("space-> ");

        assert!(s.is_open());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::no_form(false, ("type", "submit"))]
    #[case::no_submit_button(true, ("type", "button"))]
    #[case::a_disabled_default_button(true, ("disabled", ""))]
    fn enter_on_macos_clicks_nothing_without_an_enabled_default_button(
        cx: &mut TestAppContext,
        #[case] in_form: bool,
        #[case] attribute: (&'static str, &'static str),
    ) {
        let _platform = force_macos(true);
        let mut s = select_scene(cx, 3);
        let (form, button) = (create(&s.cells, "form"), create(&s.cells, "button"));
        append(&s.cells, body_of(&s.cells), form);
        let parent = if in_form { form } else { body_of(&s.cells) };
        append(&s.cells, parent, s.select);
        append(&s.cells, parent, button);
        s.set_attribute(button, attribute.0, attribute.1);
        s.cells.document.with_mut(
            |document, select| document.request_focus(select, false),
            s.select,
        );
        s.draw();
        s.fake.take();

        s.key("enter");

        assert!(s.fake.take().iter().all(|walked| walked.name != "click"));
        assert!(!s.is_open());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::a_step("down", 1)]
    #[case::a_search("b->b", 2)]
    fn a_key_at_a_closed_multiple_select_leaves_one_option_selected(
        cx: &mut TestAppContext,
        #[case] key: &str,
        #[case] want: usize,
    ) {
        let _platform = force_macos(false);
        let mut s = closed_at(cx, &["a", "x", "b"], 0);
        s.set_attribute(s.select, "multiple", "");
        s.cells.document.with_mut(
            |document, option| document.set_option_selected(option, true),
            s.options[2],
        );

        s.key(key);

        assert_eq!(s.selected(), [want]);
    }
}
