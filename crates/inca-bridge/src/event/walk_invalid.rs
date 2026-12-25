// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `invalid` event of the check and report validity steps.

use std::rc::Rc;

use inca_document::{EventPayload, EventTargetId, Walk};
use inca_node::NodeId;
use inca_node::form::{Validity, validity};
use rquickjs::Ctx;

use super::walk::{listened, next_event_id, run};
use crate::bindings::Host;

/// The most `invalid` firings that run inside one another. A deeper firing is left out without an
/// error.
const MAX_INVALID_DEPTH: u32 = 43;

/// The answer of the check validity steps.
pub(crate) enum Check {
    /// The node satisfies its constraints, is barred from constraint validation or is freed.
    Valid,
    /// The node suffers from a constraint. `canceled` says that a listener of `invalid` canceled
    /// it, and `heard` that a listener ran.
    Invalid { canceled: bool, heard: bool },
    /// The node suffers from a constraint, and no event fired since the depth limit was reached.
    Skipped,
}

/// Fires `invalid` at `target` when it is a candidate that suffers from a constraint. The answer is
/// decided before the event, and a firing past [`MAX_INVALID_DEPTH`] is left out.
pub(crate) fn invalid(ctx: &Ctx<'_>, host: &Rc<Host>, target: NodeId) -> Check {
    let valid = host.document.with(
        |document, target| validity(document.tree(), target).is_none_or(Validity::is_valid),
        target,
    );
    if valid {
        return Check::Valid;
    }
    fire_invalid(ctx, host, target)
}

/// Fires `invalid` at `target`, a control already decided to be invalid.
pub(super) fn fire_invalid(ctx: &Ctx<'_>, host: &Rc<Host>, target: NodeId) -> Check {
    let walk = Walk {
        name: "invalid",
        flags: inca_document::spec_of("invalid").flags,
        target: EventTargetId::Node(target),
        cut: &[],
        payload: &EventPayload::None,
        trusted: true,
    };
    if !listened(host, &walk) {
        return Check::Invalid {
            canceled: false,
            heard: false,
        };
    }
    if host.js.with(|js, ()| js.invalid_depth, ()) == MAX_INVALID_DEPTH {
        return Check::Skipped;
    }
    host.js.with_mut(|js, ()| js.invalid_depth += 1, ());
    let outcome = run(ctx, host, &walk, next_event_id(host));
    host.js.with_mut(|js, ()| js.invalid_depth -= 1, ());
    Check::Invalid {
        canceled: outcome.canceled,
        heard: true,
    }
}
