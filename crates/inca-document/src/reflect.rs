// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The content attributes that the form control elements reflect, and the reads and writes of them.

use inca_node::NodeId;
use inca_node::tree::{
    TEXTAREA_DEFAULT_COLS, TEXTAREA_DEFAULT_ROWS, parse_non_negative_saturating,
};

use crate::DocumentState;
use crate::autofill::idl_exposed_autofill_value;

/// How a reflected member reads and writes its attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReflectKind {
    /// A string, `""` when the attribute is missing.
    Text,
    /// Whether the attribute is present.
    Boolean,
    /// A positive `unsigned long` with the default for a missing, invalid or out of range value.
    PositiveWithFallback(u32),
    /// A non-negative `long`, -1 for a missing, invalid or out of range value.
    NonNegative,
    /// A string that reads as the IDL-exposed autofill value.
    AutofillSetter,
}

/// A reflected member and the attribute it reflects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reflection {
    /// The name of the member.
    pub idl: &'static str,
    /// The name of the attribute.
    pub attribute: &'static str,
    /// How the attribute is read and written.
    pub kind: ReflectKind,
}

/// A value read from or written to a reflected member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reflected {
    /// A string member.
    Text(String),
    /// A boolean member.
    Boolean(bool),
    /// A `long` member.
    Long(i32),
    /// An `unsigned long` member.
    UnsignedLong(u32),
}

/// Why a write to a reflected member failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReflectError {
    /// A negative value for a non-negative member.
    IndexSize,
}

const fn row(idl: &'static str, attribute: &'static str, kind: ReflectKind) -> Reflection {
    Reflection {
        idl,
        attribute,
        kind,
    }
}

/// The 12 reflected members of `HTMLTextAreaElement` in the order of the standard.
pub const TEXT_AREA_REFLECTIONS: [Reflection; 12] = [
    row("autocomplete", "autocomplete", ReflectKind::AutofillSetter),
    row(
        "cols",
        "cols",
        ReflectKind::PositiveWithFallback(TEXTAREA_DEFAULT_COLS),
    ),
    row("dirName", "dirname", ReflectKind::Text),
    row("disabled", "disabled", ReflectKind::Boolean),
    row("maxLength", "maxlength", ReflectKind::NonNegative),
    row("minLength", "minlength", ReflectKind::NonNegative),
    row("name", "name", ReflectKind::Text),
    row("placeholder", "placeholder", ReflectKind::Text),
    row("readOnly", "readonly", ReflectKind::Boolean),
    row("required", "required", ReflectKind::Boolean),
    row(
        "rows",
        "rows",
        ReflectKind::PositiveWithFallback(TEXTAREA_DEFAULT_ROWS),
    ),
    row("wrap", "wrap", ReflectKind::Text),
];

/// The reflected members of `HTMLSelectElement`.
pub const SELECT_REFLECTIONS: [Reflection; 6] = [
    row("autocomplete", "autocomplete", ReflectKind::AutofillSetter),
    row("disabled", "disabled", ReflectKind::Boolean),
    row("multiple", "multiple", ReflectKind::Boolean),
    row("name", "name", ReflectKind::Text),
    row("required", "required", ReflectKind::Boolean),
    // A default of 0 makes this the plain `unsigned long` of `size`.
    row("size", "size", ReflectKind::PositiveWithFallback(0)),
];

/// The reflected members of `HTMLOptionElement`.
pub const OPTION_REFLECTIONS: [Reflection; 2] = [
    row("defaultSelected", "selected", ReflectKind::Boolean),
    row("disabled", "disabled", ReflectKind::Boolean),
];

/// The reflected members of `HTMLOptGroupElement`.
pub const OPT_GROUP_REFLECTIONS: [Reflection; 2] = [
    row("disabled", "disabled", ReflectKind::Boolean),
    row("label", "label", ReflectKind::Text),
];

/// The largest value of a `long`, which bounds `unsigned long` members that reflect a positive
/// number.
const LONG_MAX: u32 = i32::MAX as u32;

