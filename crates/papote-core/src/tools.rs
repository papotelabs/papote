//! Tool names, and the core's own tools: which it offers the model, in a workspace or outside
//! any.
//!
//! Tools are written `<plugin>.<tool>` in Papote and `<plugin>__<tool>` on the wire, since
//! provider APIs accept only `^[a-zA-Z0-9_-]{1,64}$`.

use crate::add_plugin_source::{
    ADD_PLUGIN_SOURCE, ADD_PLUGIN_SOURCE_DESCRIPTION, RELOAD_PLUGIN_SOURCE,
    RELOAD_PLUGIN_SOURCE_DESCRIPTION, add_plugin_source_schema, reload_plugin_source_schema,
};
use crate::agent_defaults_tool::{
    GET_AGENT_DEFAULTS, GET_AGENT_DEFAULTS_DESCRIPTION, SET_AGENT_DEFAULTS,
    SET_AGENT_DEFAULTS_DESCRIPTION, get_agent_defaults_schema, set_agent_defaults_schema,
};
use crate::agents_tool::{LIST_AGENTS, LIST_AGENTS_DESCRIPTION, list_agents_schema};
use crate::ask::{ASK, ASK_DESCRIPTION, ask_schema};
use crate::call_agent::{CALL_AGENT, CALL_AGENT_DESCRIPTION, call_agent_schema};
use crate::confirm::{CONFIRM, CONFIRM_DESCRIPTION, confirm_schema};
use crate::conversation_level_tool::{
    SET_CONVERSATION_LEVEL, SET_CONVERSATION_LEVEL_DESCRIPTION, set_conversation_level_schema,
};
use crate::create_workspace::{
    CREATE_WORKSPACE, CREATE_WORKSPACE_DESCRIPTION, create_workspace_schema,
};
use crate::delete_conversation::{
    DELETE_CONVERSATION, DELETE_CONVERSATION_DESCRIPTION, delete_conversation_schema,
};
use crate::delete_workspace::{
    DELETE_WORKSPACE, DELETE_WORKSPACE_DESCRIPTION, delete_workspace_schema,
};
use crate::edit_conversation::{
    EDIT_CONVERSATION, EDIT_CONVERSATION_DESCRIPTION, edit_conversation_schema,
};
use crate::find_place::{FIND_PLACE, FIND_PLACE_DESCRIPTION, find_place_schema};
use crate::global_settings_tool::{
    GET_GLOBAL_SETTINGS, GET_GLOBAL_SETTINGS_DESCRIPTION, SET_GLOBAL_SETTINGS,
    SET_GLOBAL_SETTINGS_DESCRIPTION, get_global_settings_schema, set_global_settings_schema,
};
use crate::housekeeping::{
    CLOSE, CLOSE_DESCRIPTION, GUIDE, GUIDE_DESCRIPTION, RENAME, RENAME_DESCRIPTION, TAG,
    TAG_DESCRIPTION, close_schema, guide_schema, rename_schema, tag_schema,
};
use crate::link_mcp::{LINK_MCP, LINK_MCP_DESCRIPTION, link_mcp_schema};
use crate::list_conversations::{
    LIST_CONVERSATIONS, LIST_CONVERSATIONS_DESCRIPTION, list_conversations_schema,
};
use crate::notify::{NOTIFY, NOTIFY_DESCRIPTION, notify_schema};
use crate::permission_tools::{
    LIST_PERMISSIONS, LIST_PERMISSIONS_DESCRIPTION, REQUEST_PERMISSION,
    REQUEST_PERMISSION_DESCRIPTION, list_permissions_schema, request_permission_schema,
};
use crate::propose::{PROPOSE_PLUGIN, PROPOSE_PLUGIN_DESCRIPTION, propose_plugin_schema};
use crate::provider::ToolSpec;
use crate::read_activity::{READ_ACTIVITY, READ_ACTIVITY_DESCRIPTION, read_activity_schema};
use crate::request_restart::{
    REQUEST_RESTART, REQUEST_RESTART_DESCRIPTION, request_restart_schema,
};
use crate::request_tool::{REQUEST_TOOL, REQUEST_TOOL_DESCRIPTION, request_tool_schema};
use crate::restart_plugin::{RESTART_PLUGIN, RESTART_PLUGIN_DESCRIPTION, restart_plugin_schema};
use crate::search_plugins::{SEARCH_PLUGINS, SEARCH_PLUGINS_DESCRIPTION, search_plugins_schema};
use crate::security_settings_tool::{
    GET_SECURITY_SETTINGS, GET_SECURITY_SETTINGS_DESCRIPTION, SET_SECURITY_SETTINGS,
    SET_SECURITY_SETTINGS_DESCRIPTION, get_security_settings_schema, set_security_settings_schema,
};
use crate::set_conversation_state::{
    SET_CONVERSATION_STATE, SET_CONVERSATION_STATE_DESCRIPTION, set_conversation_state_schema,
};
use crate::settings_tool::{
    GET_SETTINGS, GET_SETTINGS_DESCRIPTION, SET_SETTINGS, SET_SETTINGS_DESCRIPTION,
    get_settings_schema, set_settings_schema,
};
use crate::show_file::{SHOW_FILE, SHOW_FILE_DESCRIPTION, show_file_schema};
use crate::show_secret::{SHOW_SECRET, SHOW_SECRET_DESCRIPTION, show_secret_schema};
use crate::start_tools::{
    CLOSE_CONVERSATION, CLOSE_CONVERSATION_DESCRIPTION, STOP_CONVERSATION,
    STOP_CONVERSATION_DESCRIPTION, WAIT_CONVERSATION, WAIT_CONVERSATION_DESCRIPTION,
    control_schema, wait_conversation_schema,
};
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

