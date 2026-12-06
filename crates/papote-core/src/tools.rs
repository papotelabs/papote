//! Tool names and the tools the core offers the model in Slice 1.
//!
//! Tools are written `<plugin>.<tool>` in Papote and `<plugin>__<tool>` on the wire, since
//! provider APIs accept only `^[a-zA-Z0-9_-]{1,64}$`.

use crate::agents_tool::{LIST_AGENTS, LIST_AGENTS_DESCRIPTION, list_agents_schema};
use crate::ask::{ASK, ASK_DESCRIPTION, ask_schema};
use crate::call_agent::{CALL_AGENT, CALL_AGENT_DESCRIPTION, call_agent_schema};
use crate::confirm::{CONFIRM, CONFIRM_DESCRIPTION, confirm_schema};
use crate::create_workspace::{
    CREATE_WORKSPACE, CREATE_WORKSPACE_DESCRIPTION, create_workspace_schema,
};
use crate::delete_workspace::{
    DELETE_WORKSPACE, DELETE_WORKSPACE_DESCRIPTION, delete_workspace_schema,
};
use crate::housekeeping::{
    CLOSE, CLOSE_DESCRIPTION, GUIDE, GUIDE_DESCRIPTION, RENAME, RENAME_DESCRIPTION, TAG,
    TAG_DESCRIPTION, close_schema, guide_schema, rename_schema, tag_schema,
};
use crate::notify::{NOTIFY, NOTIFY_DESCRIPTION, notify_schema};
use crate::propose::{PROPOSE_PLUGIN, PROPOSE_PLUGIN_DESCRIPTION, propose_plugin_schema};
use crate::provider::ToolSpec;
use crate::request_restart::{
    REQUEST_RESTART, REQUEST_RESTART_DESCRIPTION, request_restart_schema,
};
use crate::search_plugins::{SEARCH_PLUGINS, SEARCH_PLUGINS_DESCRIPTION, search_plugins_schema};
use crate::settings_tool::{
    GET_SETTINGS, GET_SETTINGS_DESCRIPTION, SET_SETTINGS, SET_SETTINGS_DESCRIPTION,
    get_settings_schema, set_settings_schema,
};
use crate::show_secret::{SHOW_SECRET, SHOW_SECRET_DESCRIPTION, show_secret_schema};
use crate::window_console_tool::{
    WINDOW_CONSOLE, WINDOW_CONSOLE_DESCRIPTION, window_console_schema,
};

/// `papote.ask` → `papote__ask`.
pub fn wire_name(dotted: &str) -> String {
    dotted.replacen('.', "__", 1)
}

/// `papote__ask` → `papote.ask`. A name without `__` is kept as is (and is then unknown).
pub fn dotted_name(wire: &str) -> String {
    wire.replacen("__", ".", 1)
}

/// The core's tools: the ten, `delete_workspace` (offered everywhere), and outside them the two
/// settings tools, `list_agents` and `create_workspace`. No step is offered all of them: see [`core_tools_for`].
pub fn core_tools() -> Vec<ToolSpec> {
    let tool = |name: &str, description: &str, input_schema| ToolSpec {
        name: wire_name(name),
        description: description.to_owned(),
        input_schema,
    };
    vec![
        tool(ASK, ASK_DESCRIPTION, ask_schema()),
        tool(CONFIRM, CONFIRM_DESCRIPTION, confirm_schema()),
        tool(NOTIFY, NOTIFY_DESCRIPTION, notify_schema()),
        tool(
            WINDOW_CONSOLE,
            WINDOW_CONSOLE_DESCRIPTION,
            window_console_schema(),
        ),
        tool(SHOW_SECRET, SHOW_SECRET_DESCRIPTION, show_secret_schema()),
        tool(GUIDE, GUIDE_DESCRIPTION, guide_schema()),
        tool(
            PROPOSE_PLUGIN,
            PROPOSE_PLUGIN_DESCRIPTION,
            propose_plugin_schema(),
        ),
        tool(
            SEARCH_PLUGINS,
            SEARCH_PLUGINS_DESCRIPTION,
            search_plugins_schema(),
        ),
        tool(TAG, TAG_DESCRIPTION, tag_schema()),
        tool(RENAME, RENAME_DESCRIPTION, rename_schema()),
        tool(CLOSE, CLOSE_DESCRIPTION, close_schema()),
        tool(
            GET_SETTINGS,
            GET_SETTINGS_DESCRIPTION,
            get_settings_schema(),
        ),
        tool(
            SET_SETTINGS,
            SET_SETTINGS_DESCRIPTION,
            set_settings_schema(),
        ),
        tool(LIST_AGENTS, LIST_AGENTS_DESCRIPTION, list_agents_schema()),
        tool(CALL_AGENT, CALL_AGENT_DESCRIPTION, call_agent_schema()),
        tool(
            CREATE_WORKSPACE,
            CREATE_WORKSPACE_DESCRIPTION,
            create_workspace_schema(),
        ),
        tool(
            DELETE_WORKSPACE,
            DELETE_WORKSPACE_DESCRIPTION,
            delete_workspace_schema(),
        ),
    ]
}

