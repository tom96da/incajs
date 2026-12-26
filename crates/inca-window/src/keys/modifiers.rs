// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `keydown` and `keyup` of the modifier keys.

use gpui::{App, Window};
use inca_document::{EventPayload, KeyPayload};
use inca_gpui::modifiers_of;

use crate::dispatch::EventDispatcher;

impl EventDispatcher {
    /// Changed flags fire in the order Shift, Control, Alt, Meta.
    pub(crate) fn fire_modifier_keys(
        &self,
        modifiers: gpui::Modifiers,
        window: &mut Window,
        cx: &mut App,
    ) {
        let before = self
            .state
            .held_modifiers
            .replace(Some(modifiers))
            .unwrap_or(modifiers);
        if modifiers.shift && !before.shift {
            let counts = !(modifiers.control || modifiers.alt || modifiers.platform);
            self.key_pressed(counts, window);
        }
        // The popup of a `select` takes the keyboard. The held flags above are still recorded.
        if self.popup().is_some() {
            return;
        }
        let Some(start) = self.key_target(window, cx) else {
            return;
        };
        let is_composing = self.composing_at_focus(window, cx);
        for (key, was, is) in [
            ("Shift", before.shift, modifiers.shift),
            ("Control", before.control, modifiers.control),
            ("Alt", before.alt, modifiers.alt),
            ("Meta", before.platform, modifiers.platform),
        ] {
            if was != is {
                let payload = EventPayload::Key(KeyPayload {
                    key: key.to_owned(),
                    printed: key.to_owned(),
                    repeat: false,
                    modifiers: modifiers_of(modifiers),
                    is_composing,
                });
                let event = if is { "keydown" } else { "keyup" };
                self.fire(start, event, &payload, window, cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::test_support::{append, body_of, document_node, html_of, remove};
    use crate::tests::keys::{Scene, scene};
    use gpui::{Modifiers, TestAppContext};
    use inca_document::EventPayload;
    use inca_gpui::EventSink;

    #[gpui::test]
    fn a_modifier_change_without_a_document_element_only_updates_the_flags(
        cx: &mut TestAppContext,
    ) {
        let s = scene(cx);
        let (html, body, document) = (
            html_of(&s.cells),
            body_of(&s.cells),
            document_node(&s.cells),
        );
        let shift = Modifiers {
            shift: true,
            ..Modifiers::none()
        };
        let both = Modifiers {
            control: true,
            ..shift
        };
        s.in_window(cx, |s, window, cx| {
            s.dispatcher
                .modifiers_changed(Modifiers::none(), window, cx);
        });
        remove(&s.cells, document, html);
        s.in_window(cx, |s, window, cx| {
            s.dispatcher.modifiers_changed(shift, window, cx);
        });
        let without = modifier_walks(&s);
        append(&s.cells, document, html);

        s.in_window(cx, |s, window, cx| {
            s.dispatcher.modifiers_changed(both, window, cx);
        });

        assert_eq!(without, Vec::<String>::new());
        assert_eq!(
            modifier_walks(&s),
            [format!("keydown@{body}:Control:true:true")]
        );
    }

    /// The `keydown` and `keyup` walks as `type@target:key:shiftKey:controlKey`.
    fn modifier_walks(s: &Scene) -> Vec<String> {
        s.walks()
            .iter()
            .filter_map(|walked| match &walked.payload {
                EventPayload::Key(key) => Some(format!(
                    "{}:{}:{}:{}",
                    walked.label(),
                    key.key,
                    key.modifiers.shift(),
                    key.modifiers.control()
                )),
                _ => None,
            })
            .collect()
    }

    /// Reports `modifiers` as the held ones, after a baseline of none.
    fn hold(s: &Scene, cx: &mut TestAppContext, modifiers: &[Modifiers]) {
        s.in_window(cx, |s, window, cx| {
            s.dispatcher
                .modifiers_changed(Modifiers::none(), window, cx);
            for modifiers in modifiers {
                s.dispatcher.modifiers_changed(*modifiers, window, cx);
            }
        });
    }

    fn shift() -> Modifiers {
        Modifiers {
            shift: true,
            ..Modifiers::none()
        }
    }

    fn shift_control() -> Modifiers {
        Modifiers {
            control: true,
            ..shift()
        }
    }

    #[gpui::test]
    fn releasing_shift_fires_keyup_with_shift_false(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        hold(&s, cx, &[shift()]);
        s.forget();

        s.in_window(cx, |s, window, cx| {
            s.dispatcher
                .modifiers_changed(Modifiers::none(), window, cx);
        });

        assert_eq!(
            modifier_walks(&s),
            [format!("keyup@{}:Shift:false:false", s.first)]
        );
    }

    #[gpui::test]
    fn a_modifier_keydown_reports_the_modifiers_already_held(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        hold(&s, cx, &[shift()]);
        s.forget();

        s.in_window(cx, |s, window, cx| {
            s.dispatcher.modifiers_changed(shift_control(), window, cx);
        });

        assert_eq!(
            modifier_walks(&s),
            [format!("keydown@{}:Control:true:true", s.first)]
        );
    }

    #[gpui::test]
    fn modifiers_changed_together_fire_shift_before_control(cx: &mut TestAppContext) {
        let s = scene(cx);
        s.focus(cx, s.first);
        hold(&s, cx, &[]);
        s.forget();

        s.in_window(cx, |s, window, cx| {
            s.dispatcher.modifiers_changed(shift_control(), window, cx);
        });

        let first = s.first;
        assert_eq!(
            modifier_walks(&s),
            [
                format!("keydown@{first}:Shift:true:true"),
                format!("keydown@{first}:Control:true:true"),
            ]
        );
    }

    #[gpui::test]
    fn a_modifier_released_while_inactive_fires_keydown_when_pressed_again(
        cx: &mut TestAppContext,
    ) {
        let s = scene(cx);
        s.focus(cx, s.first);
        hold(&s, cx, &[shift()]);
        s.in_window(cx, |s, window, cx| {
            s.dispatcher.window_activated(false, window, cx);
            // The test window reports no modifier held.
            s.dispatcher.window_activated(true, window, cx);
        });
        s.forget();

        s.in_window(cx, |s, window, cx| {
            s.dispatcher.modifiers_changed(shift(), window, cx);
        });

        assert_eq!(
            modifier_walks(&s),
            [format!("keydown@{}:Shift:true:false", s.first)]
        );
    }
}