impl DocumentState {
    /// The value the member `row` of `node` reads. A freed node reads the value of a missing
    /// attribute.
    #[must_use]
    pub fn reflected(&self, node: NodeId, row: &Reflection) -> Reflected {
        let attribute = self
            .tree
            .get(node)
            .and_then(|node| node.attributes().get(row.attribute))
            .map(inca_node::AttributeValue::text);
        let number = attribute.as_deref().and_then(parse_non_negative_saturating);
        match row.kind {
            ReflectKind::Text => Reflected::Text(attribute.unwrap_or_default()),
            ReflectKind::AutofillSetter => {
                Reflected::Text(idl_exposed_autofill_value(attribute.as_deref()))
            }
            ReflectKind::Boolean => Reflected::Boolean(attribute.is_some()),
            ReflectKind::PositiveWithFallback(default) => Reflected::UnsignedLong(
                number
                    .filter(|n| (1..=LONG_MAX).contains(n))
                    .unwrap_or(default),
            ),
            ReflectKind::NonNegative => {
                Reflected::Long(number.and_then(|n| i32::try_from(n).ok()).unwrap_or(-1))
            }
        }
    }

    /// Writes `value` to the member `row` of `node` through the attribute writes, so the steps
    /// that follow an attribute change run. A value of another type than the member's writes
    /// nothing, and so does a freed node.
    ///
    /// # Errors
    ///
    /// [`ReflectError::IndexSize`] for a negative value of a non-negative member, with the
    /// attribute unchanged.
    pub fn set_reflected(
        &mut self,
        node: NodeId,
        row: &Reflection,
        value: Reflected,
    ) -> Result<(), ReflectError> {
        let text = match (row.kind, value) {
            (ReflectKind::Text | ReflectKind::AutofillSetter, Reflected::Text(text)) => text,
            (ReflectKind::Boolean, Reflected::Boolean(true)) => String::new(),
            (ReflectKind::Boolean, Reflected::Boolean(false)) => {
                // A freed node has no attribute to remove.
                let _ = self.remove_attribute(node, row.attribute);
                return Ok(());
            }
            (ReflectKind::PositiveWithFallback(default), Reflected::UnsignedLong(number)) => {
                if (1..=LONG_MAX).contains(&number) {
                    number
                } else {
                    default
                }
                .to_string()
            }
            (ReflectKind::NonNegative, Reflected::Long(number)) => {
                if number < 0 {
                    return Err(ReflectError::IndexSize);
                }
                number.to_string()
            }
            _ => return Ok(()),
        };
        // A freed node has no attribute to write.
        let _ = self.set_attribute(node, row.attribute, text);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use super::*;
    use crate::tests::{BODY, RecordingView};

    fn row_of(idl: &str) -> &'static Reflection {
        TEXT_AREA_REFLECTIONS
            .iter()
            .find(|row| row.idl == idl)
            .unwrap()
    }

    fn textarea(attributes: &[(&str, &str)]) -> (DocumentState, NodeId) {
        let mut document = DocumentState::default();
        let node = document.create_node("textarea").unwrap();
        for (name, value) in attributes {
            document.set_attribute(node, name, *value).unwrap();
        }
        (document, node)
    }

    #[test]
    fn the_table_holds_the_twelve_members_of_the_standard_in_order() {
        let idl: Vec<_> = TEXT_AREA_REFLECTIONS.iter().map(|row| row.idl).collect();

        assert_eq!(
            idl,
            [
                "autocomplete",
                "cols",
                "dirName",
                "disabled",
                "maxLength",
                "minLength",
                "name",
                "placeholder",
                "readOnly",
                "required",
                "rows",
                "wrap"
            ]
        );
    }

