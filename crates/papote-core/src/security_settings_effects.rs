//! What a change of a security setting comes to, in words the gate's card shows
//! ([`crate::security_settings_plan`]): each [`Line`] says whether it **widens** (agents do
//! more without asking the person) or **narrows** (they do less, or are asked more).
//!
//! A level is compared by what it answers, not by its rows: every row of the level before and
//! after is asked of both, at each size the row admits, and a line is written where the answer
//! differs. So a row moved above another, or removed, reads as what it lets through. It is
//! sound for the acts the rows name; an act no row names is covered by "Everything else".

use crate::permission_items::{ApprovalLevel, Item, Kind, RiskSizes, Size, SizeCondition, State};
use crate::security_settings_tool::state_word;
use std::collections::BTreeMap;

/// Which way a line moves what agents may do without the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// More is done without asking.
    Widens,
    /// Less is done without asking.
    Narrows,
    /// Neither: nothing is answered differently.
    Same,
}

impl Effect {
    /// The word the card starts the line with.
    pub fn word(self) -> &'static str {
        match self {
            Effect::Widens => "Widens",
            Effect::Narrows => "Narrows",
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

/// How much a state lets through: Deny least, Allow most.
fn rank(state: State) -> u8 {
    match state {
        State::Deny => 0,
        State::Ask => 1,
        State::Allow => 2,
    }
}

/// The line of something whose answer goes from `before` to `after`.
fn answered(what: String, before: State, after: State) -> Line {
    let effect = match rank(after).cmp(&rank(before)) {
        std::cmp::Ordering::Greater => Effect::Widens,
        std::cmp::Ordering::Less => Effect::Narrows,
        std::cmp::Ordering::Equal => Effect::Same,
    };
    let (before, after) = (state_word(before), state_word(after));
    Line::new(effect, format!("{what}: {before} → {after}"))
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
/// answered differently, then Everything else. Never empty: two levels that differ only in
/// rows nothing reaches say so.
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
        let moved: Vec<(Size, State, State)> = tried
            .iter()
            .map(|size| {
                let was = before.decide_item(item, *size).state;
                (*size, was, after.decide_item(item, *size).state)
            })
            .filter(|(_, was, now)| was != now)
            .collect();
        let Some(&(_, was, now)) = moved.first() else {
            continue;
        };
        let alike = moved.iter().all(|(_, b, a)| (*b, *a) == (was, now));
        let new = if moved.len() == tried.len() && alike {
            let what = if item.is_glob() {
                row_text(item, condition)
            } else {
                format!("`{item}` ({})", tried[0])
            };
            vec![answered(what, was, now)]
        } else {
            moved
                .iter()
                .map(|(size, b, a)| answered(format!("`{item}` · {size}"), *b, *a))
                .collect()
        };
        for line in new {
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    if before.everything_else != after.everything_else {
        lines.push(answered(
            "Everything else".to_owned(),
            before.everything_else,
            after.everything_else,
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

/// What differs between the sizes `before` and `after` give `items` (the rows set or
/// removed): a smaller size widens, since a level's rule on larger acts no longer reaches the
/// item; a larger one narrows.
pub fn size_lines(
    before: &RiskSizes,
    after: &RiskSizes,
    declared: &BTreeMap<String, Size>,
    items: &[Item],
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
        let line = match now.cmp(&was) {
            std::cmp::Ordering::Less => Line::new(Effect::Widens, format!("{what}: {was} → {now}")),
            std::cmp::Ordering::Greater => {
                Line::new(Effect::Narrows, format!("{what}: {was} → {now}"))
            }
            std::cmp::Ordering::Equal => Line::new(Effect::Same, format!("{what}: stays {now}")),
        };
        lines.push(line);
    }
    lines
}
