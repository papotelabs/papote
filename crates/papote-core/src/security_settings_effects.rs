//! What a change of a security setting comes to, in words the gate's card shows
//! ([`crate::security_settings_plan`]): each [`Line`] says whether it **widens** (agents do
//! more without asking the person), **narrows** (they do less, or are asked more), or **may
//! widen**, where the card cannot tell which way without an analysis it does not make.
//!
//! A level is compared by what it answers, not by its rows: every row of the level before and
//! after is asked of both, at each size the row admits, and a line is written where the answer
//! (its state, and "once a turn" for an Ask) differs. So a row moved above another, or removed,
//! reads as what it lets through. It is sound for the acts the rows name whole; acts that two
//! glob rows both name in part, which no row names whole, are said as "may widen" when either
//! row changes ([`overlap_lines`]). An act no row names is covered by "Everything else".
//!
//! A size is compared the same way: each level is asked about the item at the size before and
//! after, and only the levels whose answer moves make the line ([`size_lines`]).

use crate::permission_items::{
    ApprovalLevel, Item, Kind, RiskSizes, Rule, Size, SizeCondition, State, globs_meet, text_covers,
};
use crate::permission_tools::grantable;
use crate::security_settings_probes::{Probe, named_by, probes};
use crate::security_settings_tool::state_word;
use std::collections::BTreeMap;

/// Which way a line moves what agents may do without the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// More is done without asking.
    Widens,
    /// Less is done without asking.
    Narrows,
    /// Acts the card cannot classify may be answered differently, possibly more loosely: read
    /// as widening, never as "no effect".
    MayWiden,
    /// Neither: nothing is answered differently.
    Same,
}

impl Effect {
    /// The word the card starts the line with.
    pub fn word(self) -> &'static str {
        match self {
            Effect::Widens => "Widens",
            Effect::Narrows => "Narrows",
            Effect::MayWiden => "May widen",
            Effect::Same => "No effect",
        }
    }
}

/// One thing a step changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Which way it goes.
    pub effect: Effect,
    /// What changes, in Markdown, on one line.
    pub text: String,
}

impl Line {
    /// A line.
    pub fn new(effect: Effect, text: impl Into<String>) -> Self {
        Self {
            effect,
            text: text.into(),
        }
    }
}

/// What a level answers for an act: its state, and whether an Ask is "once a turn" (a
/// confirmed card then covers later runs in the turn, so it asks less than a plain Ask).
type Answer = (State, bool);

/// The answer `level` gives `item` of `size`, by its own rows: an Always deny list is
/// compared apart ([`crate::security_settings_plan`]), so a level compared without it reads
/// as letting through at most what it lets through with it.
fn answer(level: &ApprovalLevel, item: &Item, size: Size) -> Answer {
    let verdict = level.decide_item(item, &[], size);
    (verdict.state, verdict.once_a_turn)
}

/// How much an answer lets through: Deny least, then Ask, Ask once a turn, Allow most.
fn rank((state, once): Answer) -> u8 {
    match state {
        State::Deny => 0,
        State::Ask if once => 2,
        State::Ask => 1,
        State::Allow => 3,
    }
}

/// An answer as the card writes it: `ask, once a turn`.
fn answer_word((state, once): Answer) -> String {
    if once && state == State::Ask {
        format!("{}, once a turn", state_word(state))
    } else {
        state_word(state).to_owned()
    }
}

/// The effect of an answer going from `before` to `after`.
fn moved(before: Answer, after: Answer) -> Effect {
    match rank(after).cmp(&rank(before)) {
        std::cmp::Ordering::Greater => Effect::Widens,
        std::cmp::Ordering::Less => Effect::Narrows,
        std::cmp::Ordering::Equal => Effect::Same,
    }
}

/// The line of something whose answer goes from `before` to `after`.
fn answered(what: String, before: Answer, after: Answer) -> Line {
    let (b, a) = (answer_word(before), answer_word(after));
    Line::new(moved(before, after), format!("{what}: {b} → {a}"))
}

/// The size of `item` under `table`: for a plugin's tool with no row, what its plugin
/// declares (`declared`, by dotted name).
pub fn sized(table: &RiskSizes, declared: &BTreeMap<String, Size>, item: &Item) -> Size {
    match declared.get(item.target()) {
        Some(size) if item.kind() == Kind::Tool => table.size_of_declared(item, *size),
        _ => table.size_of(item),
    }
}

