// The Processes page's model, pure so it is tested in Node: the page's own query (filter, kind,
// sort, flat), the `pid:` filter, the tree built from `processes`' rows by `parentPid`, and the
// rows to draw, sorted within each parent (or globally when flat), filtered and collapsed.
//
// Filtering keeps a process that matches, and what it started (a child is its parent's); in the
// tree its ancestors stay too, greyed, so a match is seen in its place (mockup monitor-plugin#culprit).

import { KINDS, isKind, type Kind, type OtherProc, type Proc, type Processes } from "../../shared/answers.ts";
import { conversationOf, type Owner } from "../../shared/owner.ts";

export type SortKey = "name" | "pid" | "kind" | "cpu" | "memory" | "uptime";
export const SORT_KEYS: readonly SortKey[] = ["name", "pid", "kind", "cpu", "memory", "uptime"];
export type Direction = "asc" | "desc";

/** The page's part of the address: `/monitor/processes[/<pid>]?filter=…&kind=…&sort=…&dir=…&view=flat`. */
export interface Query {
  filter: string;
  kind: Kind | null;
  sort: SortKey;
  dir: Direction;
  flat: boolean;
  /** "All processes": also list the computer's other processes (`?all=1`). */
  all: boolean;
}

/** The order a column sorts in first: names and kinds A to Z, numbers largest first. */
export function defaultDirection(sort: SortKey): Direction {
  return sort === "name" || sort === "kind" ? "asc" : "desc";
}

/** The page's query read from the address; anything unknown is the default (memory, tree). */
export function readQuery(q: Readonly<Record<string, string>>): Query {
  const sort = (SORT_KEYS as readonly string[]).includes(q.sort ?? "") ? (q.sort as SortKey) : "memory";
  const dir = q.dir === "asc" || q.dir === "desc" ? q.dir : defaultDirection(sort);
  return { filter: q.filter ?? "", kind: isKind(q.kind) ? q.kind : null, sort, dir, flat: q.view === "flat", all: q.all === "1" };
}

/** The query as address parameters, defaults left out so a plain address stays plain. */
export function writeQuery(q: Query): Record<string, string> {
  const out: Record<string, string> = {};
  if (q.filter !== "") out.filter = q.filter;
  if (q.kind) out.kind = q.kind;
  if (q.sort !== "memory") out.sort = q.sort;
  if (q.dir !== defaultDirection(q.sort)) out.dir = q.dir;
  if (q.flat) out.view = "flat";
  if (q.all) out.all = "1";
  return out;
}

/** A filter: PIDs (`pid:17702`, `pid:1,2`) or words matched in the name, the PID and the command line. */
export type Filter = { kind: "none" } | { kind: "pid"; pids: number[] } | { kind: "text"; words: string[] };

/** Reads the filter box. `pid:` with no valid number matches nothing rather than everything. */
export function parseFilter(text: string): Filter {
  const t = text.trim();
  if (t === "") return { kind: "none" };
  const pid = /^pid\s*:(.*)$/i.exec(t);
  if (pid) {
    const pids = (pid[1] ?? "").split(/[\s,]+/).filter((s) => /^\d+$/.test(s)).map(Number);
    return { kind: "pid", pids };
  }
  return { kind: "text", words: t.toLowerCase().split(/\s+/).filter((w) => w !== "") };
}

/** What a text filter is matched against: name, script, PID, owner, executable and command line. */
function haystack(p: Proc): string {
  return [p.name, p.script ?? "", String(p.pid), ...ownerWords(p.owner), p.exe ?? "", ...(p.command ?? [])].join(" ").toLowerCase();
}

/** What names an owner in the filter: a conversation's title and id, a plugin's id. */
function ownerWords(o: Owner | null): string[] {
  const c = conversationOf(o);
  if (c) return [c.title ?? "", c.id];
  return o?.kind === "plugin" ? [o.id] : [];
}

/** Whether `p` matches `f` (every word somewhere, or one of the PIDs). */
export function matches(p: Proc, f: Filter): boolean {
  if (f.kind === "none") return true;
  if (f.kind === "pid") return f.pids.includes(p.pid);
  const h = haystack(p);
  return f.words.every((w) => h.includes(w));
}

/** A process in the tree: its children, in the answer's order until sorted. */
export interface TreeNode {
  proc: Proc;
  children: TreeNode[];
}

