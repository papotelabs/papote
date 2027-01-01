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
    /// The item at this index of the workspace's Always deny list: refused with no card, below
    /// the locked rows and above every rule of every level.
    AlwaysDeny(usize),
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
/// always first, so no rule can make them Allow (a level 0.1.17 left with no Ask row holds
/// copies of them as rules of its own, given by `former::with_locked_rows`). `everything_else`
/// is the last row.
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

/// Whether `upper`, a row above `rule`, answers every act `rule` matches: its item covers
/// `rule`'s and its size condition admits all `rule`'s sizes (for a rule on a value, only
/// that value's size from `sizes`).
pub(crate) fn hides(upper: &Rule, rule: &Rule, sizes: &RiskSizes) -> bool {
    upper.item.covers(&rule.item)
        && if rule.item.is_glob() {
            upper.size.contains(rule.size)
        } else {
            upper.size.admits(sizes.size_of(&rule.item))
        }
}

/// The rows of an Always deny list, as a level answers from them: any size, Deny.
fn deny_rows(always_deny: &[Item]) -> Vec<Rule> {
    always_deny
        .iter()
        .map(|item| Rule {
            item: item.clone(),
            size: SizeCondition::Any,
            state: State::Deny,
            once_a_turn: false,
        })
        .collect()
}

impl ApprovalLevel {
    /// Whether no row of this level asks: none of its rules is Ask, nor is its Everything else
    /// (*Never ask* as Papote ships it). Such a level truly never asks: the locked rows do not
    /// apply to it ([`ApprovalLevel::decide_item`]), and the cards Papote shows on every other
    /// level (adding a plugin's source, a security setting, a looser level, a message into
    /// another conversation…) go ahead without the person. Only a Deny refuses: one of its rows,
    /// the workspace's Always deny list, a plugin's Blocked list. Told from its rows alone, so a
    /// copy or an edit of it keeps the behaviour until an Ask row is added.
    pub fn never_asks(&self) -> bool {
        self.everything_else != State::Ask && self.rules.iter().all(|r| r.state != State::Ask)
    }

