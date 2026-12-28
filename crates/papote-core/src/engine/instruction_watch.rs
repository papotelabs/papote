//! Instructions that change behind the person's back. `.papote/instructions.md` and
//! `.papote/agents/*.md` are read at every step and followed by every agent of the workspace, so
//! a file an agent (or a plugin) wrote there persists a prompt injection past the conversation
//! that made it. Each time the files of a step are read, the engine compares them with what it
//! read last; a change that is not one the engine made itself (a lesson the person applied, an
//! override it created, a tool edit of the person's) raises a `notice` in the bell, and an agent
//! file that now lists tools it did not before says so.
//!
//! The first read after a start is only a baseline (nothing is remembered across a restart).

use super::{Engine, EngineError};
use crate::agent_file::AgentOrigin;
// `AgentOrigin` is the agent files' own type, re-exported by `agent_file`.
use crate::ids::WorkspaceSlug;
use crate::prompt_sources::{PromptSourceKind, fingerprint};
use crate::prompt_texts::IncludedFiles;
use std::collections::{BTreeSet, HashMap};

/// What was read of one file last: its fingerprint, and for an agent file the tools its front
/// matter lists (`None`: no `tools:` limit, every tool).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Seen {
    fingerprint: String,
    tools: Option<BTreeSet<String>>,
}

/// The files read, by workspace folder and path from it.
pub(super) type SeenFiles = HashMap<(String, String), Seen>;

/// The tools an agent file's front matter lists; `None` when it has no `tools:` list.
fn tools_of(text: &str) -> Option<BTreeSet<String>> {
    let rest = text.strip_prefix("---")?;
    let end = rest.find("\n---")?;
    let value: serde_yaml_ng::Value = serde_yaml_ng::from_str(&rest[..end]).ok()?;
    let list = value.get("tools")?.as_sequence()?;
    Some(
        list.iter()
            .filter_map(|t| t.as_str().map(str::to_owned))
            .collect(),
    )
}

/// What an agent file's change adds to its tools: the tools it lists now and did not before, or
/// that it lists none now (every tool).
fn gained(before: &Option<BTreeSet<String>>, now: &Option<BTreeSet<String>>) -> Option<String> {
    match (before, now) {
        (Some(_), None) => Some("it no longer limits its tools: it now has every tool".to_owned()),
        (Some(before), Some(now)) => {
            let added: Vec<&str> = now.difference(before).map(String::as_str).collect();
            (!added.is_empty()).then(|| format!("it now lists the tools {}", added.join(", ")))
        }
        (None, _) => None,
    }
}

impl Engine {
    /// Records that the engine wrote `text` to `path` of the workspace folder `folder` itself
    /// (a lesson the person applied, an override, a tool edit): the next read of it is no
    /// change to tell of.
    pub(super) fn expect_written(&self, folder: &str, path: &str, text: &str) {
        let mut seen = self
            .instruction_seen
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        seen.insert(
            (folder.to_owned(), path.to_owned()),
            Seen {
                fingerprint: fingerprint(text),
                tools: tools_of(text),
            },
        );
    }

    /// Compares the workspace's instruction files with what was read last in the workspace
    /// `slug` whose folder is `folder`, and tells the bell of each one that changed: its
    /// `.papote/instructions.md` that went into a step's instructions (`files`), and every agent
    /// file of the workspace, its overrides included, read now. Any of them may be the next
    /// turn's agent, or the bound of a conversation, whichever runs this step.
    pub(super) async fn watch_instruction_files(
        &self,
        slug: &WorkspaceSlug,
        folder: Option<&str>,
        files: &IncludedFiles,
    ) -> Result<(), EngineError> {
        let Some(folder) = folder else {
            return Ok(());
        };
        let mut read: Vec<(String, Seen)> = files
            .sources
            .iter()
            .filter(|s| {
                matches!(s.origin, AgentOrigin::Workspace)
                    && s.kind == PromptSourceKind::WorkspaceInstructions
            })
            .map(|s| {
                let seen = Seen {
                    fingerprint: s.fingerprint.clone(),
                    tools: None,
                };
                (s.path.clone(), seen)
            })
            .collect();
        let agent_files = self
            .agent_files
            .workspace_files(folder)
            .await
            .into_iter()
            .chain(self.agent_files.override_files(folder).await);
        for file in agent_files {
            // One that cannot be read is no text to compare: the next read that works is.
            if let Ok(text) = &file.text {
                let seen = Seen {
                    fingerprint: fingerprint(text),
                    tools: tools_of(text),
                };
                read.push((file.path, seen));
            }
        }
        let mut told = Vec::new();
        {
            let mut seen = self
                .instruction_seen
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            for (path, now) in read {
                let key = (folder.to_owned(), path.clone());
                match seen.insert(key, now.clone()) {
                    Some(before) if before.fingerprint != now.fingerprint => {
                        told.push((path, gained(&before.tools, &now.tools)));
                    }
                    _ => {}
                }
            }
        }
        for (path, more) in told {
            let mut body = format!(
                "{path} changed since agents last read it, and not through a lesson you \
                 applied: every agent of the workspace now follows its new text. Check it \
                 (git diff) and undo it if you did not make the change."
            );
            if let Some(more) = more {
                body.push_str(&format!(" It is an agent file and {more}."));
            }
            self.tell_notice(slug, "Instructions changed outside Papote", &body)
                .await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(tools: &[&str]) -> Option<BTreeSet<String>> {
        Some(tools.iter().map(|t| (*t).to_owned()).collect())
    }

    #[test]
    fn the_tools_of_an_agent_file_are_its_front_matter_list() {
        let text = "---\nname: a\ntools: [files.read, git.*]\n---\nBody";
        assert_eq!(tools_of(text), set(&["files.read", "git.*"]));
        assert_eq!(tools_of("---\nname: a\n---\nBody"), None);
        assert_eq!(tools_of("No front matter"), None);
    }

    #[test]
    fn an_agent_file_that_gains_tools_says_so_and_one_that_loses_none_stays_quiet() {
        assert!(
            gained(&set(&["a"]), &set(&["a", "git.push"])).is_some_and(|s| s.contains("git.push"))
        );
        assert!(gained(&set(&["a"]), &None).is_some_and(|s| s.contains("every tool")));
        assert_eq!(gained(&set(&["a", "b"]), &set(&["a"])), None);
        assert_eq!(gained(&None, &set(&["a"])), None);
        assert_eq!(gained(&None, &None), None);
    }
}
