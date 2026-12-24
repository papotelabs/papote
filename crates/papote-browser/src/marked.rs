//! What an agent reads from a page comes marked untrusted ([`mark_untrusted`]): the text of
//! `read`, the messages of `logs`, the summaries of `audit`.

use papote_core::plugin::browser::{Audit, LogEntry, Logs, ReadAnswer, mark_untrusted};

/// `read`'s text marked untrusted: page content an agent reads ([`mark_untrusted`]).
pub(crate) fn marked_read(mut read: ReadAnswer) -> ReadAnswer {
    read.text = mark_untrusted(&read.text);
    read
}

/// `logs` with each console and exception message marked untrusted. A failed or blocked
/// request's address comes from the page too, but it is an address, and read as one.
pub(crate) fn marked_logs(mut logs: Logs) -> Logs {
    for entry in &mut logs.entries {
        match entry {
            LogEntry::Console { text, .. } | LogEntry::Exception { text, .. } => {
                *text = mark_untrusted(text);
            }
            LogEntry::FailedRequest { .. } | LogEntry::BlockedRequest { .. } => {}
        }
    }
    logs
}

/// `audit` with each failing element's summary marked untrusted: axe's words, but they can
/// quote the page's attribute values.
pub(crate) fn marked_audit(mut audit: Audit) -> Audit {
    for node in audit
        .violations
        .iter_mut()
        .flat_map(|v| v.examples.iter_mut())
    {
        node.summary = mark_untrusted(&node.summary);
    }
    audit
}

/// `value` passed through `mark` when `marks` (the access says what the page shows is to be
/// marked as its content), else as it is.
pub(crate) fn marked_if<T>(marks: bool, value: T, mark: fn(T) -> T) -> T {
    match marks {
        true => mark(value),
        false => value,
    }
}