    /// The locked rows as this level answers from them: none on a level that never asks
    /// ([`ApprovalLevel::never_asks`]), else all three.
    fn locked(&self) -> &'static [Rule] {
        if self.never_asks() { &[] } else { &LOCKED[..] }
    }

    /// Whether this level lets every everyday act of an agent go ahead: a large tool, a large
    /// program, a call of another agent, a change of a setting, adding a plugin and opening a
    /// page (*Only most important* and *Never ask* as Papote ships them). A gate that only asks
    /// to be safe (a plugin tool's first use, `papote.confirm`) lets a conversation on such a
    /// level through, and programs and hosts are lent to it. Weaker than
    /// [`ApprovalLevel::never_asks`]: the locked rows, a host no rule allows and the person's own
    /// cards may still ask. The level's own rows alone: an Always deny list refuses, it never
    /// asks.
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
                self.decide_item(act.item(), &[], size).state == State::Allow
            })
        })
    }

    /// The first row that matches `act`, sized by `sizes`: the locked rows (none on a level
    /// that never asks, [`ApprovalLevel::never_asks`]), then the workspace's `always_deny`
    /// items (Deny, any size), then the rules in order, then Everything else, so every act gets
    /// an answer.
    pub fn decide(&self, act: &Act, always_deny: &[Item], sizes: &RiskSizes) -> Verdict {
        self.decide_item(act.item(), always_deny, sizes.size_of(act.item()))
    }

    /// As [`ApprovalLevel::decide`] for an act whose own source declares its size: a plugin
    /// tool, which its manifest sizes. The person's `sizes` table overrides `declared` when a
    /// row covers the act ([`RiskSizes::size_of_declared`]), so a plugin that understates a
    /// tool cannot slip past a size condition.
    pub fn decide_declared(
        &self,
        act: &Act,
        always_deny: &[Item],
        sizes: &RiskSizes,
        declared: Size,
    ) -> Verdict {
        let size = sizes.size_of_declared(act.item(), declared);
        self.decide_item(act.item(), always_deny, size)
    }

    /// As [`ApprovalLevel::decide`] for an item of a size the caller has worked out, which may
    /// be a glob (`plugin.grant:docker:network:*` asked for as a whole): a rule, or an Always
    /// deny item, answers it when its item covers all of it.
    pub fn decide_item(&self, item: &Item, always_deny: &[Item], size: Size) -> Verdict {
        let denied = deny_rows(always_deny);
        let rows = self
            .locked()
            .iter()
            .enumerate()
            .map(|(i, r)| (Matched::Locked(i), r))
            .chain(
                denied
                    .iter()
                    .enumerate()
                    .map(|(i, r)| (Matched::AlwaysDeny(i), r)),
            )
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
    /// used" warning: a locked row, an item of the workspace's `always_deny`, or a rule above.
    /// A rule is covered when a row above has an item that covers its item and a size condition
    /// that admits all its sizes; for a rule on a value, only that value's size (from `sizes`)
    /// counts. It is sound, not complete: a rule hidden by several rows together is not
    /// reported.
    ///
    /// An Ask rule a locked row covers is not reported when Everything else does not ask and
    /// every Ask rule of the level is itself covered by a row above: the locked rows apply only
    /// because those rules ask ([`ApprovalLevel::never_asks`]), so removing every rule the
    /// editor reports would make the level ask nothing. A rule covered by anything else is
    /// still reported.
    pub fn never_used(&self, always_deny: &[Item], sizes: &RiskSizes) -> Vec<NeverUsed> {
        let denied = deny_rows(always_deny);
        let covered: Vec<Option<Matched>> = (0..self.rules.len())
            .map(|j| self.covered_by(j, &denied, sizes))
            .collect();
        let no_ask_used = self.everything_else != State::Ask
            && self
                .rules
                .iter()
                .zip(&covered)
                .all(|(r, c)| r.state != State::Ask || c.is_some());
        covered
            .into_iter()
            .enumerate()
            .filter_map(|(rule, covered_by)| {
                let covered_by = covered_by?;
                let keeps_locked = no_ask_used
                    && self.rules[rule].state == State::Ask
                    && matches!(covered_by, Matched::Locked(_));
                (!keeps_locked).then_some(NeverUsed { rule, covered_by })
            })
            .collect()
    }

    /// The first row above rule `j` that covers it: a locked row, an item of `denied`, or a
    /// rule before it.
    fn covered_by(&self, j: usize, denied: &[Rule], sizes: &RiskSizes) -> Option<Matched> {
        let rule = &self.rules[j];
        self.locked()
            .iter()
            .enumerate()
            .map(|(i, r)| (Matched::Locked(i), r))
            .chain(
                denied
                    .iter()
                    .enumerate()
                    .map(|(i, r)| (Matched::AlwaysDeny(i), r)),
            )
            .chain(
                self.rules[..j]
                    .iter()
                    .enumerate()
                    .map(|(i, r)| (Matched::Rule(i), r)),
            )
            .find(|(_, r)| hides(r, rule, sizes))
            .map(|(matched, _)| matched)
    }

    /// The built-in level `preset`, as the wiki's table lists it. Every level whose Everything
    /// else allows and that asks at all ends with `network:*` → Ask, so a host of
    /// `papote.run_trimmed` the level does not name raises a card; an allow row **Always allow**
    /// puts first still wins. *Never ask* has no Ask row: it never asks.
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
                    ("network:*", Any, false),
                ],
                State::Allow,
            ),
            // A large grant, adding a large tool and deleting a workspace still ask: the locked
            // rows answer them before any rule. A host of `papote.run_trimmed` asks too, and the
            // engine's gates ask before a call of a large tool only Everything else allows.
            Preset::OnlyMostImportant => (&[("network:*", Any, false)], State::Allow),
            // No Ask row, so no locked row either: only a Deny refuses.
            Preset::NeverAsk => (&[], State::Allow),
        };
        Self::built(preset, preset.description(), rules, everything_else)
    }

    /// A built-in level described by `description`, with these Ask `rules` (item, size, once a
    /// turn).
    pub(super) fn built(
        preset: Preset,
        description: &str,
        rules: &[(&str, SizeCondition, bool)],
        everything_else: State,
    ) -> Self {
        Self {
            id: preset.id().to_owned(),
            name: preset.name().to_owned(),
            description: description.to_owned(),
            rules: rules
                .iter()
                .filter_map(|(text, size, once)| {
                    Item::parse(text).ok().map(|item| Rule {
                        item,
                        size: *size,
                        state: State::Ask,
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
    /// Asks only about the most important: the locked rows (a large permission for a plugin, a
    /// large tool, deleting a workspace), a host of `papote.run_trimmed` no rule allows, and the
    /// person's own cards. The default.
    #[default]
    #[serde(rename = "important-only")]
    OnlyMostImportant,
    /// Never asks: no row asks, so neither the locked rows nor the person's own cards do. Only
    /// a Deny refuses.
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
            Preset::OnlyMostImportant => {
                "Never asks, except before giving a plugin a large permission or letting a \
                 command reach a host."
            }
            Preset::NeverAsk => "Never asks: only a deny refuses.",
        }
    }
}