/// Every core tool (`papote.request_restart` aside, [`request_restart_tool`]). No step is
/// offered all of them: [`WORKSPACE_ONLY_TOOLS`] need a workspace, [`OUTSIDE_ONLY_TOOLS`]
/// need none; see [`core_tools_for`].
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
        tool(FIND_PLACE, FIND_PLACE_DESCRIPTION, find_place_schema()),
        tool(SHOW_SECRET, SHOW_SECRET_DESCRIPTION, show_secret_schema()),
        tool(SHOW_FILE, SHOW_FILE_DESCRIPTION, show_file_schema()),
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
        tool(
            ADD_PLUGIN_SOURCE,
            ADD_PLUGIN_SOURCE_DESCRIPTION,
            add_plugin_source_schema(),
        ),
        tool(
            RELOAD_PLUGIN_SOURCE,
            RELOAD_PLUGIN_SOURCE_DESCRIPTION,
            reload_plugin_source_schema(),
        ),
        tool(
            RESTART_PLUGIN,
            RESTART_PLUGIN_DESCRIPTION,
            restart_plugin_schema(),
        ),
        tool(LINK_MCP, LINK_MCP_DESCRIPTION, link_mcp_schema()),
        tool(
            LIST_CONVERSATIONS,
            LIST_CONVERSATIONS_DESCRIPTION,
            list_conversations_schema(),
        ),
        tool(
            READ_ACTIVITY,
            READ_ACTIVITY_DESCRIPTION,
            read_activity_schema(),
        ),
        tool(TAG, TAG_DESCRIPTION, tag_schema()),
        tool(RENAME, RENAME_DESCRIPTION, rename_schema()),
        tool(
            EDIT_CONVERSATION,
            EDIT_CONVERSATION_DESCRIPTION,
            edit_conversation_schema(),
        ),
        tool(
            SET_CONVERSATION_STATE,
            SET_CONVERSATION_STATE_DESCRIPTION,
            set_conversation_state_schema(),
        ),
        tool(
            DELETE_CONVERSATION,
            DELETE_CONVERSATION_DESCRIPTION,
            delete_conversation_schema(),
        ),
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
        tool(
            GET_AGENT_DEFAULTS,
            GET_AGENT_DEFAULTS_DESCRIPTION,
            get_agent_defaults_schema(),
        ),
        tool(
            SET_AGENT_DEFAULTS,
            SET_AGENT_DEFAULTS_DESCRIPTION,
            set_agent_defaults_schema(),
        ),
        tool(
            GET_GLOBAL_SETTINGS,
            GET_GLOBAL_SETTINGS_DESCRIPTION,
            get_global_settings_schema(),
        ),
        tool(
            SET_GLOBAL_SETTINGS,
            SET_GLOBAL_SETTINGS_DESCRIPTION,
            set_global_settings_schema(),
        ),
        tool(
            GET_SECURITY_SETTINGS,
            GET_SECURITY_SETTINGS_DESCRIPTION,
            get_security_settings_schema(),
        ),
        tool(
            SET_SECURITY_SETTINGS,
            SET_SECURITY_SETTINGS_DESCRIPTION,
            set_security_settings_schema(),
        ),
        tool(
            SET_CONVERSATION_LEVEL,
            SET_CONVERSATION_LEVEL_DESCRIPTION,
            set_conversation_level_schema(),
        ),
        tool(
            LIST_PERMISSIONS,
            LIST_PERMISSIONS_DESCRIPTION,
            list_permissions_schema(),
        ),
        tool(
            REQUEST_PERMISSION,
            REQUEST_PERMISSION_DESCRIPTION,
            request_permission_schema(),
        ),
        tool(
            REQUEST_TOOL,
            REQUEST_TOOL_DESCRIPTION,
            request_tool_schema(),
        ),
        tool(LIST_AGENTS, LIST_AGENTS_DESCRIPTION, list_agents_schema()),
        tool(CALL_AGENT, CALL_AGENT_DESCRIPTION, call_agent_schema()),
        tool(
            WAIT_CONVERSATION,
            WAIT_CONVERSATION_DESCRIPTION,
            wait_conversation_schema(),
        ),
        tool(
            STOP_CONVERSATION,
            STOP_CONVERSATION_DESCRIPTION,
            control_schema(),
        ),
        tool(
            CLOSE_CONVERSATION,
            CLOSE_CONVERSATION_DESCRIPTION,
            control_schema(),
        ),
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
    .into_iter()
    .chain(crate::prepared_tools::specs().map(|(n, d, s)| tool(n, d, s)))
    .collect()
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
/// secrets belong to a plugin or a workspace, there is no other agent to call (nor any whose
/// defaults to set: they are a workspace's), no plugin
/// guide, the add-plugin and link-mcp cards add to a workspace, a plugin source is added
/// from, or read again in, a workspace's folder, and a plugin's process runs in a workspace.
/// The security settings tools read and change a workspace's own part too (its changes of a
/// level, Papote's permissions in it), so they are a workspace's as well, and listing the
/// conversations lists a workspace's, as changing or deleting another conversation reaches
/// only a workspace's.
pub const WORKSPACE_ONLY_TOOLS: &[&str] = &[
    LIST_CONVERSATIONS,
    READ_ACTIVITY,
    EDIT_CONVERSATION,
    SET_CONVERSATION_STATE,
    DELETE_CONVERSATION,
    SHOW_SECRET,
    SHOW_FILE,
    CALL_AGENT,
    WAIT_CONVERSATION,
    STOP_CONVERSATION,
    CLOSE_CONVERSATION,
    GUIDE,
    PROPOSE_PLUGIN,
    SEARCH_PLUGINS,
    ADD_PLUGIN_SOURCE,
    RELOAD_PLUGIN_SOURCE,
    RESTART_PLUGIN,
    LINK_MCP,
    GET_SETTINGS,
    SET_SETTINGS,
    GET_AGENT_DEFAULTS,
    SET_AGENT_DEFAULTS,
    GET_SECURITY_SETTINGS,
    SET_SECURITY_SETTINGS,
    LIST_PERMISSIONS,
    REQUEST_PERMISSION,
    REQUEST_TOOL,
    LIST_AGENTS,
    crate::prepared_tools::LIST_PREPARED,
    crate::prepared_tools::SET_PREPARED,
    crate::prepared_tools::DELETE_PREPARED,
];