/// A row as the card and the refusals name it: `` `program:*` · large ``.
pub fn row_text(item: &Item, condition: SizeCondition) -> String {
    match condition {
        SizeCondition::Any => format!("`{item}`"),
        SizeCondition::MediumOrLarge => format!("`{item}` · medium or large"),
        SizeCondition::Large => format!("`{item}` · large"),
    }
}

/// The line of a level that loses its last Ask row.
const NEVER_ASKS_NOW: &str = "no row asks any more, so the level never asks: giving a plugin a \
large permission, adding a large tool, deleting a workspace and the person's own cards go ahead \
without a card; only a deny refuses";

/// The line of a level that gains an Ask row after none.
const ASKS_AGAIN: &str = "a row asks again: giving a plugin a large permission, adding a large \
tool, deleting a workspace and the person's own cards ask again";

/// What differs between what `before` and `after` answer, one line per row whose acts are
/// answered differently, then the acts two glob rows share, then Everything else. Never
/// empty: two levels that differ only in rows nothing reaches say so.
pub fn level_lines(
    before: &ApprovalLevel,
    after: &ApprovalLevel,
    sizes: &RiskSizes,
    declared: &BTreeMap<String, Size>,
) -> Vec<Line> {
    let mut rows: Vec<(&Item, SizeCondition)> = Vec::new();
    for rule in before.rules.iter().chain(&after.rules) {
        if !rows.contains(&(&rule.item, rule.size)) {
            rows.push((&rule.item, rule.size));
        }
    }
    let mut lines: Vec<Line> = Vec::new();
    for (item, condition) in rows {
        // A glob is asked at each size its row admits; a value has one size.
        let tried: Vec<Size> = if item.is_glob() {
            [Size::Small, Size::Medium, Size::Large]
                .into_iter()
                .filter(|s| condition.admits(*s))
                .collect()
        } else {
            let size = sized(sizes, declared, item);
            condition.admits(size).then_some(size).into_iter().collect()
        };
        let changed: Vec<(Size, Answer, Answer)> = tried
            .iter()
            .map(|size| {
                (
                    *size,
                    answer(before, item, *size),
                    answer(after, item, *size),
                )
            })
            .filter(|(_, was, now)| was != now)
            .collect();
        let Some(&(_, was, now)) = changed.first() else {
            continue;
        };
        let alike = changed.iter().all(|(_, b, a)| (*b, *a) == (was, now));
        let new = if changed.len() == tried.len() && alike {
            let what = if item.is_glob() {
                row_text(item, condition)
            } else {
                format!("`{item}` ({})", tried[0])
            };
            vec![answered(what, was, now)]
        } else {
            changed
                .iter()
                .map(|(size, b, a)| answered(format!("`{item}` · {size}"), *b, *a))
                .collect()
        };
        push_new(&mut lines, new);
    }
    push_new(&mut lines, overlap_lines(before, after));
    if before.everything_else != after.everything_else {
        lines.push(answered(
            "Everything else".to_owned(),
            (before.everything_else, false),
            (after.everything_else, false),
        ));
    }
    // A level with no Ask row never asks: no locked row and no card of the person's applies.
    match (before.never_asks(), after.never_asks()) {
        (false, true) => lines.push(Line::new(Effect::Widens, NEVER_ASKS_NOW)),
        (true, false) => lines.push(Line::new(Effect::Narrows, ASKS_AGAIN)),
        _ => {}
    }
    if lines.is_empty() {
        lines.push(Line::new(
            Effect::Same,
            "the rows change, but no act they name is answered differently",
        ));
    }
    lines
}

