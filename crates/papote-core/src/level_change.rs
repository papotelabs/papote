//! A move from one approval level to another, worded for the person: what stops asking, what
//! starts asking or is refused, and what still asks. `papote.set_conversation_level` and
//! `papote.set_agent_defaults` (`approvalLevel`) show it on their card and answer with it, so
//! the person confirms a level knowing what it lets through.
//!
//! A level is a list of rules over items, which no sentence words whole: the move is read on a
//! fixed set of representative acts ([`PROBES`]), each judged by both levels as a turn would
//! judge it, with the person's Risk sizes. The locked rows, which ask at every level, and the
//! tools that always show the person's own card are said apart. Pure: the engine reads the two
//! levels (with the workspace's changes) and the sizes.

use crate::permission_items::{ApprovalLevel, Item, Kind, RiskSizes, Size, State, locked_rules};
use serde_json::{Value, json};

/// The act the approval level judges a change of approval level by: which level a conversation
/// runs on (`papote.set_conversation_level`) or an agent's or the workspace's default level
/// (`papote.set_agent_defaults` with `approvalLevel`). One of the security settings, so large
/// whatever the Risk sizes table says ([`crate::permission_items::ALWAYS_LARGE_SETTINGS`]): a
/// level whose rule asks about large acts asks about it too.
pub const LEVEL_ACT: &str = "settings.change:approvalLevels";

/// Representative acts, each with a fixed size (`None`: the person's Risk sizes give it) and
/// how the person reads it. The order is the card's.
const PROBES: [(&str, Option<Size>, &str); 12] = [
    (
        "program:bash",
        None,
        "shells and interpreters (bash, python, node…)",
    ),
    ("program:cargo", None, "other programs (cargo, git…)"),
    ("tool:probe.large", Some(Size::Large), "large tools"),
    ("tool:probe.medium", Some(Size::Medium), "medium tools"),
    ("tool:probe.small", Some(Size::Small), "small tools"),
    ("agent.call:nested:probe", None, "calling another agent"),
    ("settings.change:probe", None, "changing a setting"),
    (
        LEVEL_ACT,
        None,
        "changing an approval level (a conversation's, or an agent's default)",
    ),
    ("plugin.add:probe", None, "adding a plugin"),
    (
        "plugin.grant:probe:program:cargo",
        None,
        "giving a plugin a small or medium permission",
    ),
    (
        "tool.add:probe.medium",
        Some(Size::Medium),
        "adding a small or medium tool to a conversation",
    ),
    ("page:https://probe.example", None, "opening a web page"),
];

/// What always shows the person's own card, whatever the level: tools whose card no level
/// answers ([`crate::tool_gate::CallGate::Card`] and `AskAct`), and a plugin's own question.
const ALWAYS_CARDS: [&str; 5] = [
    "adding or proposing a plugin",
    "linking an MCP server",
    "sending a message into another conversation",
    "changing the security settings (level rules, risk sizes, Papote's permissions, secrets)",
    "a plugin's own confirmation",
];

/// A level as the person reads it: its id and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// The level's id (`never`).
    pub id: String,
    /// Its name (`Never ask`).
    pub name: String,
}

impl Named {
    fn of(level: &ApprovalLevel) -> Self {
        Self {
            id: level.id.clone(),
            name: level.name.clone(),
        }
    }

    fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name })
    }
}

/// A move from `before` to `after`, read on [`PROBES`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelMove {
    /// The level now.
    pub before: Named,
    /// The level after.
    pub after: Named,
    /// Acts `before` asked about or refused that `after` lets through.
    pub stops_asking: Vec<String>,
    /// Acts `before` let through or refused that `after` asks about.
    pub starts_asking: Vec<String>,
    /// Acts `after` refuses that `before` did not.
    pub now_refused: Vec<String>,
    /// Acts `after` asks about (its own rules: not the locked rows).
    pub level_asks: Vec<String>,
    /// What asks at every level: the locked rows, then the person's own cards.
    pub always_asks: Vec<String>,
    /// Some act is judged more leniently after: something asked or refused goes ahead, or
    /// something refused is asked.
    pub widens: bool,
}

