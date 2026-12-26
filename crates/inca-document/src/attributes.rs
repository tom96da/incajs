// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The writes of attributes and the class list, each with the focus re-check and the style warnings
//! it needs.

use inca_node::form::{InputKind, ValueMode, input_kind};
use inca_node::{AttributeValue, ClassListError, NodeId, TreeError};
use inca_style::set_style_text;

use crate::semantics::AriaReferences;
use crate::{DocumentState, TextControlState};

impl DocumentState {
    /// Stores the attribute `name` of `node_id` under the key the node folds it to, and queues the
    /// focus re-check the key needs. The `style` attribute writes its text as style props and
    /// reports the lines it drops, once for each node and line.
    ///
    /// # Errors
    ///
    /// [`TreeError::NodeNotFound`] when `node_id` names no node.
    pub fn set_attribute(
        &mut self,
        node_id: NodeId,
        name: &str,
        value: impl Into<AttributeValue>,
    ) -> Result<(), TreeError> {
        let before = self.before_write(node_id, name);
        let key = store_attribute(self, node_id, name, value.into())?;
        self.mark_attribute_dirty(node_id, &key);
        self.run_attribute_steps(node_id, &key, before);
        Ok(())
    }

    /// Removes the attribute `name` of `node_id`, folded as [`Self::set_attribute`] folds it, and
    /// queues the focus re-check the key needs.
    ///
    /// # Errors
    ///
    /// [`TreeError::NodeNotFound`] when `node_id` names no node.
    pub fn remove_attribute(&mut self, node_id: NodeId, name: &str) -> Result<(), TreeError> {
        let key = self
            .tree
            .get(node_id)
            .ok_or(TreeError::NodeNotFound(node_id))?
            .attribute_key(name)
            .into_owned();
        let before = self.before_write(node_id, &key);
        self.tree.remove_attribute(node_id, &key)?;
        self.mark_attribute_dirty(node_id, &key);
        self.run_attribute_steps(node_id, &key, before);
        Ok(())
    }

    /// Keeps `ids` as the elements the ARIA attribute `attribute` of `node_id` refers to, or
    /// removes the attribute for `None`, and queues the focus re-check of that write. See
    /// [`AriaReferences::set_aria_elements`].
    ///
    /// # Errors
    ///
    /// [`TreeError::NodeNotFound`] when `node_id` names no node.
    pub fn set_aria_elements(
        &mut self,
        node_id: NodeId,
        attribute: &str,
        ids: Option<Vec<NodeId>>,
    ) -> Result<(), TreeError> {
        self.tree.set_aria_elements(node_id, attribute, ids)?;
        self.mark_attribute_dirty(node_id, attribute);
        Ok(())
    }

