//! What a change of one Risk sizes row asks each level ([`crate::security_settings_effects`]):
//! the acts whose size it moves, each with its size before and after.
//!
//! Besides the row's own item, and for a glob the acts and level rows inside it, an act
//! moves with it when its size is taken from the item's: adding a tool is judged at the
//! tool's size (`tool.add:<tool>`), and adding an item to a plugin's Granted list at the
//! item's (`plugin.grant:<plugin>:<item>`, step ③ of an access). Those are asked too, or a
//! size made smaller would let `papote.request_tool` or `papote.request_permission` through
//! with no line saying so.

use crate::permission_items::{ApprovalLevel, Item, Kind, RiskSizes, Size, sized_core_tools};
use crate::permission_tools::grantable;
use crate::plugin::permissions::HostOs;
use crate::security_settings_effects::sized;
use std::collections::BTreeMap;

/// One question a size change asks each level: `item` at the size `before`, then `after`.
/// `label` names it on the line; empty for the changed row's own item.
pub(crate) struct Probe {
    pub(crate) item: Item,
    pub(crate) before: Size,
    pub(crate) after: Size,
    pub(crate) label: String,
}

/// What a change of `item`'s row (sized `was` then `now`) asks the levels, each sized
/// otherwise: the item itself; for a glob, the acts it names that no more specific row sizes
/// (a kind's bare `*` row sizes only globs, so they may move while the glob stays), and every
/// item inside it that a level's row names (the item a `plugin.grant` row gives included), a
/// plugin declares as a tool, or Papote sizes as a core tool, each at its own sizes; then the
/// acts sized after each of those ([`derived`]). Empty: nothing it sizes changes size, which
/// proves no answer moves.
pub(crate) fn probes(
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
    if item.is_glob() {
        asked.extend(inside((before, after), declared, item, (was, now), levels));
    }
    let derived: Vec<Probe> = asked.iter().flat_map(|p| derived(p, levels)).collect();
    asked.extend(derived);
    asked
}

/// For a glob `item`: the acts it names that no more specific row sizes, and the items inside
/// it that a level's row (or the item a grant row gives), a plugin's declared tool or a sized
/// core tool names, each where its size moves.
fn inside(
    (before, after): (&RiskSizes, &RiskSizes),
    declared: &BTreeMap<String, Size>,
    item: &Item,
    (was, now): (Size, Size),
    levels: &[(String, ApprovalLevel)],
) -> Vec<Probe> {
    let mut asked = Vec::new();
    // Papote's sized core tools keep their own size where no row covers them: they are asked
    // by name below, so this line speaks only of the other acts.
    let others = if core_tools(item.kind()).any(|t| item.covers(&t)) {
        "the acts it names besides Papote's sized tools"
    } else {
        "the acts it names"
    };
    let (acts_was, acts_now) = (acts_size(before, item), acts_size(after, item));
    if acts_was != acts_now && (acts_was, acts_now) != (was, now) {
        asked.push(Probe {
            item: item.clone(),
            before: acts_was,
            after: acts_now,
            label: format!("{others}, {acts_was} → {acts_now}: "),
        });
    }
    let mut inside: Vec<Item> = Vec::new();
    let named = levels
        .iter()
        .flat_map(|(_, l)| l.rules.iter().flat_map(|r| named_by(&r.item)));
    let tools = declared
        .keys()
        .filter_map(|name| Item::with_kind(Kind::Tool, name, HostOs::current()).ok());
    for found in named.chain(tools).chain(core_tools(item.kind())) {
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

/// The acts judged at `probe`'s size, which move with it: adding its tool to a conversation
/// (`tool.add`, at the tool's size), and adding its item to a plugin's Granted list
/// (`plugin.grant`, at the item's size, for a kind a plugin is granted), for any plugin and
/// for each plugin or plugin glob a level's row names, since such a row answers those
/// plugins' grants alone.
fn derived(probe: &Probe, levels: &[(String, ApprovalLevel)]) -> Vec<Probe> {
    let item = &probe.item;
    let mut acts = Vec::new();
    if item.kind() == Kind::Tool
        && let Ok(add) = Item::with_kind(Kind::ToolAdd, item.target(), HostOs::current())
    {
        acts.push(add);
    }
    if !grantable(item.kind()) {
        return framed(probe, acts);
    }
    let mut owners = vec!["*"];
    for (_, level) in levels {
        for rule in &level.rules {
            // A glob owner (`doc*`) too: its row answers the plugins it names, which the
            // bare `*` probe does not reach.
            if let Some((owner, _)) = rule.item.grant_parts()
                && !owners.contains(&owner)
            {
                owners.push(owner);
            }
        }
    }
    acts.extend(owners.iter().filter_map(|o| Item::grant(o, item).ok()));
    framed(probe, acts)
}

/// The items a level's row `rule` names whose size moves its answer: the row's own item, the
/// item a `plugin.grant` row gives (its size moves the grant's), and the tool a `tool.add` row
/// adds (adding is sized as calling it).
pub(crate) fn named_by(rule: &Item) -> impl Iterator<Item = Item> {
    let given = rule.grant_parts().and_then(|(_, given)| given.cloned());
    let added = (rule.kind() == Kind::ToolAdd)
        .then(|| Item::with_kind(Kind::Tool, rule.target(), HostOs::current()).ok())
        .flatten();
    std::iter::once(rule.clone()).chain(given).chain(added)
}

/// Papote's sized core tools as items of `kind`, for `tool` and `tool.add` (adding one is
/// sized as calling it); none for another kind.
fn core_tools(kind: Kind) -> impl Iterator<Item = Item> {
    let tools = matches!(kind, Kind::Tool | Kind::ToolAdd).then(sized_core_tools);
    let tools = tools.into_iter().flatten();
    tools.filter_map(move |name| Item::with_kind(kind, &name, HostOs::current()).ok())
}

/// `acts` asked at `probe`'s sizes, each named on its line.
fn framed(probe: &Probe, acts: Vec<Item>) -> Vec<Probe> {
    acts.into_iter()
        .map(|act| Probe {
            label: format!("`{act}`, {} → {}: ", probe.before, probe.after),
            item: act,
            before: probe.before,
            after: probe.after,
        })
        .collect()
}

/// The size `table` gives an act `glob` names that no row more specific than the glob's own
/// sizes: the most specific row that covers the glob, a kind's bare `*` left out (it sizes
/// only globs), else the kind's size, as [`RiskSizes::size_of`] sizes a value. Papote's sized
/// core tools are left out of it, not folded in as `size_of` folds them into a glob's own
/// size: [`inside`] asks each by name at its real sizes, and folding them in here would hide
/// the change of every other act the glob names (`papote.ask` once a `tool:papote.*` row goes).
fn acts_size(table: &RiskSizes, glob: &Item) -> Size {
    let rows = table.rows().iter();
    rows.filter(|r| r.item.kind() == glob.kind() && r.item.covers(glob))
        .filter(|r| r.item.target() != "*")
        .max_by_key(|r| (r.item.precision(), r.size))
        .map_or_else(|| Size::of_kind(glob.kind()), |r| r.size)
}