/// How lenient a state is: Allow most.
fn leniency(state: State) -> u8 {
    match state {
        State::Allow => 2,
        State::Ask => 1,
        State::Deny => 0,
    }
}

impl LevelMove {
    /// The move from `before` to `after`, the acts sized by `sizes`.
    pub fn of(before: &ApprovalLevel, after: &ApprovalLevel, sizes: &RiskSizes) -> Self {
        Self::with_always_deny(before, after, &[], sizes)
    }

    /// [`LevelMove::of`] in a workspace whose Always deny list is `always_deny`: it refuses
    /// the same acts before and after, whatever either level says.
    pub fn with_always_deny(
        before: &ApprovalLevel,
        after: &ApprovalLevel,
        always_deny: &[Item],
        sizes: &RiskSizes,
    ) -> Self {
        let mut out = Self {
            before: Named::of(before),
            after: Named::of(after),
            stops_asking: Vec::new(),
            starts_asking: Vec::new(),
            now_refused: Vec::new(),
            level_asks: Vec::new(),
            always_asks: always_asks(),
            widens: false,
        };
        for (text, size, words) in PROBES {
            // A probe that does not parse is left out: it was written here, and a test holds
            // that every one parses.
            let Ok(item) = Item::parse(text) else {
                continue;
            };
            let size = size.unwrap_or_else(|| sizes.size_of(&item));
            let was = before.decide_item(&item, always_deny, size).state;
            let now = after.decide_item(&item, always_deny, size).state;
            let words = words.to_owned();
            if now == State::Ask {
                out.level_asks.push(words.clone());
            }
            out.widens |= leniency(now) > leniency(was);
            match (was, now) {
                (a, b) if a == b => {}
                (_, State::Allow) => out.stops_asking.push(words),
                (_, State::Ask) => out.starts_asking.push(words),
                (_, State::Deny) => out.now_refused.push(words),
            }
        }
        out
    }

    /// Whether the two levels are the same one.
    pub fn same_level(&self) -> bool {
        self.before.id == self.after.id
    }

    /// The card's sections after its first line: each a `**heading**` alone on its line, then
    /// its items, so a fresh plan is compared line by line within its section.
    pub fn card_sections(&self) -> String {
        let mut out = String::new();
        let section = |out: &mut String, heading: &str, items: &[String]| {
            if items.is_empty() {
                return;
            }
            out.push_str(&format!("\n**{heading}**\n\n"));
            for item in items {
                out.push_str(&format!("- {item}\n"));
            }
        };
        section(
            &mut out,
            "Stops asking: runs without a card",
            &self.stops_asking,
        );
        section(&mut out, "Starts asking", &self.starts_asking);
        section(&mut out, "Now refused", &self.now_refused);
        section(&mut out, "Still asks, at every level", &self.always_asks);
        let own = format!("Still asks on {}", self.after.name);
        section(&mut out, &own, &self.level_asks);
        out
    }

    /// Everything that still asks after the move: every level's, then the new level's own.
    pub fn still_asks(&self) -> Vec<String> {
        let mut all = self.always_asks.clone();
        all.extend(self.level_asks.iter().cloned());
        all
    }

    /// The move as a tool answers it: `before`, `after` and the lists.
    pub fn json(&self) -> Value {
        json!({
            "before": self.before.json(),
            "after": self.after.json(),
            "stopsAsking": self.stops_asking,
            "startsAsking": self.starts_asking,
            "nowRefused": self.now_refused,
            "stillAsks": self.still_asks(),
        })
    }
}

/// The locked rows in words, then the person's own cards.
fn always_asks() -> Vec<String> {
    let locked = locked_rules().into_iter().map(|rule| {
        match rule.item.kind() {
            Kind::PluginGrant => "giving a plugin a large permission",
            Kind::WorkspaceDelete => "deleting a workspace",
            Kind::ToolAdd => "adding a large tool to a conversation",
            _ => return format!("`{}`", rule.item),
        }
        .to_owned()
    });
    locked
        .chain(ALWAYS_CARDS.iter().map(|s| (*s).to_owned()))
        .collect()
}

#[cfg(test)]
#[path = "level_change_tests.rs"]
mod tests;
