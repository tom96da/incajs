// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The type-ahead of a `select`: the search text that typed characters build, and the option it
//! matches.

use std::collections::HashSet;

use std::time::{Duration, Instant};

use gpui::{App, Keystroke};
use inca_document::DocumentState;
use inca_node::NodeId;
use inca_node::form::{is_actually_disabled, option_label, options};

use crate::dispatch::EventDispatcher;

/// The pause after which type-ahead starts a new search text.
const SEARCH_GAP: Duration = Duration::from_secs(1);

impl EventDispatcher {
    /// Adds the character that `keystroke` types at `select` to the search text of type-ahead and
    /// returns it. `None` for a key that types none, and for Space with no search text pending.
    pub(super) fn search_text(
        &self,
        select: NodeId,
        keystroke: &Keystroke,
        cx: &App,
    ) -> Option<String> {
        let modifiers = keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return None;
        }
        let typed = if keystroke.key == "space" {
            ' '
        } else {
            let text = keystroke.key_char.as_deref()?;
            text.chars().next().filter(|typed| !typed.is_control())?
        };
        let now = cx.background_executor().now();
        self.state.type_ahead.with_mut(
            |search, (select, typed, now): (NodeId, char, Instant)| {
                let pending = search.take().filter(|(at, _, last)| {
                    *at == select && now.duration_since(*last) < SEARCH_GAP
                });
                if typed == ' ' && pending.is_none() {
                    return None;
                }
                let mut text = pending.map_or_default(|(_, text, _)| text);
                text.push(typed);
                *search = Some((select, text.clone(), now));
                Some(text)
            },
            (select, typed, now),
        )
    }
}

