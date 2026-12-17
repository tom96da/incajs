// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The actions that assistive technology sends, as plain requests.

use gpui::accesskit::{self, Action, ActionData, ScrollHint};
use inca_document::{AccessibleAction, Align};

use super::runs::RunMap;

/// An action that assistive technology asked a node to take, with what it takes. Byte offsets are
/// those of the value of the control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum A11yRequest {
    /// Click the node.
    Click,
    /// Focus the node.
    Focus,
    /// Replace the whole value of a text control.
    SetValue(String),
    /// Replace the selected text of a text control.
    ReplaceSelectedText(String),
    /// Select from `anchor` to `focus`.
    SetTextSelection {
        /// The byte offset where the selection starts.
        anchor: usize,
        /// The byte offset where the selection ends, the side that the caret takes.
        focus: usize,
    },
    /// Scroll the node into view.
    ScrollIntoView {
        /// Where the node lands on the block axis.
        block: Align,
        /// Where the node lands on the inline axis.
        inline: Align,
    },
    /// Raise the value.
    Increment,
    /// Lower the value.
    Decrement,
    /// Open the context menu.
    ShowContextMenu,
}

impl A11yRequest {
    /// The action the request asks for.
    #[must_use]
    pub fn action(&self) -> AccessibleAction {
        match self {
            Self::Click => AccessibleAction::Click,
            Self::Focus => AccessibleAction::Focus,
            Self::SetValue(_) => AccessibleAction::SetValue,
            Self::ReplaceSelectedText(_) => AccessibleAction::ReplaceSelectedText,
            Self::SetTextSelection { .. } => AccessibleAction::SetTextSelection,
            Self::ScrollIntoView { .. } => AccessibleAction::ScrollIntoView,
            Self::Increment => AccessibleAction::Increment,
            Self::Decrement => AccessibleAction::Decrement,
            Self::ShowContextMenu => AccessibleAction::ShowContextMenu,
        }
    }
}

/// The platform action of `action`.
pub(super) fn platform_action(action: AccessibleAction) -> Action {
    match action {
        AccessibleAction::Click => Action::Click,
        AccessibleAction::Focus => Action::Focus,
        AccessibleAction::ScrollIntoView => Action::ScrollIntoView,
        AccessibleAction::ShowContextMenu => Action::ShowContextMenu,
        AccessibleAction::SetTextSelection => Action::SetTextSelection,
        AccessibleAction::SetValue => Action::SetValue,
        AccessibleAction::ReplaceSelectedText => Action::ReplaceSelectedText,
        AccessibleAction::Increment => Action::Increment,
        AccessibleAction::Decrement => Action::Decrement,
    }
}