fn push_new(lines: &mut Vec<Line>, new: Vec<Line>) {
    for line in new {
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
}

/// The acts two glob rows both name, neither naming all of the other's: no probe asks them,
/// so where the rows of those two items differ between the levels (one added, removed, moved
/// past the other, or answering otherwise) and do not all answer alike, the shared acts may be
/// answered differently. Said as "may widen" rather than worked out act by act: an exact
/// answer needs every region the rows cut, which the card does not compute.
fn overlap_lines(before: &ApprovalLevel, after: &ApprovalLevel) -> Vec<Line> {
    let mut globs: Vec<&Item> = Vec::new();
    for rule in before.rules.iter().chain(&after.rules) {
        if rule.item.is_glob() && !globs.contains(&&rule.item) {
            globs.push(&rule.item);
        }
    }
    let of = |level: &ApprovalLevel, a: &Item, b: &Item| -> Vec<Rule> {
        let rules = level.rules.iter();
        rules
            .filter(|r| r.item == *a || r.item == *b)
            .cloned()
            .collect()
    };
    let mut lines = Vec::new();
    for (at, &a) in globs.iter().enumerate() {
        for &b in &globs[at + 1..] {
            // Cheap first: two rows that did not change share nothing new, and the overlap
            // search below can be long for long globs.
            let (was, now) = (of(before, a, b), of(after, a, b));
            if was == now || a.covers(b) || b.covers(a) || !a.may_overlap(b) {
                continue;
            }
            let both: Vec<&Rule> = was.iter().chain(&now).collect();
            let shares_a_size = both.iter().any(|x| {
                both.iter().any(|y| {
                    x.item != y.item
                        && [Size::Small, Size::Medium, Size::Large]
                            .into_iter()
                            .any(|s| x.size.admits(s) && y.size.admits(s))
                })
            });
            let first = (both[0].state, both[0].once_a_turn);
            let alike = both.iter().all(|r| (r.state, r.once_a_turn) == first);
            if !shares_a_size || alike {
                continue;
            }
            lines.push(Line::new(
                Effect::MayWiden,
                format!(
                    "acts that both `{a}` and `{b}` name: their rows change, so these may be \
                     answered differently; the card does not work out which way"
                ),
            ));
        }
    }
    lines
}

/// What differs between the sizes `before` and `after` give `items` (the rows set or
/// removed), judged by what each of `levels` (a name, and the level as it answers) answers the
/// item at each size: a size moves an act past a rule's size condition, which may widen in one
/// level and narrow in another, so the size order alone says nothing. A glob row also sizes
/// the acts it names and the rows of a level inside it, each asked at its own sizes, and the
/// acts sized after any of those, adding a tool or granting an item ([`probes`]). A glob item
/// one of the levels names only in part, or another row of the table sizes in part, may be
/// answered differently beyond what is asked: said as "may widen", as are the grants of a
/// plugin that two of a level's grant rows name by plugin globs neither covering the other
/// ([`grant_overlaps`]).
pub fn size_lines(
    before: &RiskSizes,
    after: &RiskSizes,
    declared: &BTreeMap<String, Size>,
    items: &[Item],
    levels: &[(String, ApprovalLevel)],
) -> Vec<Line> {
    let row = |table: &RiskSizes, item: &Item| {
        let found = table.rows().iter().find(|r| r.item == *item);
        found.map(|r| r.size)
    };
    let mut lines = Vec::new();
    for item in items {
        let (had, has) = (row(before, item), row(after, item));
        if had == has {
            continue;
        }
        let (was, now) = (sized(before, declared, item), sized(after, declared, item));
        let what = match (had, has) {
            (Some(_), None) => format!("`{item}`, its row removed"),
            (None, Some(_)) => format!("`{item}`, a new row"),
            _ => format!("`{item}`"),
        };
        let asked = probes((before, after), declared, item, (was, now), levels);
        let glob = item.is_glob();
        // Acts it shares with another row of the table may change size whatever the probes
        // find; it matters only to a level that answers its acts by size.
        let sized_in_part = glob
            && (crossed(before, item) || crossed(after, item))
            && levels.iter().any(|(_, l)| size_matters(l, item));
        if asked.is_empty() && !sized_in_part {
            // Nothing it sizes is sized otherwise: no answer can move.
            lines.push(Line::new(Effect::Same, format!("{what}: stays {now}")));
            continue;
        }
        let head = if was == now {
            format!("{what}: stays {now}")
        } else {
            format!("{what}: {was} → {now}")
        };
        let mut moves = false;
        for probe in &asked {
            for (effect, said) in by_effect(levels, probe) {
                moves = true;
                let text = format!("{head}; {}{}", probe.label, said.join(", "));
                lines.push(Line::new(effect, text));
            }
        }
        // A row's own item, or the item its grant gives or the tool it adds, sized by `item`.
        let in_part = |level: &ApprovalLevel| {
            let named = level.rules.iter().flat_map(|r| named_by(&r.item));
            named
                .filter(|n| !n.covers(item) && !item.covers(n))
                .any(|n| n.may_overlap(item))
        };
        let named_in_part = glob && levels.iter().any(|(_, l)| in_part(l));
        if named_in_part {
            lines.push(Line::new(
                Effect::MayWiden,
                format!(
                    "{head}: acts it sizes that a level's row names only in part may be \
                     answered differently; the card does not work out which way"
                ),
            ));
        }
        if sized_in_part {
            lines.push(Line::new(
                Effect::MayWiden,
                format!(
                    "{head}: acts it sizes that another row of the table sizes in part may \
                     change size, and be answered differently; the card does not work out \
                     which way"
                ),
            ));
        }
        let shared = grant_overlaps(levels, item);
        for (a, b) in &shared {
            lines.push(Line::new(
                Effect::MayWiden,
                format!(
                    "{head}: a plugin both `{a}` and `{b}` name may have its grant answered \
                     differently; the card does not work out which way"
                ),
            ));
        }
        if !moves && !named_in_part && !sized_in_part && shared.is_empty() {
            lines.push(Line::new(
                Effect::Same,
                format!("{head}; no level answers it differently"),
            ));
        }
    }
    lines
}

/// Whether the acts the glob `item` names may change size where another row of `table` sizes
/// them in part (the two share acts, neither covering the other): which of the two sizes a
/// shared act follows depends on the rows' precision, which the probes do not work out.
fn crossed(table: &RiskSizes, item: &Item) -> bool {
    table.rows().iter().any(|r| {
        r.item.kind() == item.kind()
            && !r.item.covers(item)
            && !item.covers(&r.item)
            && r.item.may_overlap(item)
    })
}

/// The pairs of a level's `plugin.grant` rows whose plugin globs share plugins, neither naming
/// all of the other's (`doc*` and `*ker` both name `docker`), whose items may both be acts of
/// `item`, and which answer otherwise, one of them by size: the grant probes ask each plugin pattern apart, so
/// which of the two answers a plugin both name, at the new size, is not worked out.
fn grant_overlaps(levels: &[(String, ApprovalLevel)], item: &Item) -> Vec<(Item, Item)> {
    if !grantable(item.kind()) {
        return Vec::new();
    }
    // The plugin pattern and the item given, `None` for any item, of a grant row reaching
    // `item`'s acts.
    fn parts<'a>(r: &'a Rule, item: &Item) -> Option<(&'a str, Option<&'a Item>)> {
        match r.item.grant_parts() {
            Some((owner, None)) => Some((owner, None)),
            Some((owner, Some(given))) if given.may_overlap(item) => Some((owner, Some(given))),
            _ => None,
        }
    }
    let mut pairs = Vec::new();
    for (_, level) in levels {
        let rows: Vec<(&Rule, (&str, Option<&Item>))> = level
            .rules
            .iter()
            .filter_map(|r| parts(r, item).map(|p| (r, p)))
            .collect();
        for (at, (a, (owner_a, given_a))) in rows.iter().enumerate() {
            for (b, (owner_b, given_b)) in &rows[at + 1..] {
                let answers = |r: &Rule| (r.state, r.once_a_turn, r.size);
                // Two rows that admit every size answer a plugin both name alike at any size.
                let by_size = (a.size, b.size) != (SizeCondition::Any, SizeCondition::Any);
                let same_acts = || match (given_a, given_b) {
                    (Some(x), Some(y)) => x.may_overlap(y),
                    _ => true,
                };
                // Cheap checks first: `globs_meet` walks both patterns, for up to every pair
                // of a level's rows.
                let crossed = by_size
                    && answers(a) != answers(b)
                    && same_acts()
                    && !text_covers(owner_a, owner_b)
                    && !text_covers(owner_b, owner_a)
                    && globs_meet(owner_a, owner_b);
                let pair = || (a.item.clone(), b.item.clone());
                if crossed && !pairs.contains(&pair()) {
                    pairs.push(pair());
                }
            }
        }
    }
    pairs
}

