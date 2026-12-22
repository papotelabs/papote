//! What Papote ships for its agents to read, as Markdown files people read and edit directly:
//! its own agents beside this module (`assistant.md`, `home.md`, `agent-writer.md`,
//! `settings.md`, `teacher.md`), each a complete agent file (wiki: Agent protocol › The agent
//! file), its rules for every agent (`../rules.md`) and, for every agent of a workspace, how
//! permissions work (`../permissions.md`).
//!
//! The files are compiled in ([`ASSISTANT_FILE`], [`HOME_FILE`], [`AGENT_WRITER_FILE`],
//! [`SETTINGS_FILE`], [`TEACHER_FILE`], [`RULES`], [`PERMISSIONS`]) and the agent files are read with the parser
//! every agent file goes through ([`crate::agent_file::parse`]). Nothing an agent is told is built in code: the description
//! Settings › Agents shows, the instructions, the Teacher's tier and the text an override starts
//! from are these files, verbatim.
//!
//! Each file also has its place in Papote's repository ([`ASSISTANT_SOURCE`], [`HOME_SOURCE`],
//! [`AGENT_WRITER_SOURCE`], [`SETTINGS_SOURCE`], [`TEACHER_SOURCE`], [`RULES_SOURCE`]): a workspace whose folder
//! holds a file there is Papote's source, and the Teacher may then propose a lesson on it
//! ([`crate::learn::lesson::check_target`]); the change ships with the next build.
//!
//! **The agent writer is an ordinary agent that Papote ships.** Every workspace lists it right
//! after the Assistant ([`crate::agent_file::assemble_with`]) under the name [`AGENT_WRITER`],
//! and it runs as its file says: its tier, its effort, its body, and its `tools` as its filter,
//! like a workspace's own agent. A workspace's override replaces all of them, as the Assistant's
//! does. **So is the Settings agent** ([`SETTINGS_AGENT`], `settings.md`), listed right after
//! it: it changes settings for the person through the settings tools its file names.
//!
//! **The Teacher's tools are not taken from its file.** [`crate::learn::teacher_filter`] holds
//! them in code, so no file, shipped or overriding, widens what the Teacher may do; a test keeps
//! the file's lists equal to it, so the file says what is true.
//!
//! **Nor are the Home assistant's.** `home.md` is the Assistant's version for a conversation
//! outside any workspace (Home): the same agent `assistant` to the person, never listed among a
//! workspace's agents. Such a conversation is offered [`crate::tools::core_tools_for`]`(false)`
//! whatever the file's `tools` say; a test keeps the two equal.

use crate::agent_file::{ParsedAgent, parse};
use std::sync::LazyLock;

/// The Assistant's agent file, whole: what Customize first writes as its override.
pub const ASSISTANT_FILE: &str = include_str!("assistant.md");

/// The agent file of the Assistant on Home, whole: what the Assistant runs on in a conversation
/// outside any workspace, in place of [`ASSISTANT_FILE`].
pub const HOME_FILE: &str = include_str!("home.md");

/// The agent writer's agent file, whole: what Customize first writes as its override.
pub const AGENT_WRITER_FILE: &str = include_str!("agent-writer.md");

/// The Settings agent's agent file, whole: what Customize first writes as its override.
pub const SETTINGS_FILE: &str = include_str!("settings.md");

/// The Teacher's agent file, whole: what its override is first written from.
pub const TEACHER_FILE: &str = include_str!("teacher.md");

/// Papote's rules for every agent, layer 1 of the instructions
/// ([`crate::instructions::Layers`]): the text of `rules.md`, trimmed.
pub const RULES: &str = include_str!("../rules.md").trim_ascii();

/// How permissions, approval levels and grants fit together, for every agent of a workspace:
/// the text of `permissions.md`, trimmed, written right after [`RULES`] in a workspace's
/// conversations ([`crate::instructions::Layers::render`]). Not sent outside a workspace, where
/// there is no plugin and none of the tools it names. Every claim in it is held by code
/// ([`crate::permission_items`], [`crate::permission_outcome`]); the tests below keep the kinds,
/// the levels and the tools it names true.
pub const PERMISSIONS: &str = include_str!("../permissions.md").trim_ascii();

/// The agent writer's name, the one a conversation stores and `papote.call_agent` takes: its
/// file's `name` (`agent-writer`) under the core's own id
/// ([`crate::plugin::names::CORE_ID`]), as a plugin's agent is `<plugin>.<name>`. No plugin may
/// take that id ([`crate::plugin::names::RESERVED_IDS`]) and a workspace agent's name has no
/// `.`, so no file of a workspace or of a plugin can be named so.
pub const AGENT_WRITER: &str = "papote.agent-writer";