/// Whether an agent whose file's tool rules are `filter` is offered, and may call, the tool of
/// dotted name `name`. [`FOLLOW_PROPOSE_PLUGIN`] follow `papote.propose_plugin`: they find, or
/// make offered, the ids that tool takes, so an agent allowed to propose may use them, whether
/// or not its file names the newer tools; unless its denylist names them.
/// [`OFFERED_UNLESS_DENIED`] are offered whatever the file's `tools` say, unless denied.
///
/// Only the core's tools of the place are offered ([`core_tools_for`]): outside a workspace
/// there is no `papote.request_tool` to pass, whatever this answers.
pub fn offered_to(filter: &crate::agent_file::ToolFilter, name: &str) -> bool {
    if BY_NAME_ONLY.contains(&name) {
        return filter.allows(name) && filter.names(name);
    }
    filter.allows(name)
        || (OFFERED_UNLESS_DENIED.contains(&name)
            && !filter.denies(name)
            && !filter.withholds(name))
        || (FOLLOW_CALL_AGENT.contains(&name)
            && filter.allows(CALL_AGENT)
            && !filter.denies(name)
            && !filter.denies(CALL_AGENT))
        || (FOLLOW_PROPOSE_PLUGIN.contains(&name)
            && filter.allows(PROPOSE_PLUGIN)
            && !filter.denies(name))
}

