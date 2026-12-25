// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `SubmitEvent`: its prototype and the member its init adds.

use inca_jsenv::class::define_this_getter;
use rquickjs::{Ctx, Exception, Object, Result as JsResult, Value};

use super::construct_init::Init;
use super::payload::Payload;
use super::{child_of, other_kind, with_event};
use crate::bindings::convert::or_null;
use crate::node::handle::{HTML_ELEMENT, receiver_of};

/// `SubmitEvent.prototype`: the `submitter` getter. It inherits from `event`.
pub(super) fn prototype<'js>(ctx: &Ctx<'js>, event: &Object<'js>) -> JsResult<Object<'js>> {
    let proto = child_of(ctx, event)?;
    define_this_getter(ctx, &proto, "submitter", |ctx, this| {
        with_event(ctx, &this, |event| {
            if !matches!(event.state.payload, Payload::Submit) {
                return Err(other_kind(ctx, "submitter"));
            }
            or_null(ctx, event.held.related.clone())
        })
    })?;
    Ok(proto)
}

/// The `submitter` member of `init`, `None` when it is absent or `null`.
///
/// # Errors
///
/// Throws a `TypeError` for a value that is no HTML element.
pub(super) fn submitter<'js>(init: &Init<'_, 'js>) -> JsResult<Option<Value<'js>>> {
    match init.member("submitter")? {
        Some(value) if !value.is_null() => {
            receiver_of(init.ctx, &value, &HTML_ELEMENT).map_err(|_| not_an_element(init.ctx))?;
            Ok(Some(value))
        }
        _ => Ok(None),
    }
}

/// The `TypeError` of a submitter that is no HTML element.
pub(crate) fn not_an_element(ctx: &Ctx<'_>) -> rquickjs::Error {
    Exception::throw_type(
        ctx,
        "submitter must be an HTML element or null. pass an element of the document",
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use rstest::rstest;
    use serde_json::json;

    use crate::test_support::member_json;

    #[rstest]
    #[case::element("{ submitter: mk('button') }", json!([true, true]))]
    #[case::null("{ submitter: null }", json!([null, true]))]
    #[case::nothing("undefined", json!([null, true]))]
    fn a_submit_event_reads_the_submitter_it_was_given(
        #[case] init: &str,
        #[case] want: serde_json::Value,
    ) {
        let (got, _host) = member_json(&format!(
            r"
            const init = {init};
            const e = new SubmitEvent('x', init);
            const got = e.submitter === null ? null : e.submitter === init.submitter;
            return [got, e instanceof Event];
            "
        ));

        assert_eq!(got, want);
    }

    #[test]
    fn a_submit_event_throws_for_a_submitter_that_is_no_element() {
        let (got, _host) = member_json(
            r"
            try {
                new SubmitEvent('x', { submitter: txt('a') });
            } catch (e) {
                return [e.name, e.message];
            }
            ",
        );

        assert_eq!(
            got,
            json!([
                "TypeError",
                "submitter must be an HTML element or null. pass an element of the document"
            ])
        );
    }
}