/// The Settings agent's name, built as [`AGENT_WRITER`] is: its file's `name` (`settings`)
/// under the core's own id, so no file of a workspace or of a plugin can take it.
pub const SETTINGS_AGENT: &str = "papote.settings";

/// Where the Assistant's file is in Papote's repository, from its top, `/`-separated.
pub const ASSISTANT_SOURCE: &str = "crates/papote-core/src/agents/assistant.md";

/// Where the Home assistant's file is in Papote's repository.
pub const HOME_SOURCE: &str = "crates/papote-core/src/agents/home.md";

/// Where the agent writer's file is in Papote's repository.
pub const AGENT_WRITER_SOURCE: &str = "crates/papote-core/src/agents/agent-writer.md";

/// Where the Settings agent's file is in Papote's repository.
pub const SETTINGS_SOURCE: &str = "crates/papote-core/src/agents/settings.md";

/// Where the Teacher's file is in Papote's repository.
pub const TEACHER_SOURCE: &str = "crates/papote-core/src/agents/teacher.md";

/// Where the rules are in Papote's repository. Not an agent file: it has no front matter.
pub const RULES_SOURCE: &str = "crates/papote-core/src/rules.md";

/// Every shipped file's place in Papote's repository.
pub const SOURCES: [&str; 6] = [
    RULES_SOURCE,
    ASSISTANT_SOURCE,
    HOME_SOURCE,
    AGENT_WRITER_SOURCE,
    SETTINGS_SOURCE,
    TEACHER_SOURCE,
];

static ASSISTANT: LazyLock<ParsedAgent> = LazyLock::new(|| shipped(ASSISTANT_FILE, "assistant"));
static HOME: LazyLock<ParsedAgent> = LazyLock::new(|| shipped(HOME_FILE, "home"));
static AGENT_WRITER_PARSED: LazyLock<ParsedAgent> =
    LazyLock::new(|| shipped(AGENT_WRITER_FILE, "agent-writer"));
static SETTINGS_PARSED: LazyLock<ParsedAgent> =
    LazyLock::new(|| shipped(SETTINGS_FILE, "settings"));
static TEACHER: LazyLock<ParsedAgent> = LazyLock::new(|| shipped(TEACHER_FILE, "teacher"));

/// The Assistant's file, parsed: its description and its body, the Assistant's own instructions
/// (layer 4). The body is fixed text, so the prompt of an Assistant conversation stays the same
/// from step to step for the provider's cache.
pub fn assistant() -> &'static ParsedAgent {
    &ASSISTANT
}

/// The Home assistant's file, parsed: its body is layer 4 of a conversation outside any
/// workspace whose agent is the Assistant. Its `tools` are what
/// [`crate::tools::core_tools_for`]`(false)` offers there, never read from here to run it.
pub fn home() -> &'static ParsedAgent {
    &HOME
}

/// The agent writer's file, parsed: its description, tier, effort, `tools` (its filter, read
/// from here to run it) and its body. Its [`ParsedAgent::name`] is the file's bare
/// `agent-writer`; the agent is listed and called as [`AGENT_WRITER`].
pub fn agent_writer() -> &'static ParsedAgent {
    &AGENT_WRITER_PARSED
}

/// The Settings agent's file, parsed: its description, tier, effort, `tools` (its filter, read
/// from here to run it) and its body. Its [`ParsedAgent::name`] is the file's bare `settings`;
/// the agent is listed and called as [`SETTINGS_AGENT`].
pub fn settings() -> &'static ParsedAgent {
    &SETTINGS_PARSED
}

/// The Teacher's file, parsed: its tier and its body, the Teacher's built-in instructions. Its
/// tool lists are what [`crate::learn::teacher_filter`] holds, never read from here to run it.
pub fn teacher() -> &'static ParsedAgent {
    &TEACHER
}

/// The shipped file of Papote's own agent `name` (`assistant`, `papote.agent-writer`,
/// `papote.settings`, `papote.teacher`), whole.
pub fn file_of(name: &str) -> Option<&'static str> {
    match name {
        crate::choice::ASSISTANT => Some(ASSISTANT_FILE),
        AGENT_WRITER => Some(AGENT_WRITER_FILE),
        SETTINGS_AGENT => Some(SETTINGS_FILE),
        crate::learn::TEACHER => Some(TEACHER_FILE),
        _ => None,
    }
}

