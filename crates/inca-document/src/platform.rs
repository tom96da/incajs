// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which platform rules apply.

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static FORCED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether the macOS rules apply.
#[must_use]
pub fn macos() -> bool {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(forced) = FORCED.get() {
        return forced;
    }
    cfg!(target_os = "macos")
}

/// Restores the answer of [`macos`] before the [`force_macos`] that made it, on drop.
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub struct ForcedPlatform {
    before: Option<bool>,
    // The answer it restores belongs to the thread that made it.
    _thread: std::marker::PhantomData<*const ()>,
}

#[cfg(any(test, feature = "test-support"))]
impl Drop for ForcedPlatform {
    fn drop(&mut self) {
        FORCED.set(self.before);
    }
}

/// Makes [`macos`] answer `macos` on this thread until the returned guard drops.
#[cfg(any(test, feature = "test-support"))]
pub fn force_macos(macos: bool) -> ForcedPlatform {
    ForcedPlatform {
        before: FORCED.replace(Some(macos)),
        _thread: std::marker::PhantomData,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_answers_for_the_build_platform_when_nothing_is_forced() {
        assert_eq!(macos(), cfg!(target_os = "macos"));
    }

    #[test]
    fn a_dropped_guard_restores_the_answer_before_it() {
        let outer = force_macos(true);
        let inner = force_macos(false);
        assert!(!macos());

        drop(inner);

        assert!(macos());

        drop(outer);

        assert_eq!(macos(), cfg!(target_os = "macos"));
    }
}
