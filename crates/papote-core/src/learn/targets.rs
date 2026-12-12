//! The files a lesson may edit in one workspace (wiki: Learning from conversations › What it
//! may write), and how a plugin's agent file becomes one.
//!
//! `.papote/instructions.md` and the Teacher's own override always are. The rest depends on the
//! workspace, and the engine reads it each time it is asked ([`LessonTargets`]):
//!
//! - the workspace's own agent files that load (`.papote/agents/<name>.md`);
//! - **a plugin's agent file, at its source**: only for a plugin read from a local folder
//!   ([`crate::plugin::PluginHost::source_folder`]) that is the workspace's folder or lies
//!   inside it, as in Papote's own repository (`plugins/<id>/`) or a plugin developed in
//!   `.papote/plugin`. The lesson then ships with the plugin. An installed plugin's file is
//!   never a target: its next update would overwrite it;
//! - **Papote's own shipped files** ([`crate::agents::SOURCES`]), only when the workspace's
//!   folder holds them at their repository path: the workspace is Papote's source, and the
//!   lesson ships with the next build.
//!
//! Lexical: nothing here reads the disk. The server's file port checks each path again, on the
//! disk, before it reads or writes it.

use crate::add_plugin_source::inside;
use crate::agent_file::AGENTS_DIR;
use crate::plugin::names::check_relative_path;
use std::collections::BTreeMap;
use std::path::{Component, Path};

/// The files a lesson may edit in one workspace, besides `.papote/instructions.md` and the
/// Teacher's override, which always are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LessonTargets {
    /// The workspace's own agent files that load, relative to its folder.
    pub workspace_agents: Vec<String>,
    /// Papote's own shipped files the workspace's folder holds at their repository path
    /// ([`crate::agents::SOURCES`]); empty unless the workspace is Papote's source.
    pub own: Vec<&'static str>,
    /// Each loaded plugin agent (`git.engineer`) whose plugin is read from a local folder
    /// inside the workspace's, with its file's path relative to the workspace's folder
    /// (`plugins/git/agents/engineer.md`).
    pub plugin_agents: BTreeMap<String, String>,
}

impl LessonTargets {
    /// Whether `target` is one of these files.
    pub fn holds(&self, target: &str) -> bool {
        self.workspace_agents.iter().any(|p| p == target)
            || self.holds_own(target)
            || self.plugin_agents.values().any(|p| p == target)
    }

    /// Whether `path` is one of Papote's own shipped files and the workspace holds it.
    pub fn holds_own(&self, path: &str) -> bool {
        self.own.contains(&path)
    }

    /// The file of plugin agent `name`, when a lesson may edit it.
    pub fn plugin_agent(&self, name: &str) -> Option<&str> {
        self.plugin_agents.get(name).map(String::as_str)
    }
}

/// The path, relative to the workspace's `folder`, of the file `path` of a plugin read from the
/// local folder `dir` (`path` relative to `dir`, as
/// [`crate::plugin::PluginHost::agent_files`] gives it): `Some` only when `dir` is `folder` or
/// lies inside it, folder by folder, regardless of letter case on Windows.
///
/// A path that names a parent folder anywhere, or a file under the workspace's own
/// [`AGENTS_DIR`] (those have their own rules: a workspace agent, an override), gives `None`.
pub fn plugin_file_target(folder: &Path, dir: &Path, path: &str) -> Option<String> {
    let root = plugin_folder_in(folder, dir)?;
    let path = path.strip_prefix("./").unwrap_or(path);
    let target = match root.is_empty() {
        true => path.to_owned(),
        false => format!("{root}/{path}"),
    };
    // Letter case aside: on Windows `.Papote/agents` is the same folder.
    let reserved = target
        .to_ascii_lowercase()
        .starts_with(&format!("{AGENTS_DIR}/"));
    (check_relative_path(&target).is_ok() && !reserved).then_some(target)
}