/** The tree from the rows by `parentPid`; a row whose parent is not listed is a root. */
export function buildTree(procs: readonly Proc[]): TreeNode[] {
  const nodes = new Map<number, TreeNode>();
  for (const p of procs) if (!nodes.has(p.pid)) nodes.set(p.pid, { proc: p, children: [] });
  // Each node's parent as placed so far: a parent reached again going up from itself would make
  // a loop (PIDs reused), so that node is a root instead.
  const up = new Map<number, number>();
  const roots: TreeNode[] = [];
  for (const node of nodes.values()) {
    const pid = node.proc.pid;
    const parentPid = node.proc.parentPid;
    const parent = parentPid !== null ? nodes.get(parentPid) : undefined;
    if (parent && parentPid !== null && !reaches(parentPid, pid, up)) {
      up.set(pid, parentPid);
      parent.children.push(node);
    } else {
      roots.push(node);
    }
  }
  return roots;
}

/** Whether going up from `from` by `up` reaches `target`. */
function reaches(from: number, target: number, up: ReadonlyMap<number, number>): boolean {
  let at: number | undefined = from;
  const seen = new Set<number>();
  while (at !== undefined && !seen.has(at)) {
    if (at === target) return true;
    seen.add(at);
    at = up.get(at);
  }
  return false;
}

/** `a` before `b` in `sort` ascending; ties by PID so the order is steady between samples. */
export function compare(a: Proc, b: Proc, sort: SortKey): number {
  const by = (): number => {
    switch (sort) {
      case "name": return a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
      case "pid": return a.pid - b.pid;
      case "kind": return KINDS.indexOf(a.kind) - KINDS.indexOf(b.kind);
      case "cpu": return a.cpuPercent - b.cpuPercent;
      case "memory": return a.rssBytes - b.rssBytes;
      // Uptime ascending is the youngest first: the latest start.
      case "uptime": return b.startedAt - a.startedAt;
    }
  };
  return by() || a.pid - b.pid;
}

/** A row to draw. */
export interface Row {
  proc: Proc;
  /** Its level in the tree: 0 for a root and in the flat list (the table draws the guides). */
  depth: number;
  /** It has children in the tree (it can collapse); false in the flat list. */
  parent: boolean;
  expanded: boolean;
  /** Shown only to place a match: greyed. */
  context: boolean;
  /** One of the computer's other processes: no kind, no children, no history. */
  other?: boolean;
}

/** The header row of the other processes' group. */
export interface GroupRow {
  group: true;
  /** The other processes the filter keeps. */
  count: number;
  /** Those drawn: the first OTHERS_DRAWN of them, in the chosen order. */
  drawn: number;
  total: number;
  cpuPercent: number;
  rssBytes: number;
}

/**
 * The most other processes the table draws, in the chosen order: a computer runs hundreds, and
 * drawing them all at once goes over the 1 MB a view may send in one message (batch-too-large).
 * The filter reaches the rest.
 */
export const OTHERS_DRAWN = 50;

/** What the table draws: Papote's rows, then the group header and the other processes. */
export type TableRow = Row | GroupRow;

export function isGroup(r: TableRow): r is GroupRow {
  return "group" in r;
}

export interface Shown {
  rows: Row[];
  /** The processes the filter and kind keep (context rows not counted). */
  matched: number;
  total: number;
  /** The other processes' rows (flat, sorted) and their group header; empty and null when off. */
  others: Row[];
  group: GroupRow | null;
}

/** An other process as a `Proc`, so the filter, the sort and the table treat it like the rest. */
export function otherAsProc(o: OtherProc): Proc {
  return {
    pid: o.pid, parentPid: o.parentPid, depth: 0, name: o.name, kind: "other", counted: false,
    cpuPercent: o.cpuPercent, rssBytes: o.rssBytes, peakCpuPercent: o.cpuPercent, peakRssBytes: o.rssBytes,
    startedAt: o.startedAt, exe: o.exe, owner: null,
  };
}

/** The computer's other processes of the last answer, as rows. */
export function allOthers(p: Processes | null): Proc[] {
  return (p?.others ?? []).map(otherAsProc);
}

/** The other processes the page shows: none unless "All processes" is on in `query`. */
export function othersOf(p: Processes | null, query: Pick<Query, "all">): Proc[] {
  return query.all ? allOthers(p) : [];
}

/**
 * The rows to draw for `query`, with the PIDs in `collapsed` folded. A match keeps what it
 * started; in the tree its ancestors stay as greyed context.
 */