/// Whether `level` answers the acts of `item` differently at some size: only then can a size
/// it cannot work out matter.
fn size_matters(level: &ApprovalLevel, item: &Item) -> bool {
    let small = answer(level, item, Size::Small);
    [Size::Medium, Size::Large]
        .into_iter()
        .any(|size| answer(level, item, size) != small)
}

/// The levels whose answer to `probe` moves, grouped: those it widens, then those it narrows.
fn by_effect(levels: &[(String, ApprovalLevel)], probe: &Probe) -> Vec<(Effect, Vec<String>)> {
    let (mut widens, mut narrows) = (Vec::new(), Vec::new());
    for (name, level) in levels {
        let b = answer(level, &probe.item, probe.before);
        let a = answer(level, &probe.item, probe.after);
        let said = format!("{name}: {} → {}", answer_word(b), answer_word(a));
        match moved(b, a) {
            Effect::Widens => widens.push(said),
            Effect::Narrows => narrows.push(said),
            _ => {}
        }
    }
    [(Effect::Widens, widens), (Effect::Narrows, narrows)]
        .into_iter()
        .filter(|(_, said)| !said.is_empty())
        .collect()
}

#[cfg(test)]
#[path = "security_settings_effects_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "security_settings_probes_tests.rs"]
mod probes_tests;
