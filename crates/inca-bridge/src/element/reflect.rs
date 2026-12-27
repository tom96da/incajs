// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The accessors of the reflected content attributes of an element.

use rquickjs::convert::Coerced;
use rquickjs::{Ctx, Exception, FromJs, IntoJs, Object, Result as JsResult, Value};

use inca_document::{ReflectError, ReflectKind, Reflected, Reflection};

use super::validation::{ValidationTarget, is_live};
use crate::bindings::convert::unsigned;
use crate::bindings::members::{Shared, accessor};
use crate::node::handle::HTML_ELEMENT;

/// Defines on `proto` one accessor for each of `rows`, on a receiver that is a `target`.
pub(super) fn install_reflections<'js>(
    ctx: &Ctx<'js>,
    host: &Shared,
    proto: &Object<'js>,
    rows: &'static [Reflection],
    target: &'static ValidationTarget,
) -> JsResult<()> {
    for row in rows {
        accessor(
            ctx,
            proto,
            host,
            row.idl,
            &HTML_ELEMENT,
            move |ctx, host, node, _| {
                is_live(ctx, host, node, target)?;
                let value = host.document.with(
                    |document, (node, row)| document.reflected(node, row),
                    (node, row),
                );
                reflected_to_js(ctx, value)
            },
            move |ctx, host, node, _, value| {
                let live = is_live(ctx, host, node, target)?;
                let value = reflected_from_js(ctx, row.kind, value)?;
                if !live {
                    return Ok(());
                }
                let written = host.document.with_mut(
                    |document, (node, row, value)| document.set_reflected(node, row, value),
                    (node, row, value),
                );
                written.map_err(|ReflectError::IndexSize| {
                    Exception::throw_dom(
                        ctx,
                        "IndexSizeError",
                        "the value is negative. pass zero or a positive number",
                    )
                })
            },
        )?;
    }
    Ok(())
}

fn reflected_to_js<'js>(ctx: &Ctx<'js>, value: Reflected) -> JsResult<Value<'js>> {
    match value {
        Reflected::Text(text) => text.into_js(ctx),
        Reflected::Boolean(flag) => flag.into_js(ctx),
        Reflected::Long(number) => number.into_js(ctx),
        Reflected::UnsignedLong(number) => number.into_js(ctx),
    }
}

/// The value that the conversion of the type of `kind` makes of `value`.
fn reflected_from_js<'js>(
    ctx: &Ctx<'js>,
    kind: ReflectKind,
    value: Value<'js>,
) -> JsResult<Reflected> {
    Ok(match kind {
        ReflectKind::Text | ReflectKind::AutofillSetter => {
            Reflected::Text(Coerced::<String>::from_js(ctx, value)?.0)
        }
        ReflectKind::Boolean => Reflected::Boolean(Coerced::<bool>::from_js(ctx, value)?.0),
        ReflectKind::PositiveWithFallback(_) => {
            Reflected::UnsignedLong(unsigned(Coerced::<i32>::from_js(ctx, value)?))
        }
        ReflectKind::NonNegative => Reflected::Long(Coerced::<i32>::from_js(ctx, value)?.0),
    })
}
