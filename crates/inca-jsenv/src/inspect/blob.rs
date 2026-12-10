// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `Blob` values.
//!
//! The text is read from the state of the instance, so printing runs no script code, whatever a
//! script defined on `Blob.prototype`.

use rquickjs::Value;

use super::object::{constructor_name, write_key};
use super::value::{Mode, plain, put, quote, write_value};
use crate::blob::printed;
use crate::paint::Style;

/// Appends the constructor name, or `Blob` when there is none, and the size and the type of a
/// `Blob`. Returns false for any other value.
pub(super) fn write(out: &mut String, value: &Value<'_>, depth: usize, mode: Mode) -> bool {
    let Some((size, kind)) = printed(value) else {
        return false;
    };
    let label = value
        .as_object()
        .and_then(constructor_name)
        .unwrap_or_else(|| "Blob".to_owned());
    if depth >= mode.max_depth {
        put(out, mode, Style::Cyan, &format!("[{label}]"));
        return true;
    }
    plain(out, mode, &label);
    out.push_str(" { ");
    write_key(out, "size", false, mode);
    #[allow(clippy::cast_precision_loss)]
    let size = Value::new_number(value.ctx().clone(), size as f64);
    write_value(out, &size, depth + 1, mode);
    out.push_str(", ");
    write_key(out, "type", false, mode);
    put(out, mode, Style::Green, &quote(&kind));
    out.push_str(" }");
    true
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;

    use crate::tests::{green, written_by, yellow};

    /// The lines `source` logs in a realm that has `Blob` installed.
    fn lines(source: &str, color: bool) -> Vec<String> {
        written_by(color, |ctx| {
            crate::vault::create_vault(ctx).unwrap();
            crate::buffer_source::install(ctx).unwrap();
            crate::encoding::install(ctx).unwrap();
            crate::blob::install(ctx).unwrap();
            ctx.eval::<(), _>(source).unwrap();
        })
        .into_iter()
        .map(|(_, text)| text)
        .collect()
    }

    fn first(source: &str) -> String {
        lines(source, false).remove(0)
    }

    #[rstest]
    #[case::bytes("new Blob(['abc'])", "Blob { size: 3, type: '' }")]
    #[case::type_given(
        "new Blob(['a'], { type: 'text/x' })",
        "Blob { size: 1, type: 'text/x' }"
    )]
    #[case::subclass(
        "new (class Sub extends Blob {})(['abc'])",
        "Sub { size: 3, type: '' }"
    )]
    #[case::null_prototype(
        "Object.setPrototypeOf(new Blob(['abc']), null)",
        "Blob { size: 3, type: '' }"
    )]
    fn a_blob_prints_its_size_and_type(#[case] source: &str, #[case] expected: &str) {
        assert_eq!(first(&format!("console.log({source})")), expected);
    }

    #[rstest]
    #[case::blob("new Blob()", "{ a: { b: { c: [Blob] } } }")]
    #[case::subclass("new (class Sub extends Blob {})()", "{ a: { b: { c: [Sub] } } }")]
    fn a_blob_past_the_depth_limit_prints_its_name(#[case] source: &str, #[case] expected: &str) {
        assert_eq!(
            first(&format!("console.log({{ a: {{ b: {{ c: {source} }} }} }})")),
            expected
        );
    }

    #[test]
    fn a_redefined_getter_changes_nothing_printed() {
        assert_eq!(
            first(
                r"
                Object.defineProperty(Blob.prototype, 'size', {
                    get() {
                        throw new Error('called');
                    },
                });
                console.log(new Blob(['abc']));
                "
            ),
            "Blob { size: 3, type: '' }"
        );
    }

    #[test]
    fn a_label_with_a_line_break_stays_in_its_table_cell() {
        let source = r"
            class Sub extends Blob {}
            Object.defineProperty(Sub, 'name', { value: 'a\nb' });
            console.table([{ value: new Sub() }]);
        ";
        let table = first(source);
        assert!(
            table.contains(r"a\nb") && !table.contains("a\nb"),
            "{table}"
        );
    }

    #[test]
    fn the_size_is_yellow_and_the_type_green() {
        let line = &lines("console.log(new Blob(['abc']))", true)[0];
        assert!(line.contains(&yellow("3")), "{line}");
        assert!(line.contains(&green("''")), "{line}");
    }
}
