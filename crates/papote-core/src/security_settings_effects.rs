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
    ApprovalLevel, Item, Kind, RiskSizes, Rule, Size, SizeCondition, State,
};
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

/// The answer `level` gives `item` of `size`.
fn answer(level: &ApprovalLevel, item: &Item, size: Size) -> Answer {
    let verdict = level.decide_item(item, size);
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
/// the acts it names and the rows of a level inside it, each asked at its own sizes
/// ([`probes`]); a glob item one of the levels names only in part may be answered differently
/// beyond what is asked: said as "may widen".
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
        if asked.is_empty() {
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
        let in_part = |level: &ApprovalLevel| {
            let rules = level.rules.iter();
            rules
                .filter(|r| !r.item.covers(item) && !item.covers(&r.item))
                .any(|r| r.item.may_overlap(item))
        };
        if item.is_glob() && levels.iter().any(|(_, l)| in_part(l)) {
            lines.push(Line::new(
                Effect::MayWiden,
                format!(
                    "{head}: acts it sizes that a level's row names only in part may be \
                     answered differently; the card does not work out which way"
                ),
            ));
        } else if !moves {
            lines.push(Line::new(
                Effect::Same,
                format!("{head}; no level answers it differently"),
            ));
        }
    }
    lines
}

/// One question a size change asks each level: `item` at the size `before`, then `after`.
/// `label` names it on the line; empty for the changed row's own item.
struct Probe {
    item: Item,
    before: Size,
    after: Size,
    label: String,
}

/// What a change of `item`'s row (sized `was` then `now`) asks the levels, each sized
/// otherwise: the item itself; for a glob, the acts it names that no more specific row sizes
/// (a kind's bare `*` row sizes only globs, so they may move while the glob stays), and every
/// item a level's row or a plugin's declared tool names inside it, at its own sizes. Empty:
/// nothing it sizes changes size, which proves no answer moves.
fn probes(
    (before, after): (&RiskSizes, &RiskSizes),
    declared: &BTreeMap<String, Size>,
    item: &Item,
    (was, now): (Size, Size),
    levels: &[(String, ApprovalLevel)],
) -> Vec<Probe> {
    let mut asked = Vec::new();
    if was != now {
        asked.push(Probe {
            item: item.clone(),
            before: was,
            after: now,
            label: String::new(),
        });
    }
    if !item.is_glob() {
        return asked;
    }
    let (acts_was, acts_now) = (acts_size(before, item), acts_size(after, item));
    if acts_was != acts_now && (acts_was, acts_now) != (was, now) {
        asked.push(Probe {
            item: item.clone(),
            before: acts_was,
            after: acts_now,
            label: format!("the acts it names, {acts_was} → {acts_now}: "),
        });
    }
    let mut inside: Vec<Item> = Vec::new();
    let named = levels
        .iter()
        .flat_map(|(_, l)| l.rules.iter().map(|r| r.item.clone()));
    let tools = declared.keys().filter_map(|name| {
        Item::with_kind(
            Kind::Tool,
            name,
            crate::plugin::permissions::HostOs::current(),
        )
        .ok()
    });
    for found in named.chain(tools) {
        if found != *item
            && found.kind() == item.kind()
            && item.covers(&found)
            && !inside.contains(&found)
        {
            inside.push(found);
        }
    }
    for found in inside {
        let (b, a) = (
            sized(before, declared, &found),
            sized(after, declared, &found),
        );
        if b != a {
            let label = format!("`{found}`, {b} → {a}: ");
            asked.push(Probe {
                item: found,
                before: b,
                after: a,
                label,
            });
        }
    }
    asked
}

/// The size `table` gives an act `glob` names that no row more specific than the glob's own
/// sizes: the most specific row that covers the glob, a kind's bare `*` left out (it sizes
/// only globs), else the kind's size, as [`RiskSizes::size_of`] sizes a value.
fn acts_size(table: &RiskSizes, glob: &Item) -> Size {
    let rows = table.rows().iter();
    rows.filter(|r| r.item.kind() == glob.kind() && r.item.covers(glob))
        .filter(|r| r.item.target() != "*")
        .max_by_key(|r| (r.item.precision(), r.size))
        .map_or_else(|| Size::of_kind(glob.kind()), |r| r.size)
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
