// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The rules of form controls over the tree.

mod candidate;
mod checkedness;
mod decimal;
mod disabled;
mod grammar;
mod kind;
mod message;
mod options;
mod owner;
mod sanitize;
mod selectedness;
mod step;
mod submission;
mod validity;
mod value_format;
mod value_parse;

pub use candidate::will_validate;
pub(crate) use checkedness::{SettledGroup, Touched};
pub use decimal::Decimal;
pub use disabled::{
    is_actually_disabled, is_disabled, is_enabled, is_option_disabled, is_read_only_control,
};
pub use grammar::{PatternCache, is_absolute_url, is_email, is_email_list, pattern_matches};
pub use kind::{InputKind, Trigger, ValueMode, input_kind};
pub use message::validation_message;
pub(crate) use options::OptionLists;
pub use options::{
    display_size, indexed_options, indexed_selected_options, is_checked, is_selected, list_items,
    option_index, option_label, option_text, option_value, options, pending_option,
    selected_options, shown_label,
};
pub use owner::{
    RadioKey, default_button, form_owner, is_default, is_indeterminate, is_reset_button,
    is_submit_button, option_form_owner, radio_group, radio_key,
};
pub use sanitize::sanitize_value;
pub(crate) use selectedness::settle_select;
pub use step::{
    RangeMotion, StepCall, StepError, Stepped, range_moved, range_value_at, stepped_value,
};
pub use submission::{
    Implicit, has_activation_behavior, implicit_submission, no_validate, resettable_elements,
    submittable_elements,
};
pub(crate) use validity::ValidityMemo;
pub use validity::{
    Constraint, Validity, is_in_range, is_invalid, is_optional, is_out_of_range,
    is_placeholder_shown, is_required, is_user_invalid, is_user_valid, is_valid, validity,
    validity_states,
};
pub use value_parse::{
    Limits, StepGrid, normalize_local_date_time, parse_float, parse_number, step_grid,
};