/// `papote.request_restart`, offered besides [`core_tools`] only while Papote runs in its dev
/// loop ([`crate::engine::Engine::with_dev_loop`]).
pub fn request_restart_tool() -> ToolSpec {
    ToolSpec {
        name: wire_name(REQUEST_RESTART),
        description: REQUEST_RESTART_DESCRIPTION.to_owned(),
        input_schema: request_restart_schema(),
    }
}

/// The core's tools that need a workspace, so are not offered to a conversation outside any:
/// secrets belong to a plugin or a workspace, there is no other agent to call, no plugin
/// guide, and the add-plugin card adds to a workspace.
pub const WORKSPACE_ONLY_TOOLS: &[&str] = &[
    "papote.show_secret",
    "papote.call_agent",
    "papote.guide",
    "papote.propose_plugin",
    "papote.search_plugins",
    "papote.get_settings",
    "papote.set_settings",
    "papote.list_agents",
];

/// Whether an agent whose file's tool rules are `filter` is offered, and may call, the tool of
/// dotted name `name`. `papote.search_plugins` follows `papote.propose_plugin`: it finds the
/// ids that tool takes, so an agent allowed to propose may search, whether or not its file
/// names the newer tool.
pub fn offered_to(filter: &crate::agent_file::ToolFilter, name: &str) -> bool {
    filter.allows(name) || (name == SEARCH_PLUGINS && filter.allows(PROPOSE_PLUGIN))
}

/// The core's tools offered only to a conversation outside any workspace: making a workspace
/// moves the conversation into it, and one already in a workspace cannot move.
pub const OUTSIDE_ONLY_TOOLS: &[&str] = &["papote.create_workspace"];

/// The core's tools for a step: [`core_tools`] without [`OUTSIDE_ONLY_TOOLS`] in a workspace,
/// without [`WORKSPACE_ONLY_TOOLS`] outside any.
pub fn core_tools_for(in_workspace: bool) -> Vec<ToolSpec> {
    let left_out = if in_workspace {
        OUTSIDE_ONLY_TOOLS
    } else {
        WORKSPACE_ONLY_TOOLS
    };
    let mut tools = core_tools();
    tools.retain(|t| !left_out.contains(&dotted_name(&t.name).as_str()));
    tools
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        assert_eq!(wire_name("papote.ask"), "papote__ask");
        assert_eq!(dotted_name("papote__ask"), "papote.ask");
        assert_eq!(dotted_name("git__push_tags"), "git.push_tags");
    }

    #[test]
    fn outside_a_workspace_keeps_ask_and_drops_workspace_tools() {
        let outside: Vec<String> = core_tools_for(false).into_iter().map(|t| t.name).collect();
        assert_eq!(
            outside,
            [
                "papote__ask",
                "papote__confirm",
                "papote__notify",
                "papote__window_console",
                "papote__tag",
                "papote__rename",
                "papote__close",
                "papote__create_workspace",
                "papote__delete_workspace"
            ]
        );
        let inside: Vec<String> = core_tools_for(true).into_iter().map(|t| t.name).collect();
        assert_eq!(
            inside.len(),
            16,
            "the ten, window_console, search_plugins, the two settings tools, list_agents and delete_workspace: {inside:?}"
        );
        for t in core_tools() {
            assert_eq!(t.input_schema["type"], "object", "{}", t.name);
            assert_eq!(t.input_schema["additionalProperties"], false, "{}", t.name);
        }
        for name in WORKSPACE_ONLY_TOOLS {
            assert!(!outside.contains(&wire_name(name)), "{name}");
            assert!(inside.contains(&wire_name(name)), "{name}");
        }
        for name in OUTSIDE_ONLY_TOOLS {
            assert!(outside.contains(&wire_name(name)), "{name}");
            assert!(!inside.contains(&wire_name(name)), "{name}");
        }
        // Every core tool is offered on one side or the other.
        assert_eq!(inside.len() + outside.len(), core_tools().len() + 8);
    }
}
