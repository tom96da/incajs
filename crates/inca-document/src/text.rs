// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The text, caret, selection and composition of an `input` or `textarea` node, in byte
//! offsets of its value on char boundaries, and the edits that change them.
//! The platform's text input speaks UTF-16 code units; the conversions are
//! here.

mod edit;
mod grapheme;
mod history;
mod limit;
mod motion;
mod payload;
mod selection;
mod state;
mod word;

pub use edit::{RangeError, SelectionMode, Unit};
pub use grapheme::grapheme_lengths;
pub use history::StepId;
pub(crate) use history::{Effect, History, unchanged};
pub use motion::Motion;
pub use payload::{Edit, InputPayload, InputType};
pub use selection::Direction;
pub use state::{Ending, TextControlState};
pub use word::Words;