export function visibleRows(procs: readonly Proc[], query: Query, collapsed: ReadonlySet<number>, others: readonly Proc[] = [], othersTotal?: { cpuPercent: number; rssBytes: number }): Shown {
  const shown = papoteRows(procs, query, collapsed);
  if (!query.all) return { ...shown, others: [], group: null };
  // The other processes have no kind: a kind chosen leaves them out. They are flat, sorted and filtered like the rest.
  const filter = parseFilter(query.filter);
  const sign = query.dir === "asc" ? 1 : -1;
  const narrowed = query.kind !== null || filter.kind !== "none";
  const kept = query.kind !== null ? [] : others.filter((p) => matches(p, filter));
  const rows = kept.toSorted((a, b) => sign * compare(a, b, query.sort) || a.pid - b.pid)
    .map((proc): Row => ({ proc, depth: 0, parent: false, expanded: false, context: false, other: true }));
  // The totals are the computer's while nothing narrows the list, else the rows' own.
  const sum = (pick: (p: Proc) => number) => kept.reduce((n, p) => n + pick(p), 0);
  const drawn = rows.slice(0, OTHERS_DRAWN);
  const group: GroupRow | null = narrowed && rows.length === 0 ? null : {
    group: true,
    count: rows.length,
    drawn: drawn.length,
    total: others.length,
    cpuPercent: !narrowed && othersTotal ? othersTotal.cpuPercent : sum((p) => p.cpuPercent),
    rssBytes: !narrowed && othersTotal ? othersTotal.rssBytes : sum((p) => p.rssBytes),
  };
  return { ...shown, others: drawn, group };
}

function papoteRows(procs: readonly Proc[], query: Query, collapsed: ReadonlySet<number>): Omit<Shown, "others" | "group"> {
  const filter = parseFilter(query.filter);
  const roots = buildTree(procs);
  const keep = new Set<number>();
  const mark = (n: TreeNode, kept: boolean) => {
    const own = kept || matches(n.proc, filter);
    if (own && (query.kind === null || n.proc.kind === query.kind)) keep.add(n.proc.pid);
    for (const c of n.children) mark(c, own);
  };
  for (const r of roots) mark(r, false);
  const sign = query.dir === "asc" ? 1 : -1;
  const order = (a: TreeNode, b: TreeNode) => sign * compare(a.proc, b.proc, query.sort) || a.proc.pid - b.proc.pid;
  const total = new Set(procs.map((p) => p.pid)).size;
  if (query.flat) {
    const once = new Set<number>();
    const rows = procs.filter((p) => keep.has(p.pid) && !once.has(p.pid) && once.add(p.pid))
      .sort((a, b) => sign * compare(a, b, query.sort) || a.pid - b.pid)
      .map((proc): Row => ({ proc, depth: 0, parent: false, expanded: false, context: proc.context === true }));
    return { rows, matched: keep.size, total };
  }
  // A node is drawn when it is kept or holds a kept one below it.
  const holds = new Map<number, boolean>();
  const scan = (n: TreeNode): boolean => {
    let any = keep.has(n.proc.pid);
    for (const c of n.children) any = scan(c) || any;
    holds.set(n.proc.pid, any);
    return any;
  };
  for (const r of roots) scan(r);
  const rows: Row[] = [];
  const walk = (n: TreeNode, depth: number) => {
    const children = n.children.filter((c) => holds.get(c.proc.pid) === true).sort(order);
    const expanded = !collapsed.has(n.proc.pid);
    rows.push({ proc: n.proc, depth, parent: children.length > 0, expanded, context: !keep.has(n.proc.pid) || n.proc.context === true });
    if (!expanded) return;
    children.forEach((c) => { walk(c, depth + 1); });
  };
  const shownRoots = roots.filter((r) => holds.get(r.proc.pid) === true).sort(order);
  shownRoots.forEach((r) => { walk(r, 0); });
  return { rows, matched: keep.size, total };
}

/** How many processes of each kind there are (the chips' counts). */
export function kindCounts(procs: readonly Proc[]): Record<Kind, number> {
  const out = Object.fromEntries(KINDS.map((k) => [k, 0])) as Record<Kind, number>;
  for (const p of procs) out[p.kind] += 1;
  return out;
}

/** A process is active when it used CPU in the last sample: what reads 0.1% or more. */
export const ACTIVE_CPU = 0.05;

export function isActive(p: Proc): boolean {
  return p.cpuPercent >= ACTIVE_CPU;
}

/** The command line as one string, an argument with spaces quoted; null when not known. */
export function commandLine(p: Proc): string | null {
  let args: readonly string[] | null = null;
  if (p.command && p.command.length > 0) args = p.command;
  else if (p.exe) args = [p.exe];
  if (!args) return null;
  return args.map(quoteArg).join(" ");
}

/** An argument as typed in a shell: quoted when empty or holding a space or a quote. */
function quoteArg(a: string): string {
  if (a !== "" && !/[\s"]/.test(a)) return a;
  const escaped = a.replaceAll('"', String.raw`\"`);
  return '"' + escaped + '"';
}