    /// Adds each of `tokens` that the class list of `node_id` lacks.
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::add_classes`](inca_node::VirtualTree::add_classes).
    pub fn add_classes(&mut self, node_id: NodeId, tokens: &[&str]) -> Result<(), ClassListError> {
        self.tree.add_classes(node_id, tokens)?;
        self.mark_attribute_dirty(node_id, "class");
        Ok(())
    }

    /// Removes each of `tokens` from the class list of `node_id`.
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::remove_classes`](inca_node::VirtualTree::remove_classes).
    pub fn remove_classes(
        &mut self,
        node_id: NodeId,
        tokens: &[&str],
    ) -> Result<(), ClassListError> {
        self.tree.remove_classes(node_id, tokens)?;
        self.mark_attribute_dirty(node_id, "class");
        Ok(())
    }

    /// Toggles `token` in the class list of `node_id`, or adds it for `force` true and removes it
    /// for `force` false. Returns whether the list holds the token after the call.
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::toggle_class`](inca_node::VirtualTree::toggle_class).
    pub fn toggle_class(
        &mut self,
        node_id: NodeId,
        token: &str,
        force: Option<bool>,
    ) -> Result<bool, ClassListError> {
        let present = self.tree.toggle_class(node_id, token, force)?;
        self.mark_attribute_dirty(node_id, "class");
        Ok(present)
    }

    /// Replaces `token` with `new_token` in the class list of `node_id`. Returns whether the list
    /// held `token`.
    ///
    /// # Errors
    ///
    /// The error of [`VirtualTree::replace_class`](inca_node::VirtualTree::replace_class).
    pub fn replace_class(
        &mut self,
        node_id: NodeId,
        token: &str,
        new_token: &str,
    ) -> Result<bool, ClassListError> {
        let replaced = self.tree.replace_class(node_id, token, new_token)?;
        self.mark_attribute_dirty(node_id, "class");
        Ok(replaced)
    }
}

/// What the steps of an attribute write of an `input` compare with, read before the tree changes.
struct Before {
    kind: InputKind,
    multiple: bool,
    /// The value a script read, for a write of `type` only.
    value: Option<String>,
}

impl DocumentState {
    /// What the sanitization of the value of `node_id` depends on among its attributes: the state
    /// of its `type` and whether it has `multiple`.
    fn sanitizing_state(&self, node_id: NodeId) -> Option<(InputKind, bool)> {
        let node = self
            .tree
            .get(node_id)
            .filter(|node| node.is_html("input"))?;
        Some((input_kind(node), node.attributes().contains_key("multiple")))
    }

    fn before_write(&self, node_id: NodeId, name: &str) -> Option<Before> {
        let (kind, multiple) = self.sanitizing_state(node_id)?;
        let is_type = self
            .tree
            .get(node_id)
            .is_some_and(|node| node.attribute_key(name) == "type");
        let value = is_type.then(|| self.text_control_value(node_id));
        Some(Before {
            kind,
            multiple,
            value,
        })
    }

    /// The steps of an `input` that follow the write of `key`: the value takes a new `value`
    /// attribute, a new `type` state moves it between the value modes, and a change of what the
    /// sanitization reads sanitizes it again.
    fn run_attribute_steps(&mut self, node_id: NodeId, key: &str, before: Option<Before>) {
        let Some(before) = before else {
            return;
        };
        let Some((now, multiple)) = self.sanitizing_state(node_id) else {
            return;
        };
        if key == "value" {
            self.apply_default_value(node_id);
        }
        let kind_changed = key == "type" && now != before.kind;
        if kind_changed {
            self.change_value_mode(node_id, before.kind, now, before.value);
        }
        let multiple_changed =
            key == "multiple" && now == InputKind::Email && multiple != before.multiple;
        let range_changed =
            ["min", "max", "step", "value"].contains(&key) && now == InputKind::Range;
        if kind_changed || multiple_changed || range_changed {
            self.resanitize_text_control(node_id);
        }
        // After the sanitization, which puts the caret of a changed text at its end.
        if kind_changed && !before.kind.selection_applies() && now.selection_applies() {
            self.edit_text_control(node_id, |state| state.select(0, 0));
        }
    }

    /// Moves the value of the `input` `node_id` for a change of its `type` from `from` to `to`.
    /// `value` is what a script read before the change.
    fn change_value_mode(
        &mut self,
        node_id: NodeId,
        from: InputKind,
        to: InputKind,
        value: Option<String>,
    ) {
        use ValueMode::{Default, DefaultOn, Filename, Value};

        match (from.value_mode(), to.value_mode()) {
            (Value, Default | DefaultOn) => {
                if let Some(value) = value.filter(|value| !value.is_empty()) {
                    // The node is in the tree, so the write cannot fail.
                    let _ = self.set_attribute(node_id, "value", value);
                }
                self.edit_text_control(node_id, TextControlState::clear_dirty);
                self.apply_default_value(node_id);
            }
            (Default | DefaultOn | Filename, Value) => {
                self.edit_text_control(node_id, TextControlState::clear_dirty);
                self.apply_default_value(node_id);
            }
            (Value | Default | DefaultOn, Filename) => {
                self.edit_text_control(node_id, TextControlState::clear_dirty);
                self.set_clean_value(node_id, "");
            }
            _ => {}
        }
    }
}

/// Stores the attribute `name` of the node `node_id`. The `style` attribute writes its text as
/// style props and reports the lines it drops. Returns the folded key the attribute has on the
/// node.
///
/// # Errors
///
/// [`TreeError::NodeNotFound`] when `node_id` names no node.
fn store_attribute(
    state: &mut DocumentState,
    node_id: NodeId,
    name: &str,
    value: AttributeValue,
) -> Result<String, TreeError> {
    let key = state
        .tree
        .get(node_id)
        .ok_or(TreeError::NodeNotFound(node_id))?
        .attribute_key(name)
        .into_owned();
    if key == "style" {
        for line in set_style_text(&mut state.tree, node_id, &value.text())? {
            state.warn_style(node_id, &line);
        }
    } else {
        state.tree.set_attribute(node_id, key.clone(), value)?;
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use inca_node::VirtualTree;
    use inca_node::form::{is_placeholder_shown, is_valid};
    use rstest::rstest;

    use super::*;
    use crate::Direction;
    use crate::tests::{Shown, type_into};

    /// A document over a tree of one `div`, whose style warnings go to the returned list.
    // State of one test.
    #[allow(clippy::disallowed_types)]
    fn state_with_div() -> (
        DocumentState,
        NodeId,
        std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    ) {
        let mut tree = VirtualTree::new();
        let id = tree.create_node("div").unwrap();
        let mut state = DocumentState::from_tree(tree);
        let lines = state.record_warnings();
        (state, id, lines)
    }

    #[test]
    fn a_plain_attribute_is_stored_under_its_folded_key() {
        let (mut state, id, _) = state_with_div();

        state.set_attribute(id, "TabIndex", "0").unwrap();

        assert_eq!(
            state.tree().get(id).unwrap().attributes().get("tabindex"),
            Some(&"0".into())
        );
    }

    #[test]
    fn a_style_attribute_warns_once_per_line() {
        let (mut state, id, lines) = state_with_div();

        for _ in 0..2 {
            state
                .set_attribute(id, "style", "bogus: 1; width: 2px")
                .unwrap();
        }

        assert_eq!(
            state.tree().get(id).unwrap().style_props().get("width"),
            Some(&"2px".into())
        );
        assert_eq!(lines.borrow().len(), 1, "{:?}", lines.borrow());
    }

    #[test]
    fn a_missing_node_is_an_error() {
        let (mut state, _, lines) = state_with_div();

        let result = state.set_attribute(999, "style", "bogus: 1");

        assert_eq!(result, Err(TreeError::NodeNotFound(999)));
        assert!(lines.borrow().is_empty());
    }

    /// A document with one `input` that got `attributes` in order.
    fn input_with(attributes: &[(&str, &str)]) -> (DocumentState, NodeId) {
        let mut tree = crate::new_document_tree();
        let id = tree.create_node("input").unwrap();
        let mut state = DocumentState::from_tree(tree);
        for (name, value) in attributes {
            state.set_attribute(id, name, *value).unwrap();
        }
        (state, id)
    }

    fn set_type(state: &mut DocumentState, id: NodeId, kind: &str) {
        state.set_attribute(id, "type", kind).unwrap();
    }

    fn caret_of(state: &DocumentState, id: NodeId) -> (std::ops::Range<usize>, Direction) {
        let text = state.text_control(id).unwrap();
        (text.selection(), text.stored_direction())
    }

    fn attribute_of(state: &DocumentState, id: NodeId) -> Option<String> {
        let value = state.tree().get(id).unwrap().attributes().get("value");
        value.map(AttributeValue::text)
    }

    #[test]
    fn a_value_attribute_gives_a_clean_input_its_value() {
        let (mut state, id) = input_with(&[("value", "x")]);

        let control = state.tree().control_state(id).unwrap();
        assert_eq!((control.value(), control.is_user_edit()), ("x", false));
        assert_eq!(state.input_value(id), "x");
        assert_eq!(caret_of(&state, id), (0..0, Direction::None));
        assert_eq!(state.take_selection_events(), []);
    }

    #[test]
    fn a_value_attribute_is_sanitized_by_the_type() {
        let (state, id) = input_with(&[("type", "email"), ("value", " a@b ")]);

        assert_eq!(state.input_value(id), "a@b");
    }

    #[test]
    fn removing_the_value_attribute_empties_a_clean_input() {
        let (mut state, id) = input_with(&[("value", "x")]);

        state.remove_attribute(id, "value").unwrap();

        assert_eq!(state.input_value(id), "");
    }

    #[rstest]
    #[case::typed(true)]
    #[case::script(false)]
    fn a_value_attribute_leaves_a_dirty_input(#[case] typed: bool) {
        let (mut state, id) = input_with(&[("value", "")]);
        if typed {
            type_into(&mut state, id, "ab");
        } else {
            state.set_text_control_value(id, "ab");
        }

        state.set_attribute(id, "value", "z").unwrap();

        assert_eq!(state.input_value(id), "ab");
    }

    #[test]
    fn a_required_input_with_a_value_attribute_is_valid() {
        let (state, id) = input_with(&[("required", ""), ("value", "x")]);

        assert!(is_valid(state.tree(), id));
    }

    #[test]
    fn an_input_with_a_value_attribute_shows_no_placeholder() {
        let (state, id) = input_with(&[("placeholder", "p"), ("value", "x")]);

        assert!(!is_placeholder_shown(state.tree(), id));
    }

    #[rstest]
    #[case::longer([1, 2], Some("wxyz"), 1..2)]
    #[case::shorter([1, 3], Some("w"), 1..1)]
    #[case::removed([1, 3], None, 0..0)]
    fn a_new_value_attribute_clamps_the_selection_and_keeps_its_direction(
        #[case] selection: [u32; 2],
        #[case] value: Option<&str>,
        #[case] want: std::ops::Range<usize>,
    ) {
        let (mut state, id) = input_with(&[("value", "abc")]);
        let [start, end] = selection;
        state.set_text_control_selection_range(id, start, end, Direction::Backward);
        state.take_selection_events();

        match value {
            Some(value) => state.set_attribute(id, "value", value).unwrap(),
            None => state.remove_attribute(id, "value").unwrap(),
        }

        assert_eq!(caret_of(&state, id), (want, Direction::Backward));
        assert_eq!(state.take_selection_events(), []);
    }

    #[rstest]
    #[case::text_with_a_value("text", "abc", Some("abc"))]
    #[case::empty_text("text", "", None)]
    #[case::unparsed_number("number", "abc", None)]
    fn a_change_to_a_default_mode_moves_the_value_into_the_attribute(
        #[case] kind: &str,
        #[case] typed: &str,
        #[case] want: Option<&str>,
    ) {
        let (mut state, id) = input_with(&[("type", kind)]);
        state.seed_text_control_value(id, typed);

        set_type(&mut state, id, "checkbox");

        assert_eq!(attribute_of(&state, id).as_deref(), want);
    }

    #[test]
    fn a_change_to_the_value_mode_takes_the_value_attribute() {
        let (mut state, id) = input_with(&[("type", "checkbox"), ("value", "x")]);
        state.set_text_control_value(id, "dirty");

        set_type(&mut state, id, "text");

        assert_eq!(state.input_value(id), "x");
    }

    #[test]
    fn a_change_to_the_value_mode_leaves_a_clean_input() {
        let (mut state, id) = input_with(&[("type", "checkbox")]);
        state.set_text_control_value(id, "dirty");
        set_type(&mut state, id, "text");

        state.set_attribute(id, "value", "y").unwrap();

        assert_eq!(state.input_value(id), "y");
    }

    #[test]
    fn a_change_to_file_empties_the_value() {
        let (mut state, id) = input_with(&[("value", "a")]);
        state.set_text_control_value(id, "typed");

        set_type(&mut state, id, "file");

        let text = state.text_control(id).unwrap();
        assert_eq!((text.value(), text.dirty()), ("", false));
    }

    #[test]
    fn a_change_from_file_to_text_reads_the_value_attribute() {
        let (mut state, id) = input_with(&[("value", "a")]);
        set_type(&mut state, id, "file");

        set_type(&mut state, id, "text");

        assert_eq!(state.text_control(id).unwrap().value(), "a");
    }

    #[rstest]
    #[case::no_selection_before("checkbox", "text", 0..0)]
    #[case::number_to_text("number", "text", 0..0)]
    fn a_type_that_gains_the_selection_puts_the_caret_at_the_start(
        #[case] from: &str,
        #[case] to: &str,
        #[case] want: std::ops::Range<usize>,
    ) {
        let (mut state, id) = input_with(&[("type", from), ("value", "123")]);
        state.edit_text_control(id, |text| text.select(3, 3));

        set_type(&mut state, id, to);

        assert_eq!(caret_of(&state, id), (want, Direction::None));
    }

    #[test]
    fn a_type_that_keeps_the_selection_keeps_the_caret() {
        let (mut state, id) = input_with(&[("type", "text"), ("value", "123")]);
        state.edit_text_control(id, |text| text.select(3, 3));

        set_type(&mut state, id, "search");

        assert_eq!(caret_of(&state, id), (3..3, Direction::None));
    }

    #[test]
    fn a_type_write_that_keeps_the_state_runs_no_step() {
        let (mut state, id) = input_with(&[("type", "checkbox")]);
        state.set_text_control_value(id, "kept");

        set_type(&mut state, id, "CHECKBOX");

        assert!(state.text_control(id).unwrap().dirty());
        assert_eq!(attribute_of(&state, id), None);
    }

    #[rstest]
    #[case::submit("submit")]
    #[case::checkbox("checkbox")]
    fn an_edited_input_that_leaves_the_value_mode_follows_its_value_attribute(#[case] kind: &str) {
        let (mut state, id) = input_with(&[("value", "")]);
        type_into(&mut state, id, "ab");

        set_type(&mut state, id, kind);
        state.set_attribute(id, "value", "Send").unwrap();

        assert_eq!(state.input_value(id), "Send");
        assert_eq!(state.text_control(id).unwrap().value(), "Send");
    }

    type ClassWrite = fn(&mut DocumentState, NodeId);

    /// The `button` `b` after its first frame, with `class="a"`.
    fn framed_button() -> Shown {
        Shown::new("<button id=b class=a></button>")
    }

    #[rstest]
    #[case::set_attribute(|s: &mut DocumentState, id| s.set_attribute(id, "class", "x").unwrap())]
    #[case::remove_attribute(|s: &mut DocumentState, id| s.remove_attribute(id, "class").unwrap())]
    #[case::add(|s: &mut DocumentState, id| s.add_classes(id, &["x"]).unwrap())]
    #[case::remove(|s: &mut DocumentState, id| s.remove_classes(id, &["a"]).unwrap())]
    #[case::toggle(|s: &mut DocumentState, id| {
        s.toggle_class(id, "x", None).unwrap();
    })]
    #[case::toggle_with_force(|s: &mut DocumentState, id| {
        s.toggle_class(id, "x", Some(true)).unwrap();
    })]
    #[case::replace(|s: &mut DocumentState, id| {
        s.replace_class(id, "a", "x").unwrap();
    })]
    fn a_class_write_queues_a_focus_recheck(#[case] write: ClassWrite) {
        let mut shown = framed_button();
        let id = shown.id("b");

        write(&mut shown.document, id);

        assert!(shown.document.focus().has_queued_work());
    }

    #[rstest]
    #[case::add(|s: &mut DocumentState, id| assert!(s.add_classes(id, &[""]).is_err()))]
    #[case::remove(|s: &mut DocumentState, id| assert!(s.remove_classes(id, &[""]).is_err()))]
    #[case::toggle(|s: &mut DocumentState, id| assert!(s.toggle_class(id, "a b", None).is_err()))]
    #[case::replace(|s: &mut DocumentState, id| {
        assert!(s.replace_class(id, "a", "b c").is_err());
    })]
    fn a_refused_class_write_queues_nothing(#[case] write: ClassWrite) {
        let mut shown = framed_button();
        let id = shown.id("b");

        write(&mut shown.document, id);

        assert!(!shown.document.focus().has_queued_work());
    }

    #[rstest]
    #[case::class("class=h", "class")]
    #[case::data("data-h", "data-h")]
    fn a_write_that_lets_a_rule_show_a_control_gives_it_a_tab_stop(
        #[case] hidden: &str,
        #[case] name: &str,
    ) {
        let mut shown = Shown::new(&format!(
            "<style>.h, [data-h] {{ display: none }}</style><button id=b {hidden}></button>"
        ));
        let id = shown.id("b");

        shown.document.remove_attribute(id, name).unwrap();
        shown.frame();

        assert_eq!(shown.tab(false), "b");
    }

    #[rstest]
    #[case::display("display: none")]
    #[case::visibility("visibility: hidden")]
    fn a_class_that_hides_the_focused_control_blurs_it_at_the_frame(#[case] css: &str) {
        let mut shown = Shown::new(&format!(
            "<style>.h {{ {css} }}</style><button id=b></button>"
        ));
        shown.focus("b");
        let id = shown.id("b");

        shown.document.add_classes(id, &["h"]).unwrap();
        shown.frame();
        let hidden = shown.window.focus;
        shown.document.remove_classes(id, &["h"]).unwrap();
        let plan = shown.document.plan_focus_frame();

        assert_eq!(hidden, None);
        assert_eq!(plan.gained, [id]);
    }

    #[test]
    fn a_class_write_that_changes_no_focusability_reports_no_transition() {
        let mut shown = framed_button();
        shown.focus("b");
        let id = shown.id("b");

        shown.document.add_classes(id, &["x"]).unwrap();
        shown.document.observe_focus(shown.window.focus);
        let plan = shown.document.plan_focus_frame();

        assert!(plan.transitions.is_empty());
    }

    #[test]
    fn a_write_of_aria_elements_queues_a_recheck_of_a_sibling() {
        let mut shown = Shown::new("<div id=a></div><button id=b></button>");
        let (a, b) = (shown.id("a"), shown.id("b"));

        shown
            .document
            .set_aria_elements(a, "aria-controls", Some(vec![b]))
            .unwrap();

        assert!(shown.document.take_tab_dirty().contains(&b));
    }
}
