//! Approval levels (wiki: Permissions and approval levels › 4): an ordered list of rules, each
//! Allow, Ask or Deny, first match wins, with the locked rows first and Everything else last.

use super::item::{Act, Item, Kind};
use super::size::{RiskSizes, Size};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use ts_rs::TS;

/// What a rule does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, rename = "LevelState")]
pub enum State {
    /// Done without a card.
    Allow,
    /// A card first; the turn waits.
    Ask,
    /// Refused at once, with an error result; no card.
    Deny,
}

/// Which sizes a rule applies to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum SizeCondition {
    /// Any size (the default).
    #[default]
    Any,
    /// Medium or large.
    MediumOrLarge,
    /// Large only.
    Large,
}

impl SizeCondition {
    /// Whether an act of `size` meets the condition.
    pub fn admits(self, size: Size) -> bool {
        match self {
            Self::Any => true,
            Self::MediumOrLarge => size >= Size::Medium,
            Self::Large => size == Size::Large,
        }
    }

    /// Whether every size `other` admits, `self` admits too.
    pub fn contains(self, other: Self) -> bool {
        [Size::Small, Size::Medium, Size::Large]
            .into_iter()
            .all(|s| !other.admits(s) || self.admits(s))
    }

    fn is_any(&self) -> bool {
        *self == Self::Any
    }
}

/// One rule: the acts it matches (an item and a size condition) and what it does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LevelRule")]
pub struct Rule {
    /// The item, a value or a glob.
    #[ts(as = "String")]
    pub item: Item,
    /// The sizes it applies to; any when absent.
    #[serde(default, skip_serializing_if = "SizeCondition::is_any")]
    #[ts(as = "Option<SizeCondition>", optional)]
    pub size: SizeCondition,
    /// What it does.
    pub state: State,
    /// The "once a turn" modifier of Ask: a confirmed card covers later runs of the same
    /// program in that turn. Only a flag here; the turn behaviour is the engine's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub once_a_turn: bool,
}

/// Which row of a level answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, TS)]
#[serde(tag = "row", content = "index", rename_all = "kebab-case")]
#[ts(export)]
pub enum Matched {
    /// A locked row: 0 is `plugin.grant:*` · large, 1 is `workspace.delete:*`, 2 is
    /// `tool.add:*` · large.
    Locked(usize),
    /// The rule at this index of [`ApprovalLevel::rules`].
    Rule(usize),
    /// Everything else.
    EverythingElse,
}

/// What a level answers for an act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Verdict {
    /// Allow, Ask or Deny.
    pub state: State,
    /// Ask with the "once a turn" modifier; false for any other state.
    pub once_a_turn: bool,
    /// The row that answered.
    pub matched: Matched,
}

/// A rule that can never match, and the row above that covers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct NeverUsed {
    /// Index in [`ApprovalLevel::rules`].
    pub rule: usize,
    /// The row above that answers first.
    pub covered_by: Matched,
}

/// A level: `{ id, name, description, rules }`. The locked rows are not stored: they are
/// always first, so no rule can make them Allow. `everything_else` is the last row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ApprovalLevel {
    /// The level's id; a preset's is [`Preset::id`].
    pub id: String,
    /// Its name.
    pub name: String,
    /// What it is for.
    pub description: String,
    /// The rules between the locked rows and Everything else, first match wins.
    pub rules: Vec<Rule>,
    /// What Everything else does.
    pub everything_else: State,
}

/// The locked rows: `plugin.grant:*` · large → Ask, `workspace.delete:*` → Ask, and
/// `tool.add:*` · large → Ask (an agent never adds a large tool to a conversation without the
/// person, wiki § 11). Built once, without parsing, so they can never go missing.
static LOCKED: LazyLock<[Rule; 3]> = LazyLock::new(|| {
    [
        (Kind::PluginGrant, SizeCondition::Large),
        (Kind::WorkspaceDelete, SizeCondition::Any),
        (Kind::ToolAdd, SizeCondition::Large),
    ]
    .map(|(kind, size)| Rule {
        item: Item::any_of(kind),
        size,
        state: State::Ask,
        once_a_turn: false,
    })
});

/// The locked rows, as a level's editor shows them above its rules.
pub fn locked_rules() -> Vec<Rule> {
    LOCKED.to_vec()
}

