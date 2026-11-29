// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A promise that a native settles before it returns, so a failure of the native rejects the
//! promise and throws nothing.

use rquickjs::{Ctx, Exception, IntoJs, Promise, Result as JsResult};

/// A promise that `run` settles before this returns: resolved with its value, or rejected with
/// the error it gives. An exception that `run` left pending is the reason, and any other error
/// becomes a `TypeError` that carries its text.
///
/// # Errors
///
/// Fails when the promise cannot be created or settled.
pub fn settle<'js, R: IntoJs<'js>>(
    ctx: &Ctx<'js>,
    run: impl FnOnce() -> JsResult<R>,
) -> JsResult<Promise<'js>> {
    let (promise, resolve, reject) = Promise::new(ctx)?;
    match run() {
        Ok(value) => resolve.call::<_, ()>((value,))?,
        Err(error) => {
            // An error that is no exception leaves nothing pending, and `catch` would give no
            // error value.
            if !error.is_exception() {
                Exception::throw_type(ctx, &error.to_string());
            }
            reject.call::<_, ()>((ctx.catch(),))?;
        }
    }
    Ok(promise)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rquickjs::{Ctx, Error, Exception, Result as JsResult};

    use super::settle;
    use crate::Engine;

    /// How the promise of `settle` over `run` settles, as `resolved: <value>` or
    /// `rejected: <name>: <message>`, and whether an exception is left pending after it.
    fn settled(run: impl for<'js> FnOnce(&Ctx<'js>) -> JsResult<i32>) -> (String, bool) {
        let engine = Engine::new().unwrap();
        let pending = engine.with(|ctx| {
            let promise = settle(&ctx, || run(&ctx)).unwrap();
            let pending = ctx.has_exception();
            ctx.globals().set("p", promise).unwrap();
            pending
        });
        engine
            .eval::<()>(
                r"
                p.then(
                    (v) => {
                        globalThis.out = `resolved: ${v}`;
                    },
                    (e) => {
                        globalThis.out = `rejected: ${e.name}: ${e.message}`;
                    },
                );
                ",
            )
            .unwrap();
        assert!(engine.run_jobs().is_empty());
        (engine.eval("out").unwrap(), pending)
    }

    #[test]
    fn settle_resolves_with_the_value_of_run() {
        assert_eq!(settled(|_| Ok(7)), ("resolved: 7".to_owned(), false));
    }

    #[test]
    fn settle_rejects_with_the_exception_run_left_pending() {
        let got = settled(|ctx| Err(Exception::throw_range(ctx, "boom")));

        assert_eq!(got, ("rejected: RangeError: boom".to_owned(), false));
    }

    #[test]
    fn settle_rejects_a_conversion_error_with_a_type_error_of_its_text() {
        let error = Error::new_from_js("symbol", "f64");
        let text = error.to_string();

        let got = settled(move |_| Err(error));

        assert_eq!(got, (format!("rejected: TypeError: {text}"), false));
    }
}
