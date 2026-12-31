//! `papote-server`'s tree out of the whole process table: who descends from the root, in what
//! order the tab draws them, and which ancestors a filtered row keeps for context.
//!
//! Windows keeps a dead parent's PID in its children and reuses PIDs, so a process listed as
//! the child of a live PID may predate it: such a link is not followed (a child never starts
//! before its parent). A process whose parent ended is out of the tree, as the system no longer
//! links it to the server.

use std::collections::{HashMap, HashSet};

/// One line of the process table, as far as the tree needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub pid: u32,
    /// The parent PID the system lists, maybe stale.
    pub parent: Option<u32>,
    /// Start time, seconds since the Unix epoch; 0 when unknown.
    pub start: u64,
}

/// One entry of the table as the system library lists it: a process, or on Linux maybe one of
/// a process's threads (sysinfo lists a task as an entry of its own, its process as parent and
/// the process's whole memory as its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listed {
    pub row: Row,
    /// A thread of the process `row.parent` (a Linux task), not a process.
    pub thread: bool,
}

/// The processes of `listed`: every thread left out, so a process is counted once, and a
/// parent recorded as a thread replaced by that thread's process, so its child stays in the
/// tree (Linux records a process's parent, never a thread, so this is a guard).
pub fn processes(listed: &[Listed]) -> Vec<Row> {
    let process_of: HashMap<u32, Option<u32>> = listed
        .iter()
        .filter(|l| l.thread)
        .map(|l| (l.row.pid, l.row.parent))
        .collect();
    listed
        .iter()
        .filter(|l| !l.thread)
        .map(|l| Row {
            parent: l
                .row
                .parent
                .and_then(|p| process_of.get(&p).copied().unwrap_or(Some(p))),
            ..l.row
        })
        .collect()
}

/// A process of the tree: its PID, its parent in the tree (`None` for the root) and its depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Member {
    pub pid: u32,
    pub parent: Option<u32>,
    pub depth: usize,
}

/// The root and every process that descends from it, breadth first (a parent always before
/// its children). Empty when `root` is not in `rows`.
pub fn descendants(root: u32, rows: &[Row]) -> Vec<Member> {
    let by_pid: HashMap<u32, &Row> = rows.iter().map(|r| (r.pid, r)).collect();
    let Some(root_row) = by_pid.get(&root) else {
        return Vec::new();
    };
    let mut children: HashMap<u32, Vec<&Row>> = HashMap::new();
    for row in rows {
        if let Some(parent) = row.parent.filter(|p| *p != row.pid) {
            children.entry(parent).or_default().push(row);
        }
    }
    let mut out = vec![Member {
        pid: root,
        parent: None,
        depth: 0,
    }];
    let mut seen = HashSet::from([root]);
    let mut next = 0;
    let mut starts = HashMap::from([(root, root_row.start)]);
    while let Some(&Member { pid, depth, .. }) = out.get(next) {
        next += 1;
        let parent_start = starts[&pid];
        for child in children.get(&pid).into_iter().flatten() {
            if !born_after(child.start, parent_start) || !seen.insert(child.pid) {
                continue;
            }
            starts.insert(child.pid, child.start);
            out.push(Member {
                pid: child.pid,
                parent: Some(pid),
                depth: depth + 1,
            });
        }
    }
    out
}

/// Whether a child started at `child` can be the child of a parent started at `parent` (both
/// in whole seconds, so equal is allowed; an unknown time, 0, is taken on trust).
fn born_after(child: u64, parent: u64) -> bool {
    child == 0 || parent == 0 || child >= parent
}

/// The members in the order the tab draws a tree: depth first from the root, siblings by
/// `weight` (memory), heaviest first, then by PID. Members whose parent is not among them come
/// after, as roots of their own.
pub fn draw_order(members: &[Member], weight: impl Fn(u32) -> u64) -> Vec<Member> {
    let present: HashSet<u32> = members.iter().map(|m| m.pid).collect();
    let mut children: HashMap<Option<u32>, Vec<Member>> = HashMap::new();
    for m in members {
        let parent = m.parent.filter(|p| present.contains(p));
        children.entry(parent).or_default().push(*m);
    }
    for list in children.values_mut() {
        list.sort_by(|a, b| weight(b.pid).cmp(&weight(a.pid)).then(a.pid.cmp(&b.pid)));
    }
    let mut out = Vec::with_capacity(members.len());
    let mut stack: Vec<Member> = children.remove(&None).unwrap_or_default();
    stack.reverse();
    while let Some(m) = stack.pop() {
        out.push(m);
        if let Some(mut kids) = children.remove(&Some(m.pid)) {
            kids.reverse();
            stack.extend(kids);
        }
    }
    out
}

/// `chosen` and every ancestor of it among `members`: what a filtered tree shows. The second
/// set holds the ancestors added only for context (drawn greyed).
pub fn with_ancestors(members: &[Member], chosen: &HashSet<u32>) -> (HashSet<u32>, HashSet<u32>) {
    let parent_of: HashMap<u32, Option<u32>> = members.iter().map(|m| (m.pid, m.parent)).collect();
    let mut kept = chosen.clone();
    let mut context = HashSet::new();
    for &pid in chosen {
        let mut at = parent_of.get(&pid).copied().flatten();
        // An ancestor already kept has its own ancestors kept, or will (a chosen one).
        while let Some(p) = at.filter(|p| kept.insert(*p)) {
            context.insert(p);
            at = parent_of.get(&p).copied().flatten();
        }
    }
    (kept, context)
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tests;
