// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The values a `forEach` visits, collected in a JS array so that Rust keeps no list of them.

use rquickjs::object::Property;
use rquickjs::prelude::{Rest, This};
use rquickjs::{Array, Ctx, Function, Result as JsResult, Value};

/// A `forEach` callback and the array to pass as its `this` argument.
pub(crate) fn collector<'js>(ctx: &Ctx<'js>) -> JsResult<(Function<'js>, Array<'js>)> {
    Ok((
        Function::new(ctx.clone(), append)?,
        Array::new(ctx.clone())?,
    ))
}

/// The first two arguments of each call that the collector took.
pub(crate) fn collected<'js>(bag: &Array<'js>) -> JsResult<Vec<(Value<'js>, Value<'js>)>> {
    (0..bag.len() / 2)
        .map(|at| Ok((bag.get(at * 2)?, bag.get(at * 2 + 1)?)))
        .collect()
}

/// Defines each element on the array itself, so no setter of `Array.prototype` runs.
fn append<'js>(This(bag): This<Array<'js>>, Rest(args): Rest<Value<'js>>) -> JsResult<()> {
    let [first, second, ..] = args.as_slice() else {
        return Ok(());
    };
    for value in [first, second] {
        let property = Property::from(value.clone())
            .writable()
            .enumerable()
            .configurable();
        // The length of a JS array fits in a `u32`, so the fallback is never taken.
        bag.as_object()
            .prop(u32::try_from(bag.len()).unwrap_or(u32::MAX), property)?;
    }
    Ok(())
}