/// The core's tools offered only where the agent's file or the conversation names them, never
/// through a glob (`papote.*`, or no `tools` at all): reading another conversation is the
/// teacher's, or given on purpose (wiki: Core tools and cards › `papote.request_tool`), and so
/// is sending a message into one ([`crate::send_message`]), and so is changing the title and
/// tags of one the caller did not start ([`crate::edit_conversation`]), its state
/// ([`crate::set_conversation_state`]), or deleting it ([`crate::delete_conversation`]), and
/// reading or changing the workspace's prepared conversations ([`crate::prepared_tools`]). A
/// called agent has one only when its caller has it too
/// ([`crate::agent_file::ToolFilter::names`]).
pub const BY_NAME_ONLY: &[&str] = &[
    crate::learn::READ_CONVERSATION,
    crate::send_message::SEND_MESSAGE,
    EDIT_CONVERSATION,
    SET_CONVERSATION_STATE,
    DELETE_CONVERSATION,
    crate::prepared_tools::LIST_PREPARED,
    crate::prepared_tools::SET_PREPARED,
    crate::prepared_tools::DELETE_PREPARED,
];

/// The core's tools an agent is offered wherever it may call `papote.call_agent`
/// ([`offered_to`]): listing the conversations, and the tools that control a conversation it
/// started in mode `start` (which refuse any other). The two controls offered by name only
/// ([`BY_NAME_ONLY`]), `papote.send_message` and `papote.read_conversation`, are not here: an
/// agent that may call `papote.call_agent` is served them once it has started a conversation,
/// for the conversations it started ([`STARTED_ONLY`]).
pub const FOLLOW_CALL_AGENT: &[&str] = &[
    LIST_CONVERSATIONS,
    WAIT_CONVERSATION,
    STOP_CONVERSATION,
    CLOSE_CONVERSATION,
];

/// The tools offered by name only that an agent which may call `papote.call_agent` and has
/// started a conversation is served anyway, and may call on a conversation it started alone:
/// `papote.send_message` there is judged as `conversation.child:send` (no card where the level
/// allows it), `papote.read_conversation` there needs no adding. Any other target is refused, unless the agent's file or the conversation names the
/// tool ([`crate::agent_file::ToolFilter::names`]), whose usual rules then stand.
pub const STARTED_ONLY: &[&str] = &[
    crate::send_message::SEND_MESSAGE,
    crate::learn::READ_CONVERSATION,
];

