// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The development protocol: reads newline-delimited JSON-RPC on stdin and
//! answers on stdout. A `reload` evaluates the new entry as a pending load
//! that swaps into the window when it settles. Any other notification goes
//! to the loading app while a load is pending, and to the window's app
//! otherwise, as `__inca_dev__.receive(method, paramsJson)`; see
//! [`wire`] for the wire format this speaks. With the `automation` feature, `click`, `type`,
//! `select`, `snapshot` and `waitIdle` run in the host and are not relayed.
//!
//! The first entry starts as a [`crate::app::Loading`] and the window opens once its
//! top-level `await` settles. An entry still pending after [`serve::LOAD_TIMEOUT`]
//! opens the window at the size the config gives, else the mounted content's
//! size, else the default size, unless the app reported a failed load.

#[cfg(any(test, feature = "automation", feature = "test-support"))]
mod automation;
#[cfg(any(test, feature = "automation", feature = "test-support"))]
mod composition;
mod globals;
mod reload;
#[cfg(any(test, feature = "automation", feature = "test-support"))]
mod selecting;
mod serve;
mod startup;
mod stdio;
#[cfg(any(test, feature = "automation", feature = "test-support"))]
mod typing;
mod wire;

#[cfg(any(test, feature = "test-support"))]
pub(crate) use automation::{click_node, closed, settle};
#[cfg(any(test, feature = "test-support"))]
pub(crate) use composition::{commit, mark, unmark};
pub(crate) use globals::{DevSend, LoadSignal, call_dev_receive, install_dev, install_load_signal};
#[cfg(any(test, feature = "test-support"))]
pub(crate) use selecting::choose;
pub(crate) use serve::serve_dev_protocol;
pub(crate) use startup::fail_startup;
#[cfg(test)]
pub(crate) use stdio::Writer;
pub(crate) use stdio::{
    SharedWriter, StdoutWriter, dev_send, install_panic_hook, reporter_for, send, stdin_lines,
};
#[cfg(any(test, feature = "test-support"))]
pub(crate) use typing::{key_down, key_up, type_text};
pub(crate) use wire::ErrorCode;
