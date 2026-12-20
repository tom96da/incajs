// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The operations of the document on the activation of a `click`: which node it activates, what
//! changes before the listeners run and what follows them. None of them fires or queues an event.

use inca_node::NodeId;
use inca_node::form::{
    InputKind, form_owner, has_activation_behavior, input_kind, is_disabled, is_reset_button,
    is_submit_button,
};

use crate::{DocumentState, PreActivation};

/// A `click` with an activation target, between the start of its dispatch and its end.
#[derive(Debug, Clone, Copy)]
pub struct Activation {
    target: NodeId,
    saved: Option<PreActivation>,
    /// Whether an arrow key made the click.
    arrow: bool,
}

/// What follows a `click` that no listener canceled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Behavior {
    /// Fire `input` and then `change` at the checkbox or radio button.
    InputAndChange(NodeId),
    /// Submit `form` from `submitter`.
    Submit {
        /// The form owner of the button.
        form: NodeId,
        /// The button.
        submitter: NodeId,
    },
    /// Reset the form.
    Reset(NodeId),
    /// Focus `control` and click it, for a `click` on its `label`.
    Label {
        /// The activation target.
        label: NodeId,
        /// The labeled control of the label.
        control: NodeId,
    },
}

impl DocumentState {
    /// Says that the next `click` at `node` comes from an arrow key.
    pub fn expect_arrow_click(&mut self, node: NodeId) {
        self.arrow_click = Some(node);
    }

    /// Starts the activation of a `click` dispatched at `target`: finds the activation target, on
    /// the ancestors of `target` too when the event `bubbles`, and changes a checkbox or radio
    /// button. `cut` holds the nodes a pointer click leaves out, and `user` says that the user
    /// made the click.
    ///
    /// Returns `None` when nothing is activated.
    pub fn begin_activation(
        &mut self,
        target: NodeId,
        bubbles: bool,
        cut: &[NodeId],
        user: bool,
    ) -> Option<Activation> {
        let arrow_click = self.arrow_click.take();
        let found = self
            .tree
            .ancestors(target)
            .take(if bubbles { usize::MAX } else { 1 })
            .find(|&id| self.tree.get(id).is_some_and(has_activation_behavior))
            .filter(|found| !cut.contains(found))?;
        Some(Activation {
            target: found,
            saved: self.pre_activate_input(found, user),
            arrow: arrow_click == Some(found),
        })
    }

    /// Ends `activation` after the listeners of the `click` dispatched at `event_target`. A
    /// `canceled` event puts a checkbox or radio button back. Returns what the caller has to do.
    pub fn end_activation(
        &mut self,
        activation: Activation,
        canceled: bool,
        event_target: NodeId,
    ) -> Option<Behavior> {
        let Activation {
            target,
            saved,
            arrow,
        } = activation;
        if canceled {
            if let Some(saved) = saved {
                self.cancel_input_activation(target, saved);
            }
            return None;
        }
        let node = self.tree.get(target)?;
        if node.is_html("label") {
            return self.label_behavior(target, event_target);
        }
        let form = || (!is_disabled(&self.tree, target)).then(|| form_owner(&self.tree, target))?;
        let submit = || {
            form().map(|form| Behavior::Submit {
                form,
                submitter: target,
            })
        };
        if node.is_html("input") {
            return match input_kind(node) {
                InputKind::Checkbox | InputKind::Radio => {
                    // An arrow key that lands on the checked radio button changes nothing.
                    let unchanged = arrow && saved.is_some_and(PreActivation::was_checked);
                    (!unchanged && self.tree.is_connected(target))
                        .then_some(Behavior::InputAndChange(target))
                }
                InputKind::Submit | InputKind::Image => submit(),
                InputKind::Reset => form().map(Behavior::Reset),
                _ => None,
            };
        }
        if !node.is_html("button") {
            return None;
        }
        if is_submit_button(&self.tree, target) {
            submit()
        } else if is_reset_button(node) {
            form().map(Behavior::Reset)
        } else {
            None
        }
    }

