// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The runtime's store of source maps.

use std::{collections::HashMap, rc::Rc};

use inca_jsfence::ScopedCell;

use rquickjs::JsLifetime;

use super::remap::{Entry, StackPaths};

/// The source maps of one runtime, keyed by the filename `QuickJS` reports.
// `SourceMaps` holds parsed maps and paths and no JS value, so the derive is sound.
#[allow(clippy::disallowed_macros)]
#[derive(JsLifetime)]
pub(super) struct SourceMaps {
    pub(super) entries: ScopedCell<HashMap<String, Rc<Entry>>>,
    pub(super) paths: StackPaths,
}

impl Default for SourceMaps {
    fn default() -> Self {
        Self {
            entries: ScopedCell::new(HashMap::new()),
            paths: StackPaths::default(),
        }
    }
}
