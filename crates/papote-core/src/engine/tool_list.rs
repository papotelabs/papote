//! The tools a conversation's place has (wiki: Agent protocol › Tools of a conversation): the
//! list a step's offer is cut from ([`Engine::tools_for`], by [`Engine::tools_split`]), what
//! `papote.request_tool` and the person may add from, and what a tool's size and the level's
//! answer for it are.

use super::Engine;
use super::drive::Run;
use crate::agent_file::mark_deferred;
use crate::conversation::Conversation;
use crate::learn::TEACHER;
use crate::link::snapshot::LinkSnapshot;
use crate::link_mcp::LINK_MCP;
use crate::permission_items::{
    Act, ApprovalLevel, Item, Kind, Matched, RiskSizes, Size, State, locked_rules,
};
use crate::plugin::permissions::HostOs;
use crate::provider::ToolSpec;
use crate::tool_gate::{CallGate, call_gate};
use crate::tools::{STARTED_ONLY, core_tools_for, dotted_name, offered_to};

/// What a level answers for a tool: each call of it, by the act the engine judges it by
/// ([`call_gate`]: `tool:<tool>` at the tool's size for a plugin's or a link's tool, a core
/// tool's own act, its own card, or nothing), and adding it to a conversation
/// (`tool.add:<tool>`, at the tool's size).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ToolStanding {
    pub size: Size,
    /// Deny only where every call is refused; [`State::Ask`] for a card the person always
    /// gets, [`State::Allow`] for a tool the level does not judge.
    pub call: State,
    pub gate: CallGate,
    pub add: State,
}

impl Engine {
    /// Every tool `run`'s conversation could have where it runs, before its agent's tools are
    /// applied ([`Engine::tools_in`]), the links being those its turn took.
    pub(super) async fn tools_here(&self, run: &Run) -> Vec<ToolSpec> {
        let links = match &run.conv.workspace {
            Some(_) => Some(self.turn_links(run).await),
            None => None,
        };
        self.tools_in(&run.conv, &run.choice.agent, links.as_deref())
            .await
    }

    /// The tools of `run`'s place ([`Engine::tools_here`]) split in two: those its agent may
    /// use now, its file with the conversation's changes read after the place was
    /// ([`Run::tool_filter`]), and the rest. The first half **is** the list the next step is
    /// served ([`Engine::tools_for`]), and the only thing `papote.request_tool` reads to say a
    /// tool is already offered: a filter alone lets through names no tool of the place has
    /// (an agent with every tool passes any name; a file may name a tool this place does not
    /// serve), so asking the filter alone would promise a tool the list lacks.
    pub(super) async fn tools_split(&self, run: &Run) -> (Vec<ToolSpec>, Vec<ToolSpec>) {
        let tools = self.tools_here(run).await;
        let filter = run.tool_filter();
        let (mut offered, mut rest): (Vec<_>, Vec<_>) = tools
            .into_iter()
            .partition(|t| offered_to(&filter, &dotted_name(&t.name)));
        // An agent that has started a conversation is served the tools offered by name only
        // that act on it, `papote.send_message` and `papote.read_conversation`: they refuse any
        // other conversation unless its file names them.
        let started_only = |t: &ToolSpec| {
            let name = dotted_name(&t.name);
            STARTED_ONLY.contains(&name.as_str()) && !filter.denies(&name)
        };
        if rest.iter().any(started_only) && self.serves_started_only(run, &filter).await {
            let (served, kept) = rest.into_iter().partition(started_only);
            offered.extend(served);
            rest = kept;
        }
        (self.marked_upfront(run, offered), rest)
    }

    /// `offered` with the tools `run`'s agent does not take upfront marked deferred
    /// ([`mark_deferred`]): its file's `upfrontTools`, and the tools their plugin's manifest
    /// marks. Marked here, in the list both a step and [`Engine::tools_changed`] read, so the
    /// two compare alike.
    fn marked_upfront(&self, run: &Run, offered: Vec<ToolSpec>) -> Vec<ToolSpec> {
        let Some(listed) = run.agent.upfront.as_deref() else {
            return offered;
        };
        let found = self.ports.plugins.found();
        let marked = |name: &str| {
            super::tools::plugin_tool(name).is_some_and(|(plugin, tool)| {
                found
                    .get(plugin.as_str())
                    .is_some_and(|m| m.tool_upfront.contains(&tool))
            })
        };
        mark_deferred(offered, Some(listed), marked)
    }

    /// Every tool conversation `conv`, run by `agent`, could have: the core's for its place,
    /// the teacher's to the teacher (and to any other agent `papote.read_conversation` and
    /// `papote.send_message`, offered only where named, [`crate::tools::BY_NAME_ONLY`]),
    /// `request_restart` in the dev loop, and in a workspace the command tools, the plugins'
    /// and `links`' tools.
    /// `link_mcp` only where a card's **Link** can make a link.
    pub(super) async fn tools_in(
        &self,
        conv: &Conversation,
        agent: &str,
        links: Option<&LinkSnapshot>,
    ) -> Vec<ToolSpec> {
        let in_workspace = conv.workspace.is_some();
        let mut tools = core_tools_for(in_workspace);
        if in_workspace {
            if agent == TEACHER {
                tools.extend(crate::learn::teacher_tools());
            } else {
                tools.push(crate::learn::read_conversation_tool());
                // Served only where a turn it starts in another conversation gets driven.
                if self.turn_starter.is_some() {
                    tools.push(crate::send_message::send_message_tool());
                }
            }
        }
        if self.dev_loop {
            tools.push(crate::tools::request_restart_tool());
        }
        // The command tools run in a workspace's folder, judged by its approval levels.
        if in_workspace && self.commands.is_some() {
            tools.extend(crate::command::command_tools());
        }
        // Outside any workspace there are no plugins: the host is not asked.
        if let Some(slug) = &conv.workspace {
            tools.extend(self.ports.plugins.tools(slug).await);
            // The links' tools as the turn's start found them, the same for all its steps.
            if let Some(links) = links {
                tools.extend(links.specs());
            }
        }
        if self.link_ports().is_none() {
            tools.retain(|t| dotted_name(&t.name) != LINK_MCP);
        }
        tools
    }

