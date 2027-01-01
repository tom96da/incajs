// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The popup of a `select` as window state: the press that opens it, the choices that fire
//! `input` and `change`, and the hover held while it is open.

use gpui::{App, Bounds, MouseButton, MouseUpEvent, Point, Window};
use inca_document::{Close, Closed, EventPayload, FocusTransition};
use inca_gpui::{click_payload, mouse_at};
use inca_node::{NodeId, SelectPopup};

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// The open popup of a `select`, if any.
    pub(crate) fn popup(&self) -> Option<SelectPopup> {
        self.cells
            .document
            .with(|document, ()| document.tree().popup(), ())
    }

    /// Whether the page sees no hover: a popup is open, or one closed and no frame reported the
    /// hover since.
    pub(crate) fn hover_held(&self) -> bool {
        self.state.hover_held.get() || self.popup().is_some()
    }

    /// Opens the popup of the `select` `target` for an uncanceled primary press, or closes it when
    /// it is open.
    pub(crate) fn open_popup_on_press(
        &self,
        target: NodeId,
        button: u8,
        window: &mut Window,
        cx: &mut App,
    ) {
        if button != 0 {
            return;
        }
        // Opening an open popup again would drop its pending option.
        if self.popup().is_some_and(|popup| popup.select == target) {
            self.close_popup_and_fire(Close::Pending, window, cx);
        } else if self
            .cells
            .document
            .with_mut(inca_document::DocumentState::open_popup, target)
        {
            window.refresh();
        }
    }

    /// Closes the open popup and chooses nothing.
    pub fn dismiss_popup(&self, window: &mut Window, cx: &mut App) {
        self.close_popup_and_fire(Close::Nothing, window, cx);
    }

    /// Closes the open popup, and fires `input` and `change` for the option it chose. Returns what
    /// it chose.
    pub(crate) fn close_popup_and_fire(
        &self,
        choice: Close,
        window: &mut Window,
        cx: &mut App,
    ) -> Closed {
        let Some(popup) = self.popup() else {
            return Closed::Unchanged;
        };
        let closed = self
            .cells
            .document
            .with_mut(inca_document::DocumentState::close_popup, choice);
        window.refresh();
        if closed != Closed::Unchanged {
            self.fire_choice(popup.select, window, cx);
        }
        closed
    }

    /// Closes the popup, once the frame is drawn, when no part of the box of its `select` is
    /// inside the window.
    pub(crate) fn close_popup_out_of_view(&self, window: &mut Window, cx: &mut App) {
        if self.popup().is_none() {
            return;
        }
        let this = self.clone();
        window.defer(cx, move |window, cx| {
            let Some(popup) = this.popup() else {
                return;
            };
            if this.select_out_of_view(popup.select, window) {
                this.close_popup_and_fire(Close::Pending, window, cx);
            }
        });
    }

    /// Whether the box of `select` is wholly outside the window. A `select` with no box is not.
    pub(crate) fn select_out_of_view(&self, select: NodeId, window: &Window) -> bool {
        let view = Bounds::new(Point::default(), window.viewport_size());
        self.cells
            .window
            .with(crate::view::WindowState::layout_of, select)
            .is_some_and(|layout| !layout.bounds.intersects(&view))
    }

    /// Closes the popup of the `select` that `transition` blurs, before its `blur`.
    pub(crate) fn close_popup_of_blurred(
        &self,
        transition: &FocusTransition,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self
            .popup()
            .is_some_and(|popup| transition.blurred() == Some(popup.select))
        {
            self.close_popup_and_fire(Close::Pending, window, cx);
        }
    }

    /// Chooses `option` of `select`, closes its popup, and fires `input` and `change` when the
    /// selection changed.
    pub(crate) fn choose_and_fire(
        &self,
        select: NodeId,
        option: NodeId,
        window: &mut Window,
        cx: &mut App,
    ) {
        let changed = self.cells.document.with_mut(
            |document, (select, option)| {
                // Chosen before the popup closes, so that `:open` still applies to the option.
                let changed = document.choose_popup_option(select, option);
                if document
                    .tree()
                    .popup()
                    .is_some_and(|popup| popup.select == select)
                {
                    document.close_popup(Close::Nothing);
                }
                changed
            },
            (select, option),
        );
        window.refresh();
        if changed {
            self.fire_choice(select, window, cx);
        }
    }

    /// Chooses the option of a row that the primary or the secondary button was released over, then
    /// fires `pointerup`, `mouseup` and `click` at the `select`, each with the primary button. A
    /// button still held stays held, and its release completes no click.
    pub(crate) fn release_on_row(
        &self,
        select: NodeId,
        option: NodeId,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Held buttons are set aside, so that the choice fires as the last release.
        let held = self
            .cells
            .window
            .with_mut(|window, ()| std::mem::take(&mut window.held_buttons), ())
            | self.state.popup_buttons.take();
        self.choose_and_fire(select, option, window, cx);
        let (position, modifiers) = (window.mouse_position(), window.modifiers());
        let payload = EventPayload::Mouse(mouse_at(position, modifiers));
        // The release over the popup has already ended the press, unless a button is still held.
        self.release_button(select, 0, &payload, window, cx);
        let click = click_payload(&MouseUpEvent {
            button: MouseButton::Left,
            position,
            modifiers,
            click_count: 1,
        });
        self.fire(select, "click", &click, window, cx);
        self.cells
            .window
            .with_mut(|window, held| window.held_buttons = held, held);
        let swallowed = self.state.swallowed_buttons.get();
        self.state.swallowed_buttons.set(swallowed | held);
    }

    /// Highlights the row of `option`, which the pointer is over.
    pub(crate) fn highlight_row(&self, option: NodeId, window: &mut Window) {
        if self
            .cells
            .document
            .with_mut(|document, option| document.highlight(option, false), option)
        {
            window.refresh();
        }
    }

    /// Runs at the end of each frame. Holds the hover while a popup is open, and on the first
    /// frame without one queues its release behind the hover reports that the frame's paint queues.
    pub(crate) fn hold_or_release_hover(&self, window: &mut Window, cx: &mut App) {
        if self.popup().is_some() {
            self.state.hover_held.set(true);
        } else if self.state.hover_held.get() {
            let this = self.clone();
            window.defer(cx, move |window, cx| {
                window.defer(cx, move |window, cx| this.release_hover(window, cx));
            });
        }
    }

    /// Reports the node under the pointer with its boundary events, then `pointermove` and
    /// `mousemove` there.
    fn release_hover(&self, window: &mut Window, cx: &mut App) {
        if self.popup().is_some() || !self.state.hover_held.replace(false) {
            return;
        }
        let next = self.deepest_hovered();
        self.report_hover(next, window, cx);
        if let Some(node) = next {
            let mut mouse = mouse_at(window.mouse_position(), window.modifiers());
            mouse.buttons = self.cells.window.with(|window, ()| window.held_buttons, ());
            self.pointer_move(node, &EventPayload::Mouse(mouse), window, cx);
        }
    }

    pub(crate) fn fire_choice(&self, select: NodeId, window: &mut Window, cx: &mut App) {
        self.fire(select, "input", &EventPayload::None, window, cx);
        self.fire(select, "change", &EventPayload::None, window, cx);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use gpui::{MouseButton, TestAppContext};
    use inca_document::platform::force_macos;
    use inca_document::{DocumentState, EventTargetId, View as _};
    use inca_test_macros::gpui_cases;

    use crate::test_support::{add_sheet, append, at, body_of, create, has_state, remove};
    use crate::tests::Walked;
    use crate::tests::select::{SelectScene, select_scene};

    fn labels(s: &SelectScene, names: &[&str]) -> Vec<String> {
        names
            .iter()
            .map(|name| format!("{name}@{}", s.select))
            .collect()
    }

    #[gpui::test]
    fn a_primary_press_opens_the_popup_before_the_release(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.move_to(SelectScene::on_select());
        s.fake.take();

        s.down(SelectScene::on_select(), MouseButton::Left);
        let open = s.is_open();
        let pressed = s.events();
        s.up(SelectScene::on_select(), MouseButton::Left);

        assert!(open);
        assert_eq!(pressed, labels(&s, &["pointerdown", "mousedown", "focus"]));
        assert_eq!(s.events(), labels(&s, &["pointerup", "mouseup", "click"]));
        assert!(s.is_open());
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::canceled_mousedown("mousedown", MouseButton::Left, &["pointerdown", "mousedown"])]
    #[case::canceled_pointerdown("pointerdown", MouseButton::Left, &["pointerdown"])]
    #[case::secondary_button("", MouseButton::Right, &["pointerdown", "mousedown", "contextmenu", "focus"])]
    fn a_press_that_opens_nothing(
        cx: &mut TestAppContext,
        #[case] canceled: &'static str,
        #[case] button: MouseButton,
        #[case] want: &[&str],
    ) {
        let mut s = select_scene(cx, 3);
        s.move_to(SelectScene::on_select());
        s.fake.take();
        s.fake.on_walk(move |walked| walked.name == canceled);

        s.down(SelectScene::on_select(), button);

        assert!(!s.is_open());
        assert_eq!(s.events(), labels(&s, want));
    }

    #[gpui::test]
    fn a_closing_by_the_document_releases_the_held_hover(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.move_to(SelectScene::on_select());
        s.open();
        s.move_to(SelectScene::outside());

        s.set_attribute(s.select, "style", "display: none");

        assert!(has_state(&s.cells, s.other, ":hover"));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::primary(MouseButton::Left)]
    #[case::secondary(MouseButton::Right)]
    fn a_release_on_a_row_chooses_its_option(cx: &mut TestAppContext, #[case] button: MouseButton) {
        let mut s = select_scene(cx, 3);
        s.open();
        let row = s.row(2);
        s.down(row, button);
        let pressed = s.events();

        s.up(row, button);

        assert_eq!(pressed, Vec::<String>::new());
        let walks = s.walks();
        let names: Vec<_> = walks.iter().map(|walked| walked.name.as_str()).collect();
        assert_eq!(
            names[..5],
            ["input", "change", "pointerup", "mouseup", "click"]
        );
        assert!(!names.contains(&"contextmenu") && !names.contains(&"auxclick"));
        let buttons: Vec<_> = walks[2..5]
            .iter()
            .map(|walked| walked.mouse().button)
            .collect();
        assert_eq!(buttons, [0, 0, 0]);
        assert!(!s.is_open());
        assert_eq!(s.selected(), [2]);
        assert!(has_state(&s.cells, s.select, ":user-valid"));
    }

    #[gpui::test]
    fn a_release_on_the_selected_option_fires_no_input_or_change(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.open();
        let row = s.row(0);

        s.up(row, MouseButton::Left);

        let names = s.names();
        assert!(!s.is_open());
        assert_eq!(names[..3], ["pointerup", "mouseup", "click"]);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::an_unselected_row(2)]
    #[case::a_selected_row(1)]
    fn a_release_on_a_multiple_select_leaves_only_that_option_selected(
        cx: &mut TestAppContext,
        #[case] index: usize,
    ) {
        let mut s = select_scene(cx, 3);
        s.set_attribute(s.select, "multiple", "");
        for option in [s.options[0], s.options[1]] {
            s.cells.document.with_mut(
                |document, option| document.set_option_selected(option, true),
                option,
            );
        }
        s.open();
        let row = s.row(index);

        s.up(row, MouseButton::Left);

        assert_eq!(s.selected(), [index]);
        assert_eq!(s.names()[..2], ["input", "change"]);
    }

    #[gpui::test]
    fn the_pointer_over_a_row_highlights_it_silently(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.open();
        let row = s.row(2);

        s.move_to(row);
        s.wheel(row);

        assert_eq!(s.highlighted(), Some(2));
        assert_eq!(s.dispatcher.popup().unwrap().pending, None);
        assert_eq!(s.events(), Vec::<String>::new());
    }

    #[gpui::test]
    fn choosing_a_row_disabled_since_it_was_drawn_chooses_nothing(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.open();
        let (select, option) = (s.select, s.options[2]);
        s.cells.document.with_mut(
            |document, option| document.set_attribute(option, "disabled", "").unwrap(),
            option,
        );
        let dispatcher = s.dispatcher.clone();

        s.cx.update(|window, cx| dispatcher.choose_and_fire(select, option, window, cx));

        assert!(!s.is_open());
        assert_eq!(s.selected(), [0]);
        let events = s.events();
        assert!(
            !events
                .iter()
                .any(|e| e.starts_with("input") || e.starts_with("change"))
        );
    }

    #[gpui::test]
    fn a_release_chooses_an_option_displayed_only_while_open(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        add_sheet(
            &s.cells,
            "option { display: none } select:open option { display: block }",
        );
        s.draw();
        s.open();
        let row = s.row(2);

        s.up(row, MouseButton::Left);

        assert_eq!(s.selected(), [2]);
    }

    #[gpui::test]
    fn choosing_in_another_select_leaves_the_popup_open(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        let body = body_of(&s.cells);
        let (select, option) = (create(&s.cells, "select"), create(&s.cells, "option"));
        append(&s.cells, body, select);
        append(&s.cells, select, option);
        s.draw();
        s.open();
        let dispatcher = s.dispatcher.clone();

        s.cx.update(|window, cx| dispatcher.choose_and_fire(select, option, window, cx));

        assert!(s.is_open());
    }

    /// The events of the hover moving from the `select` to the `div`.
    fn hover_batch(s: &SelectScene) -> Vec<String> {
        let (select, other) = (s.select, s.other);
        ["pointer", "mouse"]
            .iter()
            .flat_map(|kind| {
                [
                    format!("{kind}out@{select}"),
                    format!("{kind}leave@{select}"),
                    format!("{kind}over@{other}"),
                    format!("{kind}enter@{other}"),
                ]
            })
            .chain([format!("pointermove@{other}"), format!("mousemove@{other}")])
            .collect()
    }

    #[gpui::test]
    fn the_hover_is_held_until_the_popup_closes(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.move_to(SelectScene::on_select());
        s.open();
        let row = s.row(1);

        s.move_to(row);
        s.move_to(SelectScene::outside());
        let held = s.events();
        let hovered = has_state(&s.cells, s.select, ":hover");
        s.key("escape");

        assert_eq!(held, Vec::<String>::new());
        assert!(hovered);
        assert_eq!(s.events(), hover_batch(&s));
        assert!(has_state(&s.cells, s.other, ":hover"));
    }

    #[gpui::test]
    fn a_release_on_a_row_moves_the_hover_to_the_node_under_it(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.move_to(SelectScene::on_select());
        s.open();
        let row = s.row(1);
        s.move_to(row);

        s.up(row, MouseButton::Left);

        let hover: Vec<_> = s
            .walks()
            .iter()
            .filter(|walked| {
                walked.name.ends_with("out")
                    || walked.name.ends_with("leave")
                    || walked.name.ends_with("over")
                    || walked.name.ends_with("enter")
                    || walked.name.ends_with("move")
            })
            .map(Walked::label)
            .collect();
        assert_eq!(hover, hover_batch(&s));
    }

    #[gpui::test]
    fn a_popup_closed_with_the_pointer_over_the_select_fires_no_boundary_event(
        cx: &mut TestAppContext,
    ) {
        let mut s = select_scene(cx, 3);
        s.move_to(SelectScene::on_select());
        s.open();

        s.key("escape");

        let select = s.select;
        assert_eq!(
            s.events(),
            [
                format!("pointermove@{select}"),
                format!("mousemove@{select}")
            ]
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::escape("escape", &["input", "change"])]
    #[case::alt_down("alt-down", &["input", "change"])]
    #[case::alt_up("alt-up", &["input", "change"])]
    #[case::press_outside("outside", &["input", "change"])]
    #[case::press_on_the_select("select", &["input", "change"])]
    #[case::blur("blur", &["input", "change", "blur"])]
    #[case::deactivation("deactivate", &["input", "change", "blur"])]
    fn a_closing_by_the_user_chooses_the_option_a_key_moved_to(
        cx: &mut TestAppContext,
        #[case] closing: &str,
        #[case] want: &[&str],
    ) {
        let _platform = force_macos(false);
        let mut s = select_scene(cx, 3);
        s.open();
        s.key("down");
        let row = s.row(2);
        s.move_to(row);
        s.fake.take();

        match closing {
            "outside" => s.down(SelectScene::outside(), MouseButton::Left),
            "select" => s.down(SelectScene::on_select(), MouseButton::Left),
            "blur" => {
                s.cells
                    .document
                    .with_mut(DocumentState::request_blur, s.select);
                s.draw();
            }
            "deactivate" => {
                let dispatcher = s.dispatcher.clone();
                s.cx.update(|window, cx| dispatcher.window_activated(false, window, cx));
                s.draw();
            }
            key => s.key(key),
        }

        let names: Vec<_> = s
            .names()
            .into_iter()
            .filter(|name| ["input", "change", "blur", "click"].contains(&name.as_str()))
            .collect();
        assert!(!s.is_open());
        assert_eq!(s.selected(), [1]);
        assert_eq!(names, want);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::escape("escape")]
    #[case::alt_down("alt-down")]
    fn a_closing_after_a_hover_alone_chooses_nothing(cx: &mut TestAppContext, #[case] key: &str) {
        let _platform = force_macos(false);
        let mut s = select_scene(cx, 3);
        s.open();
        let row = s.row(2);
        s.move_to(row);

        s.key(key);

        assert!(!s.is_open());
        assert_eq!(s.selected(), [0]);
        assert!(
            !s.names()
                .iter()
                .any(|name| name == "input" || name == "change")
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::disabled("div", false, ("disabled", ""), None, &["input", "change", "blur"], 1)]
    #[case::disabled_fieldset("fieldset", true, ("disabled", ""), None, &["input", "change", "blur"], 1)]
    #[case::invisible("div", false, ("style", "visibility: hidden"), None, &["input", "change", "blur"], 1)]
    #[case::inert_parent("div", true, ("inert", ""), None, &["input", "change", "blur"], 1)]
    #[case::not_displayed("div", false, ("style", "display: none"), None, &["blur"], 0)]
    #[case::parent_not_displayed("div", true, ("style", "display: none"), None, &["blur"], 0)]
    #[case::disabled_and_not_displayed("div", false, ("style", "display: none"), Some("disabled"), &["blur"], 0)]
    #[case::inert_and_not_displayed("div", false, ("style", "display: none"), Some("inert"), &["blur"], 0)]
    fn a_closing_by_the_document_chooses_only_while_the_select_is_laid_out(
        cx: &mut TestAppContext,
        #[case] wrapper: &str,
        #[case] on_wrapper: bool,
        #[case] (name, value): (&'static str, &'static str),
        #[case] first: Option<&'static str>,
        #[case] want: &[&str],
        #[case] selected: usize,
    ) {
        let mut s = select_scene(cx, 3);
        let wrapper = create(&s.cells, wrapper);
        let body = body_of(&s.cells);
        append(&s.cells, body, wrapper);
        append(&s.cells, wrapper, s.select);
        append(&s.cells, body, s.other);
        s.draw();
        s.open();
        s.key("down");
        s.fake.take();
        if let Some(first) = first {
            s.cells.document.with_mut(
                |document, (select, first)| document.set_attribute(select, first, "").unwrap(),
                (s.select, first),
            );
        }

        s.set_attribute(if on_wrapper { wrapper } else { s.select }, name, value);

        let names = s.only(&["input", "change", "blur"]);
        assert!(!s.is_open());
        assert_eq!(s.selected(), [selected]);
        assert_eq!(names, want);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::a_key_moved_option(&["down"], None, &["input", "change"], 1)]
    #[case::a_hovered_option(&[], Some(2), &[], 0)]
    fn a_wheel_step_outside_the_popup_closes_it(
        cx: &mut TestAppContext,
        #[case] keys: &[&str],
        #[case] hovered: Option<usize>,
        #[case] want: &[&str],
        #[case] selected: usize,
    ) {
        let mut s = select_scene(cx, 3);
        s.open();
        for key in keys {
            s.key(key);
        }
        for index in hovered.iter().copied() {
            let row = s.row(index);
            s.move_to(row);
        }
        s.fake.take();

        s.wheel(SelectScene::outside());

        let names = s.only(&["input", "change", "wheel", "click", "blur"]);
        assert!(!s.is_open());
        assert_eq!(s.selected(), [selected]);
        assert_eq!(names, want);
        assert!(has_state(&s.cells, s.select, ":focus"));
    }

    #[gpui::test]
    fn a_zero_wheel_delta_leaves_the_popup_open_and_reaches_nothing(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.open();
        s.key("down");
        s.fake.take();
        let reported = ["input", "change", "wheel"];

        s.wheel_by(SelectScene::outside(), 0.0);
        let still = (s.is_open(), s.only(&reported));
        s.wheel(SelectScene::outside());

        assert_eq!(still, (true, Vec::new()));
        assert!(!s.is_open());
        assert_eq!(s.only(&reported), ["input", "change"]);
    }

    #[gpui::test]
    fn the_wheel_step_that_closes_the_popup_scrolls_nothing(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        let tall = create(&s.cells, "div");
        append(&s.cells, s.other, tall);
        s.set_attribute(tall, "style", "height: 500px; flex-shrink: 0");
        s.set_attribute(s.other, "style", "height: 100px; overflow: scroll");
        s.open();
        let offset = |s: &SelectScene| {
            s.cells.window.with(
                |window, node| f32::from(window.scroll_handle(node).offset().y),
                s.other,
            )
        };

        // The step lands on a child of the scroll box, so every target counts.
        let wheels = |s: &SelectScene| {
            let walks = s.fake.take();
            walks.iter().filter(|walked| walked.name == "wheel").count()
        };

        s.wheel(SelectScene::outside());
        let closing = (offset(&s), wheels(&s));
        s.wheel(SelectScene::outside());

        assert_eq!(closing, (0.0, 0));
        assert!(offset(&s) < 0.0);
        assert_eq!(wheels(&s), 1);
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::partly_out("height: 40px; overflow: scroll", 0.0, 10.0, &["scroll"], true)]
    #[case::wholly_out("height: 40px; overflow: scroll", 0.0, 30.0, &["scroll", "input", "change"], false)]
    #[case::clipped_by_a_scroll_box("height: 40px; overflow: scroll; margin-top: 100px", 100.0, 30.0, &["scroll"], true)]
    fn a_scroll_closes_the_popup_once_its_select_left_the_window(
        cx: &mut TestAppContext,
        #[case] style: &'static str,
        #[case] top: f32,
        #[case] scroll: f32,
        #[case] want: &[&str],
        #[case] open: bool,
    ) {
        let mut s = select_scene(cx, 3);
        let (body, scroller, tall) = (
            body_of(&s.cells),
            create(&s.cells, "div"),
            create(&s.cells, "div"),
        );
        append(&s.cells, body, scroller);
        append(&s.cells, scroller, s.select);
        append(&s.cells, scroller, tall);
        append(&s.cells, body, s.other);
        s.set_attribute(tall, "style", "height: 500px; flex-shrink: 0");
        s.set_attribute(scroller, "style", style);
        s.cells.document.with_mut(
            |document, target| {
                document.add_listener(target, "scroll".to_owned(), false, None, None, 1)
            },
            EventTargetId::Node(scroller),
        );
        s.draw();
        let on_select = at(10.0, top + 10.0);
        s.down(on_select, MouseButton::Left);
        s.up(on_select, MouseButton::Left);
        s.key("down");
        s.fake.take();

        s.cells.window.with_mut_viewing(
            &s.cells.document,
            |window, document, (node, top)| {
                window.scroll_to(document.tree(), node, None, Some(top));
            },
            (scroller, f64::from(scroll)),
        );
        s.cx.update(|window, _| window.refresh());
        s.draw();

        let names: Vec<_> = s
            .fake
            .take()
            .into_iter()
            .map(|walked| walked.name)
            .filter(|name| ["scroll", "input", "change", "click", "blur"].contains(&name.as_str()))
            .collect();
        assert_eq!(s.is_open(), open);
        assert_eq!(names, want);
    }

    #[gpui::test]
    fn removing_the_select_closes_the_popup_and_fires_nothing(cx: &mut TestAppContext) {
        let mut s = select_scene(cx, 3);
        s.open();
        s.key("down");
        s.fake.take();

        remove(&s.cells, body_of(&s.cells), s.select);
        let open = s.is_open();
        let selected = s.selected();
        s.draw();
        s.key("down");

        assert!(!open);
        assert_eq!(selected, [0]);
        assert!(!s.fake.take().iter().any(|walked| {
            ["input", "change", "blur", "focusout"].contains(&walked.name.as_str())
        }));
    }
}