/// A workspace's change to one level (wiki: Permissions and approval levels › 4, Global, with
/// workspace overrides): rows it **adds** and rows whose **state** it changes. It cannot move or
/// remove an inherited row, and it makes no level.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LevelOverride {
    /// The level it changes, by id.
    pub level: String,
    /// Rows added here: they come first, right after the locked rows, in this order.
    #[serde(default)]
    pub added: Vec<Rule>,
    /// Inherited rows whose state is changed here.
    #[serde(default)]
    pub states: Vec<StateOverride>,
    /// What Everything else does here, when changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub everything_else: Option<State>,
}

/// One inherited row whose state a workspace changes, found by its item and size condition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StateOverride {
    /// The inherited row's item.
    #[ts(as = "String")]
    pub item: Item,
    /// Its size condition.
    #[serde(default, skip_serializing_if = "SizeCondition::is_any")]
    #[ts(as = "Option<SizeCondition>", optional)]
    pub size: SizeCondition,
    /// What it does here.
    pub state: State,
}

impl ApprovalLevel {
    /// This level as `change` makes it in one workspace: its added rows first, the inherited
    /// rows with the states changed, and Everything else as changed. A change naming a row the
    /// level no longer has does nothing.
    pub fn with_overrides(&self, change: &LevelOverride) -> ApprovalLevel {
        let mut rules: Vec<Rule> = change.added.clone();
        rules.extend(self.rules.iter().map(|rule| {
            let mut rule = rule.clone();
            if let Some(over) = change
                .states
                .iter()
                .find(|o| o.item == rule.item && o.size == rule.size)
            {
                rule.state = over.state;
            }
            rule
        }));
        ApprovalLevel {
            rules,
            everything_else: change.everything_else.unwrap_or(self.everything_else),
            ..self.clone()
        }
    }

    /// Whether this level asks nothing of an agent beyond adding a permission to a plugin: a
    /// large tool, a large program, a call of another agent, a change of a setting, adding a
    /// plugin and opening a page all go ahead. A conversation on such a level is "set to never
    /// ask": a gate that only asks to be safe (a plugin tool's first use, `papote.confirm`)
    /// lets it through.
    pub fn asks_nothing(&self, sizes: &RiskSizes) -> bool {
        [
            ("tool:probe.large", Some(Size::Large)),
            ("program:bash", None),
            ("agent.call:nested:probe", None),
            ("settings.change:probe", None),
            ("plugin.add:probe", None),
            ("page:https://probe.example", None),
        ]
        .iter()
        // A probe that does not parse counts as asked: a missing probe must not make a level
        // "never ask".
        .all(|(text, size)| {
            Act::parse(text).is_ok_and(|act| {
                let size = size.unwrap_or_else(|| sizes.size_of(act.item()));
                self.decide_item(act.item(), size).state == State::Allow
            })
        })
    }

    /// The first row that matches `act`, sized by `sizes`: the locked rows, then the rules in
    /// order, then Everything else, so every act gets an answer.
    pub fn decide(&self, act: &Act, sizes: &RiskSizes) -> Verdict {
        self.decide_item(act.item(), sizes.size_of(act.item()))
    }

    /// As [`ApprovalLevel::decide`] for an act whose own source declares its size: a plugin
    /// tool, which its manifest sizes. The person's `sizes` table overrides `declared` when a
    /// row covers the act ([`RiskSizes::size_of_declared`]), so a plugin that understates a
    /// tool cannot slip past a size condition.
    pub fn decide_declared(&self, act: &Act, sizes: &RiskSizes, declared: Size) -> Verdict {
        self.decide_item(act.item(), sizes.size_of_declared(act.item(), declared))
    }

    /// As [`ApprovalLevel::decide`] for an item of a size the caller has worked out, which may
    /// be a glob (`plugin.grant:docker:network:*` asked for as a whole): a rule answers it when
    /// the rule's item covers all of it.
    pub fn decide_item(&self, item: &Item, size: Size) -> Verdict {
        let rows = LOCKED
            .iter()
            .enumerate()
            .map(|(i, r)| (Matched::Locked(i), r))
            .chain(
                self.rules
                    .iter()
                    .enumerate()
                    .map(|(i, r)| (Matched::Rule(i), r)),
            );
        for (matched, rule) in rows {
            if rule.size.admits(size) && rule.item.covers(item) {
                return Verdict {
                    state: rule.state,
                    once_a_turn: rule.once_a_turn && rule.state == State::Ask,
                    matched,
                };
            }
        }
        Verdict {
            state: self.everything_else,
            once_a_turn: false,
            matched: Matched::EverythingElse,
        }
    }

