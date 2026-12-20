// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a session reports when its entry fails to start.

use inca_jsenv::{EngineError, ErrorReporter};

use super::session::Session;

impl Session {
    /// Reports what the app failed on besides its entry: the jobs that threw, the jobs left
    /// behind, the unhandled rejections and the listener errors. `entry` is the caller's to
    /// report, so one failure equal to it is left out.
    pub(crate) fn report_failed_start(&self, reporter: &ErrorReporter, entry: &EngineError) {
        let mut failures = self.engine.run_jobs();
        if let Some(at) = failures.iter().position(|failure| failure == entry) {
            failures.remove(at);
        }
        for failure in &failures {
            reporter(failure);
        }
        self.dispatcher.report_pending();
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::rc::Rc;

    use super::*;
    use crate::dev::{SharedWriter, reporter_for};
    use crate::tests::{CapturingWriter, TEST_ENTRY_PATH, THROWING_LISTENER_BUNDLE};

    #[test]
    fn a_listener_error_is_reported_when_the_entry_throws_after_dispatching_it() {
        let capturing = Rc::new(CapturingWriter::default());
        let writer: SharedWriter = Rc::clone(&capturing) as SharedWriter;

        let err = Session::begin(
            TEST_ENTRY_PATH,
            &format!(
                "{THROWING_LISTENER_BUNDLE}\n__inca_native__.click(node);\nthrow new Error('entry');"
            ),
            reporter_for(&writer),
            Some(&writer),
        )
        .err()
        .unwrap();

        assert_eq!(err.message(), "Error: entry");
        let sent = capturing.sent();
        assert_eq!(
            sent.len(),
            1,
            "the listener error is reported before the session is dropped"
        );
        assert!(sent[0].contains(r#""method":"appError""#));
        assert!(sent[0].contains("boom"));
    }

    #[test]
    fn a_listener_error_is_reported_when_load_throws_after_dispatching_it() {
        let capturing = Rc::new(CapturingWriter::default());
        let writer: SharedWriter = Rc::clone(&capturing) as SharedWriter;

        let err = Session::load(
            TEST_ENTRY_PATH,
            &format!(
                "{THROWING_LISTENER_BUNDLE}\n__inca_native__.click(node);\nthrow new Error('entry');"
            ),
            reporter_for(&writer),
        )
        .err()
        .unwrap();

        assert_eq!(err.message(), "Error: entry");
        let sent = capturing.sent();
        assert_eq!(
            sent.len(),
            1,
            "the listener error is reported before the session is dropped"
        );
        assert!(sent[0].contains(r#""method":"appError""#));
        assert!(sent[0].contains("boom"));
    }

    #[test]
    fn a_job_error_is_reported_once_when_begin_rejects_after_it() {
        let capturing = Rc::new(CapturingWriter::default());
        let writer: SharedWriter = Rc::clone(&capturing) as SharedWriter;

        let err = Session::begin(
            TEST_ENTRY_PATH,
            r"
            queueMicrotask(() => { throw new Error('side'); });
            await Promise.resolve(); throw new Error('entry');
            ",
            reporter_for(&writer),
            Some(&writer),
        )
        .err()
        .unwrap();

        assert_eq!(err.message(), "Error: entry");
        let sent = capturing.sent();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].contains("side"));
    }

    #[test]
    fn a_job_error_is_reported_once_when_load_rejects_after_it() {
        let capturing = Rc::new(CapturingWriter::default());
        let writer: SharedWriter = Rc::clone(&capturing) as SharedWriter;

        let err = Session::load(
            TEST_ENTRY_PATH,
            r"
            queueMicrotask(() => { throw new Error('side'); });
            await Promise.resolve(); throw new Error('entry');
            ",
            reporter_for(&writer),
        )
        .err()
        .unwrap();

        assert_eq!(err.message(), "Error: entry");
        let sent = capturing.sent();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].contains("side"));
    }

    #[test]
    fn an_unhandled_rejection_is_reported_when_begin_rejects() {
        let capturing = Rc::new(CapturingWriter::default());
        let writer: SharedWriter = Rc::clone(&capturing) as SharedWriter;

        let err = Session::begin(
            TEST_ENTRY_PATH,
            r"
            Promise.reject(new Error('lost'));
            throw new Error('entry');
            ",
            reporter_for(&writer),
            Some(&writer),
        )
        .err()
        .unwrap();

        assert_eq!(err.message(), "Error: entry");
        let sent = capturing.sent();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].contains("lost"));
    }

    #[test]
    fn a_job_behind_the_throw_is_reported_when_begin_rejects() {
        let capturing = Rc::new(CapturingWriter::default());
        let writer: SharedWriter = Rc::clone(&capturing) as SharedWriter;

        let err = Session::begin(
            TEST_ENTRY_PATH,
            r"
            queueMicrotask(() => {
                throw new Error('behind');
            });
            throw new Error('entry');
            ",
            reporter_for(&writer),
            Some(&writer),
        )
        .err()
        .unwrap();

        assert_eq!(err.message(), "Error: entry");
        let sent = capturing.sent();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].contains("behind"));
    }

    #[test]
    fn a_job_behind_the_throw_is_reported_when_load_rejects() {
        let capturing = Rc::new(CapturingWriter::default());
        let writer: SharedWriter = Rc::clone(&capturing) as SharedWriter;

        let err = Session::load(
            TEST_ENTRY_PATH,
            r"
            queueMicrotask(() => {
                throw new Error('behind');
            });
            throw new Error('entry');
            ",
            reporter_for(&writer),
        )
        .err()
        .unwrap();

        assert_eq!(err.message(), "Error: entry");
        let sent = capturing.sent();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].contains("behind"));
    }
}