/// The request that `action` with `data` makes. `runs` and `run_ids` are the text runs of the
/// frame that advertised the action. `None` for an action that no node offers, for data of
/// another kind and for a position on a run that the frame did not draw.
pub(super) fn request_of(
    action: Action,
    data: Option<&ActionData>,
    runs: &RunMap,
    run_ids: &[accesskit::NodeId],
) -> Option<A11yRequest> {
    let text = || match data {
        Some(ActionData::Value(value)) => Some(value.to_string()),
        _ => None,
    };
    Some(match action {
        Action::Click => A11yRequest::Click,
        Action::Focus => A11yRequest::Focus,
        Action::Increment => A11yRequest::Increment,
        Action::Decrement => A11yRequest::Decrement,
        Action::ShowContextMenu => A11yRequest::ShowContextMenu,
        // AT-SPI and macOS set the value of a range or number field as a number.
        Action::SetValue => A11yRequest::SetValue(match data {
            Some(ActionData::NumericValue(number)) => {
                number.is_finite().then(|| number.to_string())?
            }
            _ => text()?,
        }),
        Action::ReplaceSelectedText => A11yRequest::ReplaceSelectedText(text()?),
        Action::SetTextSelection => {
            let Some(ActionData::SetTextSelection(selection)) = data else {
                return None;
            };
            let byte = |position: accesskit::TextPosition| {
                let run = run_ids.iter().position(|&id| id == position.node)?;
                runs.byte_of(run, position.character_index)
            };
            A11yRequest::SetTextSelection {
                anchor: byte(selection.anchor)?,
                focus: byte(selection.focus)?,
            }
        }
        Action::ScrollIntoView => {
            let (block, inline) = match data {
                Some(ActionData::ScrollHint(hint)) => match hint {
                    ScrollHint::TopLeft => (Align::Start, Align::Start),
                    ScrollHint::BottomRight => (Align::End, Align::End),
                    ScrollHint::TopEdge => (Align::Start, Align::Nearest),
                    ScrollHint::BottomEdge => (Align::End, Align::Nearest),
                    ScrollHint::LeftEdge => (Align::Nearest, Align::Start),
                    ScrollHint::RightEdge => (Align::Nearest, Align::End),
                },
                _ => (Align::Reveal, Align::Reveal),
            };
            A11yRequest::ScrollIntoView { block, inline }
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use gpui::accesskit::{self, Action, ActionData, ScrollHint, TextPosition, TextSelection};
    use inca_document::Align;
    use rstest::rstest;

    use super::{A11yRequest, request_of};
    use crate::a11y::runs::RunMap;

    fn request(action: Action, data: Option<&ActionData>) -> Option<A11yRequest> {
        request_of(action, data, &RunMap::default(), &[])
    }

    #[rstest]
    #[case::click(Action::Click, None, A11yRequest::Click)]
    #[case::focus(Action::Focus, None, A11yRequest::Focus)]
    #[case::increment(Action::Increment, None, A11yRequest::Increment)]
    #[case::decrement(Action::Decrement, None, A11yRequest::Decrement)]
    #[case::menu(Action::ShowContextMenu, None, A11yRequest::ShowContextMenu)]
    #[case::replace(
        Action::ReplaceSelectedText,
        Some(ActionData::Value("a".into())),
        A11yRequest::ReplaceSelectedText("a".to_owned())
    )]
    #[case::value(
        Action::SetValue,
        Some(ActionData::Value("a".into())),
        A11yRequest::SetValue("a".to_owned())
    )]
    fn an_action_converts_to_its_request(
        #[case] action: Action,
        #[case] data: Option<ActionData>,
        #[case] want: A11yRequest,
    ) {
        assert_eq!(request(action, data.as_ref()), Some(want));
    }

    #[rstest]
    #[case::none(None, Align::Reveal, Align::Reveal)]
    #[case::top_left(Some(ScrollHint::TopLeft), Align::Start, Align::Start)]
    #[case::bottom_right(Some(ScrollHint::BottomRight), Align::End, Align::End)]
    #[case::top(Some(ScrollHint::TopEdge), Align::Start, Align::Nearest)]
    #[case::bottom(Some(ScrollHint::BottomEdge), Align::End, Align::Nearest)]
    #[case::left(Some(ScrollHint::LeftEdge), Align::Nearest, Align::Start)]
    #[case::right(Some(ScrollHint::RightEdge), Align::Nearest, Align::End)]
    fn a_scroll_hint_maps_to_its_alignments(
        #[case] hint: Option<ScrollHint>,
        #[case] block: Align,
        #[case] inline: Align,
    ) {
        let got = request(
            Action::ScrollIntoView,
            hint.map(ActionData::ScrollHint).as_ref(),
        );

        assert_eq!(got, Some(A11yRequest::ScrollIntoView { block, inline }));
    }

    #[rstest]
    #[case::whole(5.0, Some("5"))]
    #[case::fraction(-0.25, Some("-0.25"))]
    #[case::infinite(f64::INFINITY, None)]
    #[case::not_a_number(f64::NAN, None)]
    fn a_numeric_value_sets_the_number_as_text(#[case] number: f64, #[case] want: Option<&str>) {
        let got = request(Action::SetValue, Some(&ActionData::NumericValue(number)));

        assert_eq!(got, want.map(|text| A11yRequest::SetValue(text.to_owned())));
    }

    #[test]
    fn a_numeric_value_replaces_no_selected_text() {
        let data = ActionData::NumericValue(1.0);

        assert_eq!(request(Action::ReplaceSelectedText, Some(&data)), None);
    }

    /// Selects from character `anchor.1` of run `anchor.0` to that of `focus`, over two runs
    /// whose characters start at the bytes 0, 1 and 3, 4, with the ids 10 and 11.
    fn select(anchor: (u64, usize), focus: (u64, usize)) -> Option<A11yRequest> {
        let runs = RunMap {
            rows: vec![vec![0, 1, 3], vec![3, 4, 5]],
        };
        let ids = [accesskit::NodeId(10), accesskit::NodeId(11)];
        let position = |(node, character_index)| TextPosition {
            node: accesskit::NodeId(node),
            character_index,
        };
        let data = ActionData::SetTextSelection(TextSelection {
            anchor: position(anchor),
            focus: position(focus),
        });
        request_of(Action::SetTextSelection, Some(&data), &runs, &ids)
    }

    #[test]
    fn a_selection_across_two_runs_becomes_bytes() {
        let want = A11yRequest::SetTextSelection {
            anchor: 1,
            focus: 4,
        };

        assert_eq!(select((10, 1), (11, 1)), Some(want));
    }

    #[test]
    fn a_position_on_a_run_that_was_not_drawn_is_no_request() {
        assert_eq!(select((10, 0), (12, 0)), None);
    }
}