    #[rstest]
    #[case::text_missing("name", &[], Reflected::Text(String::new()))]
    #[case::text_present("name", &[("name", "a")], Reflected::Text("a".into()))]
    #[case::boolean_missing("disabled", &[], Reflected::Boolean(false))]
    #[case::boolean_present("readOnly", &[("readonly", "")], Reflected::Boolean(true))]
    #[case::cols_missing("cols", &[], Reflected::UnsignedLong(20))]
    #[case::cols_zero("cols", &[("cols", "0")], Reflected::UnsignedLong(20))]
    #[case::cols_not_a_number("cols", &[("cols", "abc")], Reflected::UnsignedLong(20))]
    #[case::cols_valid("cols", &[("cols", "7")], Reflected::UnsignedLong(7))]
    #[case::cols_past_long("cols", &[("cols", "2147483648")], Reflected::UnsignedLong(20))]
    #[case::rows_missing("rows", &[], Reflected::UnsignedLong(2))]
    #[case::maxlength_missing("maxLength", &[], Reflected::Long(-1))]
    #[case::maxlength_negative("maxLength", &[("maxlength", "-2")], Reflected::Long(-1))]
    #[case::maxlength_valid("maxLength", &[("maxlength", "3")], Reflected::Long(3))]
    #[case::minlength_zero("minLength", &[("minlength", "0")], Reflected::Long(0))]
    #[case::maxlength_past_long("maxLength", &[("maxlength", "2147483648")], Reflected::Long(-1))]
    #[case::autocomplete("autocomplete", &[("autocomplete", "ON")], Reflected::Text("on".into()))]
    fn a_member_reads_its_attribute_by_the_rule_of_its_kind(
        #[case] idl: &str,
        #[case] attributes: &[(&str, &str)],
        #[case] want: Reflected,
    ) {
        let (document, node) = textarea(attributes);

        assert_eq!(document.reflected(node, row_of(idl)), want);
    }

    #[rstest]
    #[case::text("wrap", Reflected::Text("soft".into()), Some("soft"))]
    #[case::autocomplete("autocomplete", Reflected::Text("Name".into()), Some("Name"))]
    #[case::boolean_true("required", Reflected::Boolean(true), Some(""))]
    #[case::rows_zero("rows", Reflected::UnsignedLong(0), Some("2"))]
    #[case::rows_valid("rows", Reflected::UnsignedLong(5), Some("5"))]
    #[case::cols_past_long("cols", Reflected::UnsignedLong(2_147_483_648), Some("20"))]
    #[case::maxlength_zero("maxLength", Reflected::Long(0), Some("0"))]
    #[case::other_type("name", Reflected::Boolean(true), None)]
    fn a_member_writes_its_attribute_by_the_rule_of_its_kind(
        #[case] idl: &str,
        #[case] value: Reflected,
        #[case] want: Option<&str>,
    ) {
        let (mut document, node) = textarea(&[]);

        document.set_reflected(node, row_of(idl), value).unwrap();

        let key = row_of(idl).attribute;
        let attribute = document.tree().get(node).unwrap().attributes().get(key);
        assert_eq!(attribute.and_then(|value| value.as_str()), want);
    }

    #[test]
    fn a_boolean_member_set_to_false_removes_its_attribute() {
        let (mut document, node) = textarea(&[("required", "")]);

        document
            .set_reflected(node, row_of("required"), Reflected::Boolean(false))
            .unwrap();

        assert_eq!(
            document.reflected(node, row_of("required")),
            Reflected::Boolean(false)
        );
    }

    #[test]
    fn a_negative_length_is_an_index_size_error_and_leaves_the_attribute() {
        let (mut document, node) = textarea(&[("maxlength", "4")]);

        let result = document.set_reflected(node, row_of("maxLength"), Reflected::Long(-1));

        assert_eq!(result, Err(ReflectError::IndexSize));
        assert_eq!(
            document.reflected(node, row_of("maxLength")),
            Reflected::Long(4)
        );
    }

    #[test]
    fn a_freed_node_reads_the_missing_value_and_ignores_a_write() {
        let (mut document, node) = textarea(&[("cols", "7"), ("required", "")]);
        document
            .append_child(&RecordingView::default(), BODY, node)
            .unwrap();
        let _ = document.destroy_node(&mut RecordingView::default(), node);

        assert_eq!(
            document.reflected(node, row_of("cols")),
            Reflected::UnsignedLong(20)
        );
        assert_eq!(
            document.reflected(node, row_of("required")),
            Reflected::Boolean(false)
        );
        assert_eq!(
            document.set_reflected(node, row_of("cols"), Reflected::UnsignedLong(5)),
            Ok(())
        );
        assert_eq!(
            document.set_reflected(node, row_of("required"), Reflected::Boolean(false)),
            Ok(())
        );
    }
}