/// The option whose label starts with `search`, ignoring ASCII case and wrapping around. A search
/// of one repeated character matches that character alone and starts after `current`, so it cycles.
/// A longer search starts at `current`, which stays while it still matches. A disabled option never
/// matches, and with `shown_only` neither does one that is not displayed.
pub(super) fn search_option(
    document: &DocumentState,
    select: NodeId,
    current: Option<NodeId>,
    search: &str,
    shown_only: bool,
) -> Option<NodeId> {
    let tree = document.tree();
    let list = options(tree, select);
    let shown: Option<HashSet<NodeId>> =
        shown_only.then(|| document.choosable_options(select).into_iter().collect());
    let search = search.to_ascii_lowercase();
    let first = search.chars().next()?;
    let (needle, skipped) = if search.chars().all(|typed| typed == first) {
        (&search[..first.len_utf8()], 1)
    } else {
        (search.as_str(), 0)
    };
    let start = current
        .and_then(|current| list.iter().position(|&option| option == current))
        .map_or(0, |here| here + skipped);
    list.iter()
        .copied()
        .cycle()
        .skip(start)
        .take(list.len())
        .find(|&option| {
            !is_actually_disabled(tree, option)
                && shown.as_ref().is_none_or(|shown| shown.contains(&option))
                && option_label(tree, option)
                    .to_ascii_lowercase()
                    .starts_with(needle)
        })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::time::Duration;

    use gpui::TestAppContext;
    use inca_node::NodeId;
    use inca_node::form::{options, selected_options};
    use inca_test_macros::gpui_cases;

    use crate::test_support::{append, body_of, create};
    use crate::tests::keys::send_key;
    use crate::tests::select::{SelectScene, closed_at};

    const FRUITS: &[&str] = &["apple", "avocado", "b lue", "banana", "blueberry", "Cherry"];
    const COUNTRIES: &[&str] = &["Albania", "Cambodia", "Cameroon", "Canada", "Denmark"];

    /// Adds a second closed `select` of [`FRUITS`], with the first option selected.
    fn add_select(s: &mut SelectScene) -> NodeId {
        let select = create(&s.cells, "select");
        append(&s.cells, body_of(&s.cells), select);
        for label in FRUITS {
            let option = create(&s.cells, "option");
            append(&s.cells, select, option);
            s.set_attribute(option, "label", label);
        }
        s.fake.take();
        select
    }

    /// The position of the selected option of `select`.
    fn selected_of(s: &SelectScene, select: NodeId) -> Option<usize> {
        s.cells.document.with(
            |document, select| {
                let tree = document.tree();
                let chosen = *selected_options(tree, select).first()?;
                options(tree, select).iter().position(|&id| id == chosen)
            },
            select,
        )
    }

    fn focus(s: &mut SelectScene, node: NodeId) {
        s.cells
            .document
            .with_mut(|document, node| document.request_focus(node, false), node);
        s.draw();
    }

    #[gpui::test]
    fn a_search_typed_at_one_select_does_not_go_on_at_another(cx: &mut TestAppContext) {
        let mut s = closed_at(cx, FRUITS, 0);
        let second = add_select(&mut s);
        s.key("b->b");

        focus(&mut s, second);
        s.key("l->l");

        assert_eq!(selected_of(&s, second), Some(0));
    }

    #[gpui::test]
    fn space_at_another_select_opens_its_popup_despite_a_pending_search(cx: &mut TestAppContext) {
        let mut s = closed_at(cx, FRUITS, 0);
        let second = add_select(&mut s);
        s.key("b->b");

        focus(&mut s, second);
        s.key("space-> ");

        assert_eq!(s.dispatcher.popup().map(|popup| popup.select), Some(second));
    }

    #[gpui::test]
    fn losing_focus_ends_a_pending_search(cx: &mut TestAppContext) {
        let mut s = closed_at(cx, FRUITS, 0);
        let second = add_select(&mut s);
        let first = s.select;
        s.key("b->b");

        focus(&mut s, second);
        focus(&mut s, first);
        s.key("l->l");

        assert_eq!(s.selected(), [2]);
    }

    /// Presses Tab and then `keys`, with no frame between them.
    fn tab_then(s: &mut SelectScene, keys: &[&str]) {
        let dispatcher = s.dispatcher.clone();
        s.cx.update(|window, cx| {
            for key in ["tab"].iter().chain(keys) {
                send_key(&dispatcher, key, false, window, cx);
                send_key(&dispatcher, key, true, window, cx);
            }
        });
        s.draw();
    }

    #[gpui::test]
    fn a_key_before_the_frame_after_tab_starts_a_new_search(cx: &mut TestAppContext) {
        let mut s = closed_at(cx, FRUITS, 0);
        let second = add_select(&mut s);
        s.key("b->b");

        tab_then(&mut s, &["l->l"]);

        assert_eq!(selected_of(&s, second), Some(0));
    }

    #[gpui::test]
    fn a_late_blur_keeps_the_search_of_the_newly_focused_select(cx: &mut TestAppContext) {
        let mut s = closed_at(cx, FRUITS, 0);
        let second = add_select(&mut s);

        tab_then(&mut s, &["b->b"]);
        s.key("l->l");

        assert_eq!(selected_of(&s, second), Some(4));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::keeps_a_match(0, &["c->c", "a->a"], 1)]
    #[case::keeps_a_match_of_three(0, &["c->c", "a->a", "m->m"], 1)]
    #[case::leaves_a_mismatch(0, &["c->c", "a->a", "m->m", "e->e"], 2)]
    #[case::starts_after_the_selected(2, &["c->c", "a->a"], 3)]
    #[case::wraps(2, &["c->c", "a->a", "m->m"], 1)]
    fn a_longer_search_keeps_the_option_while_it_matches(
        cx: &mut TestAppContext,
        #[case] from: usize,
        #[case] keys: &[&str],
        #[case] want: usize,
    ) {
        let mut s = closed_at(cx, COUNTRIES, from);

        type_keys(&mut s, keys);

        assert_eq!(s.selected(), [want]);
    }

    #[gpui::test]
    fn a_kept_search_step_fires_no_input_or_change(cx: &mut TestAppContext) {
        let mut s = closed_at(cx, COUNTRIES, 0);
        s.key("c->c");
        s.fake.take();

        s.key("a->a");

        assert_eq!(s.names(), ["keydown", "keypress", "keyup"]);
    }

    #[gpui::test]
    fn a_longer_search_in_the_popup_keeps_the_highlight(cx: &mut TestAppContext) {
        let mut s = closed_at(cx, COUNTRIES, 0);
        s.key("space-> ");

        type_keys(&mut s, &["c->c", "a->a"]);
        let highlighted = s.highlighted();
        s.key("enter");

        assert_eq!(highlighted, Some(1));
        assert_eq!(s.selected(), [1]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::control("ctrl-b->b")]
    #[case::alt("alt-b->b")]
    #[case::meta("cmd-b->b")]
    fn a_modified_letter_is_no_search(cx: &mut TestAppContext, #[case] key: &str) {
        let mut s = closed_at(cx, FRUITS, 0);

        s.key(key);

        assert_eq!(s.selected(), [0]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::hidden("hidden", "")]
    #[case::not_displayed("style", "display: none")]
    fn typing_in_the_popup_passes_over_an_unlisted_option(
        cx: &mut TestAppContext,
        #[case] name: &'static str,
        #[case] value: &'static str,
    ) {
        let mut s = closed_at(cx, FRUITS, 0);
        s.set_attribute(s.options[2], name, value);
        s.key("space-> ");

        s.key("b->b");

        assert_eq!(s.highlighted(), Some(3));
    }

    /// Presses and releases each of `keys`.
    fn type_keys(s: &mut SelectScene, keys: &[&str]) {
        for key in keys {
            s.key(key);
        }
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::one_letter(&["b->b"], 0, 2)]
    #[case::a_prefix(&["b->b", "l->l"], 950, 4)]
    #[case::a_new_search_after_a_pause(&["b->b", "l->l"], 1000, 2)]
    #[case::a_repeated_letter_cycles(&["a->a", "a->a", "a->a"], 0, 1)]
    #[case::ignoring_case(&["c->c"], 0, 5)]
    fn typing_at_a_closed_select_selects_the_next_match(
        cx: &mut TestAppContext,
        #[case] keys: &[&str],
        #[case] pause: u64,
        #[case] want: usize,
    ) {
        let mut s = closed_at(cx, FRUITS, 0);

        for key in keys {
            s.key(key);
            s.cx.executor().advance_clock(Duration::from_millis(pause));
        }

        assert_eq!(s.selected(), [want]);
        assert!(!s.is_open());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::a_match("b->b", &["keydown", "keypress", "input", "change", "keyup"])]
    #[case::no_match("z->z", &["keydown", "keypress", "keyup"])]
    fn a_typed_letter_fires_input_and_change_for_a_change_only(
        cx: &mut TestAppContext,
        #[case] key: &str,
        #[case] events: &[&str],
    ) {
        let mut s = closed_at(cx, FRUITS, 0);

        s.key(key);

        assert_eq!(s.names(), events);
    }

    #[gpui::test]
    fn a_space_within_a_search_is_part_of_it(cx: &mut TestAppContext) {
        let mut s = closed_at(cx, FRUITS, 0);
        s.key("b->b");
        s.fake.take();

        type_keys(&mut s, &["space-> ", "l->l"]);

        assert!(!s.is_open());
        assert_eq!(s.selected(), [2]);
        assert_eq!(s.names(), ["keydown", "keypress", "keyup"].repeat(2));
    }

    #[gpui::test]
    fn a_space_after_a_pause_opens_the_popup(cx: &mut TestAppContext) {
        let mut s = closed_at(cx, FRUITS, 0);
        s.key("b->b");
        s.cx.executor().advance_clock(Duration::from_secs(1));
        s.fake.take();

        s.key("space-> ");

        assert!(s.is_open());
        assert_eq!(s.names(), ["keydown", "keypress"]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::hidden("hidden", 1)]
    #[case::disabled("disabled", 0)]
    fn typing_passes_over_disabled_options_only(
        cx: &mut TestAppContext,
        #[case] name: &'static str,
        #[case] want: usize,
    ) {
        let mut s = closed_at(cx, FRUITS, 0);
        s.set_attribute(s.options[1], name, "");

        s.key("a->a");

        assert_eq!(s.selected(), [want]);
    }

    #[gpui::test]
    fn typing_in_the_open_popup_moves_the_highlight_until_enter(cx: &mut TestAppContext) {
        let mut s = closed_at(cx, FRUITS, 0);
        s.key("space-> ");
        s.cx.executor().advance_clock(Duration::from_secs(1));
        s.fake.take();

        type_keys(&mut s, &["b->b", "l->l"]);
        let typed = (s.highlighted(), s.selected(), s.names());
        s.key("enter");

        assert_eq!(typed, (Some(4), vec![0], Vec::new()));
        assert_eq!(s.selected(), [4]);
    }
}
