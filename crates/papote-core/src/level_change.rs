//! A move from one approval level to another, worded for the person: what stops asking, what
//! starts asking or is refused, and what still asks. `papote.set_conversation_level` and
//! `papote.set_agent_defaults` (`approvalLevel`) show it on their card and answer with it, so
//! the person confirms a level knowing what it lets through.
//!
//! A level is a list of rules over items, which no sentence words whole: the move is read on a
//! fixed set of representative acts ([`PROBES`]), each judged by both levels as a turn would
//! judge it, with the person's Risk sizes. The locked rows and the tools that show the person's
//! own card, which ask at every level but one that never asks, are said apart. Pure: the engine
//! reads the two levels (with the workspace's changes) and the sizes.

use crate::permission_items::{ApprovalLevel, Item, RiskSizes, Size, State};
use serde_json::{Value, json};

/// The act the approval level judges a change of approval level by: which level a conversation
/// runs on (`papote.set_conversation_level`) or an agent's or the workspace's default level
/// (`papote.set_agent_defaults` with `approvalLevel`). One of the security settings, so large
/// whatever the Risk sizes table says ([`crate::permission_items::ALWAYS_LARGE_SETTINGS`]): a
/// level whose rule asks about large acts asks about it too.
pub const LEVEL_ACT: &str = "settings.change:approvalLevels";

/// Representative acts, each with a fixed size (`None`: the person's Risk sizes give it) and
/// how the person reads it. The order is the card's.
const PROBES: [(&str, Option<Size>, &str); 13] = [
    (
        "program:bash",
        None,
        "shells and interpreters (bash, python, node…)",
    ),
    ("program:ffmpeg", None, "other programs (ffmpeg, rg…)"),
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
        "plugin.grant:probe:program:ffmpeg",
        None,
        "giving a plugin a small or medium permission",
    ),
    (
        "tool.add:probe.medium",
        Some(Size::Medium),
        "adding a small or medium tool to a conversation",
    ),
    ("page:https://probe.example", None, "opening a web page"),
    (
        "network:https://probe.example",
        None,
        "a command reaching a host no rule names",
    ),
];

/// What asks at every level that asks at all, whatever its rules say: the locked rows, then the
/// tools whose card no rule answers ([`crate::tool_gate::CallGate::Card`] and `AskAct`). A level
/// that never asks ([`ApprovalLevel::never_asks`]) has none of them, and judges each by the act
/// its call is judged by there (the order of [`crate::permission_items::locked_rules`] first).
const ASKING: [(&str, Size, &str); 6] = [
    (
        "plugin.grant:probe:program:bash",
        Size::Large,
        "giving a plugin a large permission",
    ),
    (
        "workspace.delete:probe",
        Size::Large,
        "deleting a workspace",
    ),
    (
        "tool.add:probe.large",
        Size::Large,
        "adding a large tool to a conversation",
    ),
    (
        "tool:papote.propose_plugin",
        Size::Small,
        "adding or proposing a plugin",
    ),
    (
        "tool:papote.send_message",
        Size::Large,
        "sending a message into another conversation",
    ),
    (
        "settings.change:riskSizes",
        Size::Large,
        "changing the security settings (level rules, risk sizes, Papote's permissions, secrets)",
    ),
];

/// What shows the person's own card at every level, one that never asks included: cards where
/// the person fills in or picks what is done, not only allows it.
const ALWAYS_CARDS: [&str; 3] = [
    "installing a plugin from a Marketplace source",
    "linking an MCP server",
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
    /// What asks whatever `after`'s rules say: the locked rows, then the person's own cards
    /// (only the cards where the person fills in or picks, when `after` never asks).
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
            always_asks: always_asks(after.never_asks()),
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
            if now == State::Ask {
                out.level_asks.push(words.to_owned());
            }
            out.note(was, now, words);
        }
        // What asks at every level that asks at all: said apart, in `always_asks`, unless one
        // of the two levels never asks, where the level judges it and it may change.
        for (i, (text, size, words)) in ASKING.iter().enumerate() {
            let Ok(item) = Item::parse(text) else {
                continue;
            };
            let was = asking_state(before, i, &item, *size, always_deny);
            let now = asking_state(after, i, &item, *size, always_deny);
            out.note(was, now, words);
        }
        out.widens |= widens_on_rules(before, after, always_deny, sizes);
        out
    }

    /// Notes an act judged `was` before and `now` after, in the person's `words`.
    fn note(&mut self, was: State, now: State, words: &str) {
        self.widens |= leniency(now) > leniency(was);
        let words = words.to_owned();
        match (was, now) {
            (a, b) if a == b => {}
            (_, State::Allow) => self.stops_asking.push(words),
            (_, State::Ask) => self.starts_asking.push(words),
            (_, State::Deny) => self.now_refused.push(words),
        }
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

/// Whether `after` judges any item that a rule of either level names more leniently than
/// `before` does, at every size: the probes cannot cover a level's own rows (`program:cargo`,
/// `network:https://example.com`), and a change that lets one of them through widens.
fn widens_on_rules(
    before: &ApprovalLevel,
    after: &ApprovalLevel,
    always_deny: &[Item],
    sizes: &RiskSizes,
) -> bool {
    before.rules.iter().chain(&after.rules).any(|rule| {
        let sized = sizes.size_of(&rule.item);
        [sized, Size::Small, Size::Medium, Size::Large]
            .into_iter()
            .any(|size| {
                let was = before.decide_item(&rule.item, always_deny, size).state;
                let now = after.decide_item(&rule.item, always_deny, size).state;
                leniency(now) > leniency(was)
            })
    })
}

/// How `level` answers the `i`th entry of [`ASKING`]. On a level that never asks, as its rows
/// and the Always deny list answer the act. On any other: a locked row asks whatever comes
/// after it; a proposal or a message always shows its card; a security setting shows its card
/// unless the level denies it.
fn asking_state(
    level: &ApprovalLevel,
    i: usize,
    item: &Item,
    size: Size,
    always_deny: &[Item],
) -> State {
    let judged = level.decide_item(item, always_deny, size).state;
    match i {
        _ if level.never_asks() => judged,
        5 if judged == State::Deny => State::Deny,
        _ => State::Ask,
    }
}

/// What still asks whatever the level's rules say, on a level that never asks (`quiet`) or
/// one that does.
fn always_asks(quiet: bool) -> Vec<String> {
    let asking = ASKING.iter().filter(|_| !quiet).map(|(_, _, w)| *w);
    asking.chain(ALWAYS_CARDS).map(str::to_owned).collect()
}

#[cfg(test)]
#[path = "level_change_tests.rs"]
mod tests;
