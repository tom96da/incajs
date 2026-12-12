// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::rc::Rc;

use inca_jsenv::callbacks;
use rquickjs::{Ctx, Result as JsResult};

use crate::bindings::convert::{JsCallbackId, JsEventTargetId};
use crate::bindings::{Host, Natives};

/// Dropping a registered callback.
pub(super) fn install_removal(n: &Natives<'_, '_>) -> JsResult<()> {
    n.set("removeEventListener", remove_event_listener)
}

/// `removeEventListener(target, event, callbackId)`: drops the registration and releases its
/// entry. Returns whether a registration went.
fn remove_event_listener<'js>(
    host: Rc<Host>,
) -> impl Fn(Ctx<'js>, JsEventTargetId, String, JsCallbackId) -> JsResult<bool> {
    move |ctx, JsEventTargetId(target), event, JsCallbackId(callback_id)| {
        let released = host
            .document
            .borrow_mut()
            .remove_listener(target, &event, callback_id);
        let Some(released) = released else {
            return Ok(false);
        };
        crate::abort::unpin(&ctx, &released.unpin)?;
        callbacks::release(&ctx, &released.callbacks)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::test_support::{callback_ids, engine_with_bindings};
    use crate::tests::callback_stored;
    use inca_document::EventTargetId;
    use rstest::rstest;

    #[test]
    fn remove_event_listener_drops_the_registration() {
        let (engine, host) = engine_with_bindings();

        let removed: bool = engine
            .eval(
                r"
                const node = __inca_native__.createNode('div')[0].__node_id;
                const id = __inca_test_add__(node, 'click', () => {});
                __inca_native__.removeEventListener(node, 'click', id);
                ",
            )
            .unwrap();

        assert!(removed);
        assert_eq!(
            callback_ids(
                host.document.borrow().listeners(),
                EventTargetId::Node(4),
                "click"
            ),
            Vec::<u32>::new()
        );
    }

    #[test]
    fn remove_event_listener_releases_the_table_entry() {
        let (engine, _host) = engine_with_bindings();

        engine
            .eval::<()>(
                r"
                const node = __inca_native__.createNode('div')[0].__node_id;
                const id = __inca_test_add__(node, 'click', () => {});
                __inca_native__.removeEventListener(node, 'click', id);
                ",
            )
            .unwrap();

        assert!(!callback_stored(&engine, 1));
    }

    #[test]
    fn removing_a_callback_id_that_is_not_registered_keeps_the_table_entry() {
        let (engine, _host) = engine_with_bindings();

        engine
            .eval::<()>(
                r"
                const node = __inca_native__.createNode('div')[0].__node_id;
                __inca_test_add__(node, 'click', () => {});
                __inca_native__.removeEventListener(node, 'focus', 1);
                ",
            )
            .unwrap();

        assert!(callback_stored(&engine, 1));
    }

    #[test]
    fn remove_event_listener_on_a_gone_node_is_not_an_error() {
        let (engine, _host) = engine_with_bindings();

        let removed: bool = engine
            .eval(
                r"
                const node = __inca_native__.createNode('div')[0].__node_id;
                __inca_native__.destroyNode(node);
                __inca_native__.removeEventListener(node, 'click', 3);
                ",
            )
            .unwrap();

        assert!(
            !removed,
            "removing after a destroy races normal teardown and must not throw"
        );
    }

    #[rstest]
    #[case::nan("NaN")]
    #[case::fractional("1.5")]
    #[case::negative("-1")]
    #[case::infinity("Infinity")]
    #[case::above_u32("2 ** 32")]
    #[case::numeric_string("'1'")]
    fn a_callback_id_that_is_not_a_whole_u32_throws_type_error_and_removes_nothing(
        #[case] bad: &str,
    ) {
        let (engine, host) = engine_with_bindings();

        let script = format!(
            r"
            const node = __inca_native__.createNode('div')[0].__node_id;
            __inca_test_add__(node, 'click', () => {{}});
            __inca_test_add__(node, 'click', () => {{}});
            let caught = false;
            try {{
                __inca_native__.removeEventListener(node, 'click', {bad});
            }} catch (e) {{
                caught = e instanceof TypeError;
            }}
            caught;
            "
        );

        assert!(engine.eval::<bool>(&script).unwrap(), "{bad}");
        assert_eq!(
            callback_ids(
                host.document.borrow().listeners(),
                EventTargetId::Node(4),
                "click"
            ),
            [1, 2],
            "{bad}"
        );
    }

    #[test]
    fn the_largest_u32_callback_id_is_accepted() {
        let (engine, _host) = engine_with_bindings();

        let removed: bool = engine
            .eval(
                r"
                const node = __inca_native__.createNode('div')[0].__node_id;
                __inca_native__.removeEventListener(node, 'click', 4294967295);
                ",
            )
            .unwrap();

        assert!(!removed);
    }
}
