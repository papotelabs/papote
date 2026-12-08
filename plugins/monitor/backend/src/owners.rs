//! Who owns each of Papote's processes, as the core says (wiki: Monitor plugin › Who owns a
//! process). A power plugin may ask the core `processes.owners`; the answer is one row per
//! process Papote registered right after spawning it, `{ pid, owner, since }`, `owner` tagged by
//! `kind` (`conversation`, `compaction`, `plugin`, `terminal`, `browser`, `server-child`).
//!
//! A row means something only while its PID is a descendant of `papote-server`, so rows are
//! joined by PID with the sampled tree and the rest ignored. A process that started after the
//! registration of its PID's row is not that row's process (the PID was reused) and is ignored
//! too. What a registered process starts inherits its owner, unless it has a row of its own.
//!
//! The owner decides the kind of the process its row names (a conversation's `claude` is an
//! agent); an inheriting process keeps the kind rules' (`crate::kind`), so a language server a
//! plugin's runner starts stays a language server.

use crate::kind::Kind;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// The core's request.
pub const METHOD: &str = "processes.owners";

/// How often the sampler asks; between two asks the last answer is used.
pub const EVERY: Duration = Duration::from_secs(10);

/// How long the sampler waits for the core's answer.
pub const WAIT: Duration = Duration::from_secs(5);

/// The seconds a process may seem to start after its row's registration and still be its
/// process: start times are whole seconds, the registration milliseconds.
const START_SLACK: u64 = 2;

/// A process's owner: the core's object as it came, and whether the process inherited it from an
/// ancestor rather than having a row of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct Owned {
    pub owner: Arc<Value>,
    pub inherited: bool,
}

impl Owned {
    /// The owner as the answers give it: the core's fields and `inherited`.
    pub fn json(&self) -> Value {
        let mut v = (*self.owner).clone();
        if let Some(fields) = v.as_object_mut() {
            fields.insert("inherited".into(), self.inherited.into());
        }
        v
    }

    /// The conversation it belongs to: a `conversation`'s `id`, a `compaction`'s `conversation`.
    pub fn conversation(&self) -> Option<&str> {
        conversation_of(&self.owner)
    }

    /// Whether it is a terminal session's process.
    pub fn is_terminal(&self) -> bool {
        self.owner["kind"] == "terminal"
    }
}

/// The conversation `owner` belongs to, if any.
pub fn conversation_of(owner: &Value) -> Option<&str> {
    match owner["kind"].as_str()? {
        "conversation" => owner["id"].as_str(),
        "compaction" => owner["conversation"].as_str(),
        _ => None,
    }
}

/// The kind an owner gives the process its row names; `None` for an owner that says nothing of
/// it (`server-child`, a kind this version does not know).
pub fn kind_of(owner: &Value) -> Option<Kind> {
    match owner["kind"].as_str()? {
        "conversation" | "compaction" => Some(Kind::Agent),
        "plugin" => Some(Kind::Plugin),
        "terminal" => Some(Kind::Terminal),
        "browser" => Some(Kind::Other),
        _ => None,
    }
}

/// The rows of the core's last answer, by PID.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Owners {
    by_pid: HashMap<u32, Row>,
}

#[derive(Debug, Clone, PartialEq)]
struct Row {
    owner: Arc<Value>,
    /// The registration, Unix milliseconds.
    since: u64,
}

impl Owners {
    /// The rows of a `processes.owners` result; `None` when it is not of that shape. A row
    /// without a PID or an owner object tagged with a `kind` is left out; of two rows for one PID
    /// the later (the newer registration) wins.
    pub fn parse(result: &Value) -> Option<Owners> {
        let rows = result["processes"].as_array()?;
        let mut by_pid = HashMap::new();
        for row in rows {
            let Some(pid) = row["pid"].as_u64().and_then(|p| u32::try_from(p).ok()) else {
                continue;
            };
            let owner = &row["owner"];
            if !owner.is_object() || !owner["kind"].is_string() {
                continue;
            }
            let since = row["since"].as_u64().unwrap_or(0);
            by_pid.insert(
                pid,
                Row {
                    owner: Arc::new(owner.clone()),
                    since,
                },
            );
        }
        Some(Owners { by_pid })
    }

    /// The owner of the row for `pid`, if the process that started at `start` (Unix seconds, 0
    /// when unknown) is the one registered: not one that started after the registration.
    fn row(&self, pid: u32, start: u64) -> Option<&Arc<Value>> {
        let row = self.by_pid.get(&pid)?;
        let reused = start > 0 && row.since > 0 && start > row.since / 1000 + START_SLACK;
        (!reused).then_some(&row.owner)
    }

    /// The kind and owner of process `pid` (started at `start`), whose parent's owner is
    /// `parent` and whose kind by the rules is `by_rules`. A row of its own gives the owner and,
    /// when it says one, the kind; without one it inherits its parent's owner and keeps the
    /// rules' kind. The tree's root (`server`) has no owner.
    pub fn attribute(
        &self,
        pid: u32,
        start: u64,
        parent: Option<&Owned>,
        by_rules: Kind,
    ) -> (Kind, Option<Owned>) {
        if by_rules == Kind::Server {
            return (by_rules, None);
        }
        if let Some(owner) = self.row(pid, start) {
            let kind = kind_of(owner).unwrap_or(by_rules);
            let owned = Owned {
                owner: Arc::clone(owner),
                inherited: false,
            };
            return (kind, Some(owned));
        }
        let inherited = parent.map(|p| Owned {
            owner: Arc::clone(&p.owner),
            inherited: true,
        });
        (by_rules, inherited)
    }
}

#[cfg(test)]
#[path = "owners_tests.rs"]
mod tests;