/// The core's tools an agent is offered wherever it may call `papote.propose_plugin`
/// ([`offered_to`]).
pub const FOLLOW_PROPOSE_PLUGIN: &[&str] =
    &[SEARCH_PLUGINS, ADD_PLUGIN_SOURCE, RELOAD_PLUGIN_SOURCE];

/// The core's tools every agent is offered, whether or not its file's `tools` name them
/// ([`offered_to`]): `papote.request_tool` is the way the rules give every agent to a tool its
/// list lacks, so an agent with a fixed list must have it to follow them. It stays out where
/// [`crate::agent_file::ToolFilter::denies`] says so: the file's `disallowedTools` (a glob such
/// as `papote.*` included), the person's removal, or the denial of an agent the run is bounded
/// by (its caller, the agents it was handed over from), so a called agent never has it when its
/// caller does not. What it asks for is still judged by the caller's bound, the level and
/// Always deny, and [`crate::request_tool::NOT_REQUESTABLE`].
pub const OFFERED_UNLESS_DENIED: &[&str] = &[REQUEST_TOOL];

/// The core's tools offered only to a conversation outside any workspace: making a workspace
/// moves the conversation into it, and one already in a workspace cannot move.
pub const OUTSIDE_ONLY_TOOLS: &[&str] = &[CREATE_WORKSPACE];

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
    use serde_json::json;

    #[test]
    fn names_round_trip() {
        assert_eq!(wire_name("papote.ask"), "papote__ask");
        assert_eq!(dotted_name("papote__ask"), "papote.ask");
        assert_eq!(dotted_name("git__push_tags"), "git.push_tags");
    }

    #[test]
    fn an_agent_that_may_call_agents_is_offered_the_tools_that_control_what_it_starts() {
        use crate::agent_file::ToolFilter;
        let file = |tools: &[&str], deny: &[&str]| {
            ToolFilter::new(
                Some(tools.iter().map(|t| (*t).to_owned()).collect()),
                deny.iter().map(|t| (*t).to_owned()).collect(),
            )
        };
        let caller = file(&["papote.call_agent"], &[]);
        for name in FOLLOW_CALL_AGENT {
            assert!(offered_to(&caller, name), "{name}");
            assert!(!offered_to(&file(&["files.read"], &[]), name), "{name}");
        }
        // A tool the file denies by name stays out, and so does one offered by name only.
        let denied = file(&["papote.call_agent"], &[STOP_CONVERSATION]);
        assert!(!offered_to(&denied, STOP_CONVERSATION) && offered_to(&denied, WAIT_CONVERSATION));
        for name in STARTED_ONLY {
            assert!(
                BY_NAME_ONLY.contains(name) && !offered_to(&caller, name),
                "{name}"
            );
        }
        let modes = call_agent_schema()["properties"]["mode"]["enum"].clone();
        assert_eq!(modes, json!(["nested", "handoff", "new", "start"]));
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
                "papote__find_place",
                "papote__tag",
                "papote__rename",
                "papote__close",
                "papote__get_global_settings",
                "papote__set_global_settings",
                "papote__set_conversation_level",
                "papote__create_workspace",
                "papote__delete_workspace"
            ]
        );
        let inside: Vec<String> = core_tools_for(true).into_iter().map(|t| t.name).collect();
        assert_eq!(
            inside.len(),
            43,
            "the ten, the three that control a started conversation, window_console, find_place, show_file, search_plugins, the two plugin source tools, restart_plugin, link_mcp, list_conversations, read_activity, edit_conversation, set_conversation_state, delete_conversation, the two settings tools, the two agent defaults tools, the two global settings tools, the two security settings tools, set_conversation_level, the two permission tools, request_tool, list_agents, delete_workspace and the three prepared conversation tools: {inside:?}"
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
        assert_eq!(inside.len() + outside.len(), core_tools().len() + 12);
    }
}