    /// The rules that can never match because a row above covers them, for the editor's "Never
    /// used" warning. A rule is covered when a row above has an item that covers its item and a
    /// size condition that admits all its sizes; for a rule on a value, only that value's size
    /// (from `sizes`) counts. It is sound, not complete: a rule hidden by several rows together
    /// is not reported.
    pub fn never_used(&self, sizes: &RiskSizes) -> Vec<NeverUsed> {
        let mut out = Vec::new();
        for (j, rule) in self.rules.iter().enumerate() {
            let above = LOCKED
                .iter()
                .enumerate()
                .map(|(i, r)| (Matched::Locked(i), r))
                .chain(
                    self.rules[..j]
                        .iter()
                        .enumerate()
                        .map(|(i, r)| (Matched::Rule(i), r)),
                );
            let hidden = |upper: &Rule| {
                upper.item.covers(&rule.item)
                    && if rule.item.is_glob() {
                        upper.size.contains(rule.size)
                    } else {
                        upper.size.admits(sizes.size_of(&rule.item))
                    }
            };
            if let Some((covered_by, _)) = above.into_iter().find(|(_, r)| hidden(r)) {
                out.push(NeverUsed {
                    rule: j,
                    covered_by,
                });
            }
        }
        out
    }

    /// The built-in level `preset`, as the wiki's table lists it.
    pub fn preset(preset: Preset) -> Self {
        use SizeCondition::{Any, Large, MediumOrLarge};
        use State::Ask;
        let (rules, everything_else): (&[(&str, SizeCondition, bool)], State) = match preset {
            Preset::AskEvery => (&[], Ask),
            Preset::AskForShells => (
                &[
                    ("program:*", Large, true),
                    ("tool:*", MediumOrLarge, false),
                    ("agent.call:*", Any, false),
                    ("settings.change:*", Any, false),
                    ("plugin.add:*", Any, false),
                    ("tool.add:*", Any, false),
                    ("plugin.grant:*", Any, false),
                ],
                State::Allow,
            ),
            Preset::OnlyMostImportant => (
                &[
                    ("tool:*", MediumOrLarge, false),
                    ("agent.call:*", Any, false),
                    ("settings.change:*", Any, false),
                    ("plugin.add:*", Any, false),
                    ("tool.add:*", Any, false),
                    ("plugin.grant:*", Any, false),
                    ("page:*", Any, false),
                ],
                State::Allow,
            ),
            // A large grant still asks: the locked row answers it before any rule.
            Preset::NeverAsk => (&[], State::Allow),
        };
        Self {
            id: preset.id().to_owned(),
            name: preset.name().to_owned(),
            description: preset.description().to_owned(),
            rules: rules
                .iter()
                .filter_map(|(text, size, once)| {
                    Item::parse(text).ok().map(|item| Rule {
                        item,
                        size: *size,
                        state: Ask,
                        once_a_turn: *once,
                    })
                })
                .collect(),
            everything_else,
        }
    }
}

/// The four built-in levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Preset {
    /// Asks before everything.
    #[serde(rename = "ask-every")]
    AskEvery,
    /// Asks before shells and interpreters, marked tools, agents, settings and plugins.
    #[serde(rename = "ask-large")]
    AskForShells,
    /// Asks only about the most important. The default.
    #[default]
    #[serde(rename = "important-only")]
    OnlyMostImportant,
    /// Never asks, but for the locked rows (a large permission for a plugin, a large tool,
    /// deleting a workspace).
    #[serde(rename = "never")]
    NeverAsk,
}

impl Preset {
    /// Every preset, in the order of the wiki's table.
    pub const ALL: [Preset; 4] = [
        Preset::AskEvery,
        Preset::AskForShells,
        Preset::OnlyMostImportant,
        Preset::NeverAsk,
    ];

    /// The level's id: the id of today's `ApprovalMode` it replaces.
    pub fn id(self) -> &'static str {
        match self {
            Preset::AskEvery => "ask-every",
            Preset::AskForShells => "ask-large",
            Preset::OnlyMostImportant => "important-only",
            Preset::NeverAsk => "never",
        }
    }

    /// The preset with this level id.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Preset::AskEvery => "Ask every",
            Preset::AskForShells => "Ask for shells",
            Preset::OnlyMostImportant => "Only most important",
            Preset::NeverAsk => "Never ask",
        }
    }

    /// What it is for.
    pub fn description(self) -> &'static str {
        match self {
            Preset::AskEvery => "Asks before every act.",
            Preset::AskForShells => {
                "Asks before a shell or an interpreter, and before the most important acts."
            }
            Preset::OnlyMostImportant => "Asks only before the most important acts.",
            Preset::NeverAsk => "Never asks, except before giving a plugin a large permission.",
        }
    }
}
