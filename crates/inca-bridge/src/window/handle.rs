// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The class `WindowInstance`, whose instance is the window handle of core, and the native
//! `windowHandle`.
//!
//! An instance has the stored prototype of `Window` and no own property.

// The derive of `JsLifetime` on `WindowInstance`.
#[allow(clippy::disallowed_types)]
use rquickjs::JsLifetime;
use rquickjs::{Class, Ctx, Object, Result as JsResult};

use inca_jsenv::class::plain_class;
use inca_jsenv::required_prototype;

use crate::bindings::Natives;

/// The instance of `Window`. It has no state.
// `WindowInstance` holds no field and no JS value, so the derive is sound.
#[allow(clippy::disallowed_macros)]
#[derive(JsLifetime)]
pub(crate) struct WindowInstance;

plain_class!(WindowInstance, "Window");

/// `windowHandle`.
pub(crate) fn install_handle(n: &Natives<'_, '_>) -> JsResult<()> {
    n.set("windowHandle", |_host| window_handle())
}

/// A new handle of the window, on the stored prototype of `Window`.
fn window_handle<'js>() -> impl Fn(Ctx<'js>) -> JsResult<Object<'js>> {
    |ctx| {
        let proto = required_prototype(&ctx, "Window")?;
        Ok(Class::instance_proto(WindowInstance, proto)?.into_inner())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::test_support::{engine_with_bindings, error_name};

    #[test]
    fn the_window_handle_takes_the_window_prototype() {
        let (engine, _host) = engine_with_bindings();

        let got: String = engine
            .eval(
                r"
                const handle = __inca_native__.windowHandle();
                [
                    Object.getPrototypeOf(handle) === Window.prototype,
                    handle instanceof Window,
                ].join();
                ",
            )
            .unwrap();

        assert_eq!(got, "true,true");
    }

    #[test]
    fn the_window_handle_has_no_own_key() {
        let (engine, _host) = engine_with_bindings();

        let got: usize = engine
            .eval("Reflect.ownKeys(__inca_native__.windowHandle()).length")
            .unwrap();

        assert_eq!(got, 0);
    }

    #[test]
    fn each_window_handle_is_a_new_object() {
        let (engine, _host) = engine_with_bindings();

        let got: bool = engine
            .eval("__inca_native__.windowHandle() !== __inca_native__.windowHandle()")
            .unwrap();

        assert!(got);
    }

    #[test]
    fn structured_clone_refuses_the_window_handle() {
        let (engine, _host) = engine_with_bindings();

        let got = error_name(&engine, "structuredClone(__inca_native__.windowHandle())");

        assert_eq!(got, "DataCloneError");
    }
}
