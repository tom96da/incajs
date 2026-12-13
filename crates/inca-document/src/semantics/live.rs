// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The live region an element starts: `aria-live` and `aria-atomic`, or what its role implies.

use inca_node::tree::VirtualNode;

use super::roles::Role;
use super::states::token;

/// How urgently assistive technology announces the changes of a live region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Politeness {
    /// Changes are not announced.
    Off,
    /// Changes are announced when the user is idle.
    Polite,
    /// Changes are announced at once.
    Assertive,
}

/// The politeness of the live region that `element` of the role `role` starts, `None` when it
/// starts none.
pub(super) fn live_of(element: &VirtualNode, role: Option<Role>) -> Option<Politeness> {
    match token(element, "aria-live").as_deref() {
        Some("off") => Some(Politeness::Off),
        Some("polite") => Some(Politeness::Polite),
        Some("assertive") => Some(Politeness::Assertive),
        _ => role.and_then(Role::implicit_live).map(|(live, _)| live),
    }
}

/// Whether a change inside `element` of the role `role` is announced with the whole of it.
pub(super) fn atomic_of(element: &VirtualNode, role: Option<Role>) -> bool {
    match token(element, "aria-atomic").as_deref() {
        Some("true") => true,
        Some("false") => false,
        _ => role
            .and_then(Role::implicit_live)
            .is_some_and(|(_, atomic)| atomic),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{Politeness, atomic_of, live_of};
    use crate::tests::page;
    use rstest::rstest;

    fn live(markup: &str) -> Option<Politeness> {
        let (document, ids) = page(markup);
        let element = document.tree().get(ids["t"]).unwrap();
        live_of(element, document.role(ids["t"]))
    }

    #[rstest]
    #[case::polite(r#"<div id="t" aria-live="polite"></div>"#, Some(Politeness::Polite))]
    #[case::assertive(
        r#"<div id="t" aria-live="assertive"></div>"#,
        Some(Politeness::Assertive)
    )]
    #[case::off(r#"<div id="t" aria-live="off"></div>"#, Some(Politeness::Off))]
    #[case::trimmed_any_case(
        r#"<div id="t" aria-live=" Polite "></div>"#,
        Some(Politeness::Polite)
    )]
    #[case::alert(r#"<div id="t" role="alert"></div>"#, Some(Politeness::Assertive))]
    #[case::status(r#"<div id="t" role="status"></div>"#, Some(Politeness::Polite))]
    #[case::log(r#"<div id="t" role="log"></div>"#, Some(Politeness::Polite))]
    #[case::marquee(r#"<div id="t" role="marquee"></div>"#, Some(Politeness::Off))]
    #[case::timer(r#"<div id="t" role="timer"></div>"#, Some(Politeness::Off))]
    #[case::explicit_wins(
        r#"<div id="t" role="alert" aria-live="off"></div>"#,
        Some(Politeness::Off)
    )]
    #[case::unknown_falls_to_the_role(
        r#"<div id="t" role="status" aria-live="bogus"></div>"#,
        Some(Politeness::Polite)
    )]
    #[case::unknown_without_a_role(r#"<div id="t" aria-live="bogus"></div>"#, None)]
    fn a_live_region_reads_aria_live_then_the_role(
        #[case] markup: &str,
        #[case] want: Option<Politeness>,
    ) {
        assert_eq!(live(markup), want);
    }

    #[rstest]
    #[case::alert(r#"<div id="t" role="alert"></div>"#, true)]
    #[case::status(r#"<div id="t" role="status"></div>"#, true)]
    #[case::log(r#"<div id="t" role="log"></div>"#, false)]
    #[case::explicit(r#"<div id="t" aria-atomic="true"></div>"#, true)]
    #[case::explicit_false_wins(r#"<div id="t" role="status" aria-atomic="false"></div>"#, false)]
    fn atomic_reads_aria_atomic_then_the_role(#[case] markup: &str, #[case] want: bool) {
        let (document, ids) = page(markup);
        let element = document.tree().get(ids["t"]).unwrap();

        assert_eq!(atomic_of(element, document.role(ids["t"])), want);
    }
}