/// The plugin folder `dir` from the workspace's `folder`, `/`-separated (`plugins/git`); empty
/// when it is `folder` itself. `None` when `dir` is not `folder` nor inside it, or when either
/// names a parent folder on the way (nothing is resolved here).
pub fn plugin_folder_in(folder: &Path, dir: &Path) -> Option<String> {
    let plain = |c: Component<'_>| !matches!(c, Component::ParentDir | Component::CurDir);
    if !folder.components().all(plain) || !inside(dir, folder) {
        return None;
    }
    let mut parts = Vec::new();
    for part in dir.components().skip(folder.components().count()) {
        match part {
            Component::Normal(name) => parts.push(name.to_str()?),
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn target(folder: &str, dir: &[&str], path: &str) -> Option<String> {
        let folder = PathBuf::from(folder);
        let dir = dir.iter().fold(folder.clone(), |at, part| at.join(part));
        plugin_file_target(&folder, &dir, path)
    }

    #[test]
    fn a_plugin_inside_the_workspace_gives_a_path_from_its_folder() {
        let ws = "/home/me/papote";
        assert_eq!(
            target(ws, &["plugins", "git"], "agents/engineer.md").as_deref(),
            Some("plugins/git/agents/engineer.md")
        );
        assert_eq!(
            target(ws, &[".papote", "plugin"], "agents/a.md").as_deref(),
            Some(".papote/plugin/agents/a.md")
        );
        // The workspace's folder is the plugin's own.
        assert_eq!(
            target(ws, &[], "./agents/a.md").as_deref(),
            Some("agents/a.md")
        );
    }

    #[test]
    fn a_plugin_outside_the_workspace_gives_none() {
        let ws = Path::new("/home/me/papote");
        for dir in ["/home/me/other/git", "/home/me", "/home/me/papote-2/git"] {
            let found = plugin_file_target(ws, Path::new(dir), "agents/a.md");
            assert_eq!(found, None, "{dir}");
        }
    }

    #[test]
    fn a_path_that_climbs_or_reaches_the_workspaces_own_agents_gives_none() {
        let ws = "/home/me/papote";
        for path in ["../a.md", "agents/../../a.md", "/etc/a.md", "", "a\\b.md"] {
            assert_eq!(target(ws, &["plugins", "git"], path), None, "{path:?}");
        }
        assert_eq!(target(ws, &["plugins", "..", "x"], "agents/a.md"), None);
        assert_eq!(target("/home/me/../papote", &["p"], "agents/a.md"), None);
        // A plugin at the workspace's top cannot pass a file of `.papote/agents` as its own.
        assert_eq!(target(ws, &[], ".papote/agents/reviewer.md"), None);
        assert_eq!(target(ws, &[".papote"], "agents/overrides/x.md"), None);
        assert_eq!(target(ws, &[".Papote"], "agents/overrides/x.md"), None);
        assert_eq!(
            target(ws, &[".papote", "agents"], "x.md"),
            None,
            "a plugin folder there"
        );
    }

    #[test]
    fn the_targets_hold_each_kind() {
        let t = LessonTargets {
            workspace_agents: vec![".papote/agents/reviewer.md".into()],
            own: vec![crate::agents::RULES_SOURCE],
            plugin_agents: [(
                "git.engineer".to_owned(),
                "plugins/git/agents/engineer.md".to_owned(),
            )]
            .into(),
        };
        assert!(t.holds(".papote/agents/reviewer.md"));
        assert!(t.holds(crate::agents::RULES_SOURCE));
        assert!(t.holds("plugins/git/agents/engineer.md"));
        assert!(
            !t.holds(crate::agents::TEACHER_SOURCE),
            "not in this folder"
        );
        assert!(!t.holds("plugins/git/plugin.json"));
        assert_eq!(
            t.plugin_agent("git.engineer"),
            Some("plugins/git/agents/engineer.md")
        );
        assert_eq!(t.plugin_agent("docker.engineer"), None);
        assert!(!LessonTargets::default().holds(crate::agents::RULES_SOURCE));
    }
}