    /// What a `click` at `event_target`, the `label` or a node below it, does for the label.
    fn label_behavior(&self, label: NodeId, event_target: NodeId) -> Option<Behavior> {
        let control = self.labeled_control(label)?;
        let in_control = self.tree.ancestors(event_target).any(|id| id == control);
        let in_interactive_content = self
            .tree
            .ancestors(event_target)
            .take_while(|&id| id != label)
            .any(|id| {
                self.tree
                    .get(id)
                    .is_some_and(inca_node::VirtualNode::is_interactive_content)
            });
        (!in_control && !in_interactive_content && !is_disabled(&self.tree, control))
            .then_some(Behavior::Label { label, control })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::tests::page;

    /// The activation of a bubbling, trusted `click` at `target`.
    fn begin(document: &mut DocumentState, target: NodeId) -> Activation {
        document.begin_activation(target, true, &[], true).unwrap()
    }

    #[rstest]
    #[case::itself("<button id=t></button>", true, Some("t"))]
    #[case::bubbling_finds_the_ancestor("<button id=a><i id=t></i></button>", true, Some("a"))]
    #[case::not_bubbling_stays_on_the_target("<button><i id=t></i></button>", false, None)]
    #[case::the_nearest_of_two(
        "<label><input id=a type=checkbox><i></i></label><label id=b><input id=t></label>",
        true,
        Some("t")
    )]
    #[case::a_summary_stops_a_label("<label><summary id=t></summary></label>", true, Some("t"))]
    #[case::nothing("<div id=t></div>", true, None)]
    fn a_click_activates_the_target_or_its_nearest_ancestor(
        #[case] markup: &str,
        #[case] bubbles: bool,
        #[case] want: Option<&str>,
    ) {
        let (mut document, ids) = page(markup);

        let found = document.begin_activation(ids["t"], bubbles, &[], true);

        assert_eq!(found.map(|a| a.target), want.map(|id| ids[id]));
    }

    #[test]
    fn a_target_inside_the_cut_is_not_activated() {
        let (mut document, ids) = page("<input id=t type=checkbox>");

        let found = document.begin_activation(ids["t"], true, &[ids["t"]], true);

        assert!(found.is_none());
        assert!(!document.tree().checkedness(ids["t"]));
    }

    #[rstest]
    #[case::trusted(true)]
    #[case::untrusted(false)]
    fn a_click_sets_the_dirty_checkedness_flag_when_the_user_made_it(#[case] user: bool) {
        let (mut document, ids) = page("<input id=t type=checkbox>");

        document.begin_activation(ids["t"], true, &[], user);

        assert_eq!(document.tree().has_dirty_checkedness(ids["t"]), user);
    }

    #[test]
    fn a_canceled_click_gives_a_checkbox_its_states_back() {
        let (mut document, ids) = page("<input id=t type=checkbox>");
        document.set_indeterminate(ids["t"], true);
        let activation = begin(&mut document, ids["t"]);
        assert!(document.tree().checkedness(ids["t"]));

        let behavior = document.end_activation(activation, true, ids["t"]);

        assert_eq!(behavior, None);
        assert!(!document.tree().checkedness(ids["t"]));
        assert!(document.tree().indeterminate(ids["t"]));
    }

    #[test]
    fn a_canceled_click_checks_the_radio_button_that_was_checked() {
        let (mut document, ids) =
            page("<input id=a type=radio name=g checked><input id=b type=radio name=g>");
        let activation = begin(&mut document, ids["b"]);

        document.end_activation(activation, true, ids["b"]);

        assert!(document.tree().checkedness(ids["a"]));
        assert!(!document.tree().checkedness(ids["b"]));
    }

    #[test]
    fn a_canceled_click_on_a_text_input_changes_nothing() {
        let (mut document, ids) = page("<input id=t value=a>");
        let activation = begin(&mut document, ids["t"]);
        assert_eq!(activation.saved, None);

        document.end_activation(activation, true, ids["t"]);

        assert_eq!(document.input_value(ids["t"]), "a");
    }

    #[rstest]
    #[case::checkbox("<input id=t type=checkbox>", Some("input"))]
    #[case::radio("<input id=t type=radio>", Some("input"))]
    #[case::submit_input("<form id=f><input id=t type=submit></form>", Some("submit"))]
    #[case::image_input("<form id=f><input id=t type=image></form>", Some("submit"))]
    #[case::submit_without_a_form("<input id=t type=submit>", None)]
    #[case::disabled_submit("<form><input id=t type=submit disabled></form>", None)]
    #[case::reset_input("<form id=f><input id=t type=reset></form>", Some("reset"))]
    #[case::button_input("<form><input id=t type=button></form>", None)]
    #[case::text_input("<form><input id=t></form>", None)]
    #[case::submit_button("<form id=f><button id=t></button></form>", Some("submit"))]
    #[case::reset_button("<form id=f><button id=t type=reset></button></form>", Some("reset"))]
    #[case::auto_button_with_commandfor("<form><button id=t commandfor=x></button></form>", None)]
    #[case::disabled_button("<form><button id=t disabled></button></form>", None)]
    #[case::button_without_a_form("<button id=t></button>", None)]
    #[case::link("<form><a id=t href=u></a></form>", None)]
    fn the_end_of_a_click_gives_the_behavior_of_the_target(
        #[case] markup: &str,
        #[case] want: Option<&str>,
    ) {
        let (mut document, ids) = page(markup);
        let target = ids["t"];
        let want = want.map(|want| match want {
            "input" => Behavior::InputAndChange(target),
            "submit" => Behavior::Submit {
                form: ids["f"],
                submitter: target,
            },
            _ => Behavior::Reset(ids["f"]),
        });
        let activation = begin(&mut document, target);

        assert_eq!(document.end_activation(activation, false, target), want);
    }

    #[test]
    fn a_disconnected_checkbox_fires_nothing() {
        let mut document = DocumentState::default();
        let input = document.create_node("input").unwrap();
        document.set_attribute(input, "type", "checkbox").unwrap();
        let activation = begin(&mut document, input);

        assert_eq!(document.end_activation(activation, false, input), None);
    }

    #[rstest]
    #[case::no_control("<label id=l><i id=t></i></label>", false)]
    #[case::the_control("<label id=l><input id=t></label>", false)]
    #[case::inside_the_control("<label id=l><button><i id=t></i></button></label>", false)]
    #[case::inside_a_button_in_the_label(
        "<label id=l for=c><button><i id=t></i></button></label><input id=c>",
        false
    )]
    #[case::a_disabled_control("<label id=l><i id=t></i><input disabled></label>", false)]
    #[case::plain_text("<label id=l><i id=t></i><input id=c></label>", true)]
    fn a_click_on_a_label_reaches_its_control(#[case] markup: &str, #[case] want: bool) {
        let (mut document, ids) = page(markup);
        let target = ids["t"];
        // The nearest activation target of a click in a control is the control, so the label's own
        // behavior is asked for directly.
        let activation = Activation {
            target: ids["l"],
            saved: None,
            arrow: false,
        };

        let behavior = document.end_activation(activation, false, target);

        let control = document.labeled_control(ids["l"]);
        let label = ids["l"];
        assert_eq!(
            behavior,
            want.then(|| Behavior::Label {
                label,
                control: control.unwrap()
            })
        );
    }

    #[rstest]
    #[case::onto_the_checked_member("a", None)]
    #[case::onto_another_member("b", Some("b"))]
    fn an_arrow_click_fires_input_and_change_only_on_a_change(
        #[case] target: &str,
        #[case] want: Option<&str>,
    ) {
        let (mut document, ids) =
            page("<input id=a type=radio name=g checked><input id=b type=radio name=g>");
        document.expect_arrow_click(ids[target]);
        let activation = begin(&mut document, ids[target]);

        let behavior = document.end_activation(activation, false, ids[target]);

        assert_eq!(behavior, want.map(|id| Behavior::InputAndChange(ids[id])));
    }

    #[test]
    fn an_arrow_click_that_never_came_does_not_mark_a_later_click() {
        let (mut document, ids) = page("<div id=d></div><input id=a type=radio name=g checked>");
        document.expect_arrow_click(ids["a"]);
        assert!(
            document
                .begin_activation(ids["d"], true, &[], true)
                .is_none()
        );
        let activation = begin(&mut document, ids["a"]);

        assert_eq!(
            document.end_activation(activation, false, ids["a"]),
            Some(Behavior::InputAndChange(ids["a"]))
        );
    }
}