/// Where the shipped file of Papote's own agent `name` is in Papote's repository
/// ([`file_of`]'s file): the path a lesson on it names where the workspace is Papote's source.
pub fn source_of(name: &str) -> Option<&'static str> {
    match name {
        crate::choice::ASSISTANT => Some(ASSISTANT_SOURCE),
        AGENT_WRITER => Some(AGENT_WRITER_SOURCE),
        SETTINGS_AGENT => Some(SETTINGS_SOURCE),
        crate::learn::TEACHER => Some(TEACHER_SOURCE),
        _ => None,
    }
}

/// A shipped file parsed. The tests hold that each one loads; were one broken all the same, the
/// agent would run on the file's whole text under `name`, with no model or tools of its own,
/// rather than stop Papote.
fn shipped(text: &str, name: &str) -> ParsedAgent {
    parse(text).unwrap_or_else(|_| ParsedAgent {
        name: name.to_owned(),
        description: String::new(),
        model: None,
        effort: None,
        tools: None,
        disallowed_tools: Vec::new(),
        ignored_model: None,
        ignored: Vec::new(),
        unmapped_tools: Vec::new(),
        body: text.trim().to_owned(),
    })
}

#[cfg(test)]
mod settings_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_file::{AgentModel, Tier, ToolFilter};
    use crate::learn::teacher_filter;

    #[test]
    fn each_shipped_agent_file_loads_whole_with_nothing_ignored() {
        for (text, name) in [
            (ASSISTANT_FILE, "assistant"),
            (HOME_FILE, "home"),
            (AGENT_WRITER_FILE, "agent-writer"),
            (SETTINGS_FILE, "settings"),
            (TEACHER_FILE, "teacher"),
        ] {
            let p = parse(text).unwrap_or_else(|e| panic!("{name}: {}", e.message));
            assert_eq!(p.name, name);
            assert!(!p.description.is_empty() && !p.body.is_empty(), "{name}");
            assert!(p.ignored.is_empty(), "{name}: {:?}", p.ignored);
            assert!(
                p.unmapped_tools.is_empty(),
                "{name}: {:?}",
                p.unmapped_tools
            );
            assert_eq!(p.ignored_model, None, "{name}");
        }
        assert_eq!(assistant(), &parse(ASSISTANT_FILE).unwrap());
        assert_eq!(home(), &parse(HOME_FILE).unwrap());
        assert_eq!(agent_writer(), &parse(AGENT_WRITER_FILE).unwrap());
        assert_eq!(settings(), &parse(SETTINGS_FILE).unwrap());
        assert_eq!(teacher(), &parse(TEACHER_FILE).unwrap());
        assert_eq!(file_of("assistant"), Some(ASSISTANT_FILE));
        assert_eq!(file_of("papote.agent-writer"), Some(AGENT_WRITER_FILE));
        assert_eq!(file_of("papote.settings"), Some(SETTINGS_FILE));
        assert_eq!(file_of("settings"), None, "by its full name only");
        assert_eq!(file_of("papote.teacher"), Some(TEACHER_FILE));
        assert_eq!(file_of("reviewer"), None);
        // The agent writer goes by its full name only.
        assert_eq!(file_of("agent-writer"), None);
        // The Home file is the Assistant's outside a workspace, never an agent of its own to
        // customize: no workspace lists it, so nothing asks for it by name.
        assert_eq!(file_of("home"), None);
    }

    #[test]
    fn each_own_agent_has_its_source_among_the_shipped_files() {
        for (name, source) in [
            ("assistant", ASSISTANT_SOURCE),
            (AGENT_WRITER, AGENT_WRITER_SOURCE),
            (SETTINGS_AGENT, SETTINGS_SOURCE),
            ("papote.teacher", TEACHER_SOURCE),
        ] {
            assert_eq!(source_of(name), Some(source));
            assert!(SOURCES.contains(&source), "{source}");
            assert!(file_of(name).is_some(), "{name}");
        }
        assert_eq!(source_of("home"), None);
        assert_eq!(source_of("reviewer"), None);
        assert_eq!(
            AGENT_WRITER_SOURCE,
            "crates/papote-core/src/agents/agent-writer.md"
        );
    }

    #[test]
    fn the_assistant_has_every_tool_and_inherits_its_model() {
        let a = assistant();
        assert!(a.body.starts_with("You are the Assistant of Papote."));
        // Its two jobs, and the tools they go through.
        for said in [
            "conversational",
            "triage",
            "papote__list_agents",
            "papote__call_agent",
        ] {
            assert!(a.body.contains(said), "{said}");
        }
        assert_eq!(
            (a.model.as_ref(), a.effort, a.tools.as_ref()),
            (None, None, None)
        );
        assert!(a.disallowed_tools.is_empty());
    }

    /// The agent writer is its file: the best tier, a high effort, and the tools it lists, each
    /// core one being a tool a workspace's conversation is offered. Its name is the file's
    /// under the core's id, which no plugin may take.
    #[test]
    fn the_agent_writers_file_names_its_name_tier_effort_and_tools() {
        use crate::plugin::names::{CORE_ID, PluginId};
        let w = agent_writer();
        assert_eq!(AGENT_WRITER, format!("{CORE_ID}.{}", w.name));
        assert!(PluginId::parse(CORE_ID).is_err(), "reserved");
        assert_eq!(w.model, Some(AgentModel::Tier { tier: Tier::Best }));
        assert_eq!(w.effort, Some(crate::choice::Effort::High));
        assert!(w.body.starts_with("You are Papote's agent writer."));
        assert!(w.body.contains(AGENT_WRITER), "it names its own override");

        let tools = w.tools.as_ref().expect("it lists its tools");
        let core: Vec<String> = crate::tools::core_tools_for(true)
            .iter()
            .map(|t| crate::tools::dotted_name(&t.name))
            .collect();
        for name in tools.iter().filter(|n| n.starts_with("papote.")) {
            assert!(core.contains(name), "{name} is no core tool of a workspace");
        }
        let filter = ToolFilter::new(w.tools.clone(), w.disallowed_tools.clone());
        for name in [
            "files.read",
            "files.write",
            "git.diff",
            "papote.list_agents",
            "papote.guide",
            "papote.propose_plugin",
            "papote.ask",
        ] {
            assert!(filter.allows(name), "{name}");
        }
        for name in [
            "git.commit",
            "git.push",
            "papote.run_trimmed",
            "papote.call_agent",
            "papote.set_settings",
            "papote.read_conversation",
            "terminal.run",
        ] {
            assert!(!filter.allows(name), "{name}");
        }
    }

    /// The file says what the code holds: its `tools` are the core tools a conversation outside
    /// any workspace is offered, name for name and in their order, so reading the file tells
    /// the truth and editing one without the other fails here.
    #[test]
    fn the_home_files_tools_are_the_core_tools_offered_outside_a_workspace() {
        let h = home();
        let offered: Vec<String> = crate::tools::core_tools_for(false)
            .iter()
            .map(|t| crate::tools::dotted_name(&t.name))
            .collect();
        assert_eq!(h.tools.as_ref(), Some(&offered));
        assert!(h.body.contains("## Be conversational"));
        assert!(h.disallowed_tools.is_empty());
        // It names no model nor effort: a new conversation takes the Assistant's, on Home too
        // (`Engine::create_conversation`), so one named here would be read by nothing.
        assert_eq!((h.model.as_ref(), h.effort), (None, None));
        assert!(
            h.body
                .starts_with("You are the Assistant of Papote, on its Home page.")
        );
    }

    #[test]
    fn the_teachers_file_names_the_best_tier() {
        let t = teacher();
        assert_eq!(t.model, Some(AgentModel::Tier { tier: Tier::Best }));
        assert!(t.body.starts_with("You are the Teacher of Papote."));
        assert!(t.body.contains("- Two good lessons beat ten weak ones."));
        assert_eq!(
            t.body
                .matches("- Keep .papote/instructions.md general")
                .count(),
            1
        );
        // It names each place a lesson may go.
        let places = [".papote/agents/overrides/papote.teacher.md"]
            .into_iter()
            .chain(SOURCES);
        for place in places {
            assert!(t.body.contains(place), "{place}");
        }
    }

    /// The file says what the code holds: its lists are [`teacher_filter`]'s, name for name, so
    /// reading the file tells the truth and editing one without the other fails here.
    #[test]
    fn the_teachers_file_and_its_filter_in_code_agree() {
        let t = teacher();
        let file = crate::agent_file::ToolFilter::new(t.tools.clone(), t.disallowed_tools.clone());
        assert_eq!(file, teacher_filter());
        assert!(t.tools.as_ref().is_some_and(|tools| !tools.is_empty()));
    }

    /// An override is first written from the file and a lesson then edits it, which the size
    /// cap refuses once a file is over it: the seed must fit the default cap with room to add.
    #[test]
    fn the_teachers_file_leaves_room_under_the_default_cap() {
        let cap = crate::conversation::WorkspaceSettings::default().instructions_max_bytes;
        assert!(
            TEACHER_FILE.len() + 512 <= cap as usize,
            "{} bytes of {cap}",
            TEACHER_FILE.len()
        );
    }

    #[test]
    fn the_rules_are_the_files_text_trimmed() {
        assert!(RULES.starts_with("You are working with one person."));
        assert_eq!(RULES, RULES.trim());
        assert!(!RULES.starts_with("---"), "not an agent file");
    }

    /// The permissions text names what the code has: each kind a plugin may be granted and
    /// `tool`, Papote's four levels by their names, and the tools it sends the agent to, each a
    /// tool a workspace's conversation is offered.
    #[test]
    fn the_permissions_text_names_the_kinds_the_levels_and_the_tools() {
        use crate::permission_items::{Kind, Preset};
        assert!(PERMISSIONS.starts_with("## Permissions\n"));
        assert_eq!(PERMISSIONS, PERMISSIONS.trim());
        for kind in [
            Kind::Program,
            Kind::FilesRead,
            Kind::FilesWrite,
            Kind::FilesCache,
            Kind::Network,
            Kind::Page,
            Kind::Embed,
            Kind::Secret,
            Kind::Account,
            Kind::Capability,
            Kind::Tool,
        ] {
            assert!(PERMISSIONS.contains(&format!("`{kind}`")), "{kind}");
        }
        for preset in Preset::ALL {
            assert!(PERMISSIONS.contains(preset.name()), "{}", preset.name());
        }
        let offered: Vec<String> = crate::tools::core_tools_for(true)
            .into_iter()
            .map(|t| t.name)
            .collect();
        for tool in [
            crate::permission_tools::LIST_PERMISSIONS,
            crate::permission_tools::REQUEST_PERMISSION,
            crate::restart_plugin::RESTART_PLUGIN,
            crate::add_plugin_source::RELOAD_PLUGIN_SOURCE,
            crate::housekeeping::GUIDE,
        ] {
            let wire = crate::tools::wire_name(tool);
            assert!(PERMISSIONS.contains(&wire), "{wire}");
            assert!(offered.contains(&wire), "{wire} is offered in a workspace");
        }
        for said in [
            "\"power\": true",
            "Read papote__guide with plugin `papote` before writing or changing a plugin.",
            "Never work around a refusal",
            "When another agent called you",
            "only when the request was refused by your level or the item is blocked",
            "Papote itself has no permissions",
            "Always deny",
            "Autonomy: your approval level also says how much autonomy the person wants.",
            "This spares the person cards, not questions",
            "It is never a way around a refusal",
        ] {
            assert!(PERMISSIONS.contains(said), "{said}");
        }
    }

    /// The sizes the permissions text gives are the shipped table's: a row or a kind's size
    /// changed without the text fails here.
    #[test]
    fn the_permissions_text_gives_the_sizes_the_shipped_table_rates() {
        use crate::permission_items::{Item, RiskSizes, Size};
        let sizes = RiskSizes::shipped();
        for (item, size) in [
            ("program:cargo", Size::Large),
            ("program:git.exe", Size::Large),
            ("program:ffmpeg", Size::Medium),
            ("program:bash", Size::Large),
            ("program:python", Size::Large),
            ("program:docker", Size::Large),
            ("program:kubectl", Size::Large),
            ("program:ssh", Size::Large),
            ("program:sudo", Size::Large),
            ("program:*", Size::Large),
            ("files.read:${workspace}", Size::Small),
            ("files.cache:${cache}/x", Size::Small),
            ("files.write:${workspace}/out", Size::Medium),
            ("files.write:${data}/x", Size::Medium),
            ("files.write:${cache}/x", Size::Medium),
            ("files.write:${home}/x", Size::Large),
            ("network:https://quay.io", Size::Small),
            ("network:https://*.docker.io", Size::Large),
            ("page:https://github.com", Size::Small),
            ("page:*", Size::Large),
            ("embed:http://localhost:8766", Size::Small),
            ("embed:http://localhost:*", Size::Large),
            ("secret:git/token", Size::Medium),
            ("capability:terminal", Size::Large),
            ("capability:run", Size::Large),
            ("capability:browser", Size::Large),
            ("capability:clipboard.write", Size::Small),
            ("capability:capture.window", Size::Small),
            ("capability:conversations.read", Size::Small),
            ("tool:git.push", Size::Small),
        ] {
            let parsed = Item::parse(item).unwrap_or_else(|e| panic!("{item}: {e}"));
            assert_eq!(sizes.size_of(&parsed), size, "{item}");
        }
    }
}