    /// The size of the tool `name`: as `links` sizes a link's tool, else as its plugin's
    /// manifest declares it (small when it says nothing), the person's `sizes` table winning
    /// when a row covers it; a core tool by the table alone.
    pub(super) fn tool_size(
        &self,
        sizes: &RiskSizes,
        links: Option<&LinkSnapshot>,
        name: &str,
    ) -> Size {
        let Ok(item) = Item::with_kind(Kind::Tool, name, HostOs::current()) else {
            return Size::Large;
        };
        if let Some(size) = links.and_then(|l| l.size(name)) {
            return sizes.size_of_declared(&item, size);
        }
        match super::tools::plugin_tool(name) {
            Some((plugin, tool)) => {
                let declared = self
                    .ports
                    .plugins
                    .found()
                    .get(plugin.as_str())
                    .and_then(|m| m.tool_sizes.get(&tool).copied())
                    .unwrap_or(Size::Small);
                sizes.size_of_declared(&item, declared)
            }
            None => sizes.size_of(&item),
        }
    }

    /// What `level`, with its workspace's Always deny list, answers for the tool `name`
    /// ([`ToolStanding`]). A name that is no act asks.
    pub(super) fn tool_standing(
        &self,
        (level, always_deny): (&ApprovalLevel, &[Item]),
        sizes: &RiskSizes,
        links: Option<&LinkSnapshot>,
        name: &str,
    ) -> ToolStanding {
        let size = self.tool_size(sizes, links, name);
        let state = |text: String| match Act::parse(&text) {
            Ok(act) => level.decide_item(act.item(), always_deny, size).state,
            Err(_) => State::Ask,
        };
        let judged = (level, always_deny);
        let gate = call_gate(name);
        // A level that never asks lets every card through: only a Deny refuses.
        let quiet = level.never_asks();
        let call = match gate {
            CallGate::Tool => state(format!("tool:{name}")),
            CallGate::Act(glob) => act_state(judged, sizes, glob, None),
            // Large whatever the table says, and never without the person but on a level that
            // never asks: Allow asks too.
            CallGate::AskAct(glob) => match act_state(judged, sizes, glob, Some(Size::Large)) {
                State::Deny => State::Deny,
                State::Allow | State::Ask if quiet => State::Allow,
                State::Allow | State::Ask => State::Ask,
            },
            // The person's own card, at every level but one that never asks; linking an MCP
            // server always shows its card, which the person fills in.
            CallGate::Card if quiet && name != crate::link_mcp::LINK_MCP => {
                match state(format!("tool:{name}")) {
                    State::Deny => State::Deny,
                    _ => State::Allow,
                }
            }
            CallGate::Card => State::Ask,
            CallGate::None => State::Allow,
        };
        ToolStanding {
            size,
            call,
            gate,
            add: state(format!("tool.add:{name}")),
        }
    }

    /// [`Engine::tool_standing`] at `run`'s level, with the links its turn took.
    pub(super) fn run_tool_standing(&self, run: &Run, name: &str) -> ToolStanding {
        let links = self.frozen_links(&run.turn.id);
        let here = run.level_here();
        self.tool_standing(
            (&here.level, &here.always_deny),
            &run.sizes,
            links.as_deref(),
            name,
        )
    }
}

/// What `level` answers the calls of a tool judged by acts of `glob`'s kind, which its
/// arguments name: the answer for the whole glob, sized as the table sizes it, or at `size`
/// for a tool whose acts all have one. A Deny counts only when every call is denied: a row
/// above it of the same kind that does not deny (a narrower rule, a locked row of another
/// size) lets some calls through, so they are said to ask.
fn act_state(
    (level, always_deny): (&ApprovalLevel, &[Item]),
    sizes: &RiskSizes,
    glob: &str,
    size: Option<Size>,
) -> State {
    let Ok(item) = Item::parse(glob) else {
        return State::Ask;
    };
    let size = size.unwrap_or_else(|| sizes.size_of(&item));
    let verdict = level.decide_item(&item, always_deny, size);
    if verdict.state != State::Deny {
        return verdict.state;
    }
    let above = match verdict.matched {
        // Only the locked rows come before an Always deny item.
        Matched::Locked(_) | Matched::AlwaysDeny(_) => 0,
        Matched::Rule(i) => i,
        Matched::EverythingElse => level.rules.len(),
    };
    let kind = item.kind();
    let lets_some_through = locked_rules()
        .iter()
        .chain(&level.rules[..above])
        .any(|r| r.item.kind() == kind && r.state != State::Deny);
    if lets_some_through {
        State::Ask
    } else {
        State::Deny
    }
}
