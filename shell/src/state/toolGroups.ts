// Tool calls in a row, folded into one collapsed group (ui/dock/ToolGroup.tsx), its summary saying
// which tools ran how many times. A run is read block by block, across replies: the finished calls
// at the end of a reply that opens with text, those of the replies that follow, and the ones that
// open the next reply before its text are one run. Tool results (role `tool`) draw nothing, so they
// never break a run; thinking between calls is folded with them; anything else ends it (text, a
// card, the person's message, a running or streaming reply). The group is drawn where its first
// call stands; a reply all of whose blocks are folded into a group drawn earlier is not drawn
// itself. Pure, so the rules are tested without a page.

/** What one piece of the timeline is, for grouping. */
export type UnitKind =
  /** A finished tool call: it joins a run. */
  | "call"
  /** Thinking or an empty text: folded in between two calls, else drawn as it is. */
  | "soft"
  /** Draws nothing (a tool result): it neither joins nor breaks a run. */
  | "silent"
  /** Anything else: it ends a run. */
  | "other";

/** A block of a reply that can be grouped (`message`, `block` its index), or a whole item that cannot (`message` null). */
export interface Unit {
  readonly message: string | null;
  readonly block: number;
  readonly kind: UnitKind;
}

/** A block folded into a group. */
export interface Member {
  readonly message: string;
  readonly block: number;
}

/** The fewest calls a group holds; one alone is drawn as it is. */
export const MIN_GROUP = 2;

/** A group's key, from its first call: it stays the same while the run grows. */
export function groupKey(first: Member): string {
  return `g:${first.message}:${first.block}`;
}

/** A reply's own block, among its parts. */
export function blockPart(index: number): string {
  return `b:${index}`;
}

export interface ToolLayout {
  /** The blocks of each group, by its key, in order. */
  readonly groups: Map<string, Member[]>;
  /**
   * The parts of each reply that has a folded block, in order: its own blocks (blockPart) and the
   * key of a group where the group's first call stands. A reply without an entry draws every block.
   */
  readonly parts: Map<string, string[]>;
  /** The replies whose every block is folded into a group drawn earlier: not drawn themselves. */
  readonly hidden: Set<string>;
}

/** The groups the runs of calls make, and where each of their blocks went. */
interface Runs {
  readonly groups: Map<string, Member[]>;
  /** The group key of a folded block, by `message#block`. */
  readonly groupOf: Map<string, string>;
  /** How many blocks each reply has, as far as the units show. */
  readonly blocksOf: Map<string, number>;
}

function collectRuns(units: readonly Unit[]): Runs {
  const groups = new Map<string, Member[]>();
  const groupOf = new Map<string, string>();
  const blocksOf = new Map<string, number>();
  let run: Member[] = [];
  let calls = 0;
  /** The soft blocks after the run's last call: folded only if another call follows. */
  let pending: Member[] = [];
  const flush = () => {
    const first = run[0];
    if (first !== undefined && calls >= MIN_GROUP) {
      const key = groupKey(first);
      groups.set(key, run);
      for (const m of run) groupOf.set(`${m.message}#${m.block}`, key);
    }
    run = [];
    calls = 0;
    pending = [];
  };
  for (const u of units) {
    if (u.message !== null) blocksOf.set(u.message, Math.max(blocksOf.get(u.message) ?? 0, u.block + 1));
    if (u.kind === "silent") continue;
    if (u.kind === "other" || u.message === null) { flush(); continue; }
    const member = { message: u.message, block: u.block };
    if (u.kind === "call") {
      run.push(...pending, member);
      pending = [];
      calls++;
    } else if (run.length > 0) {
      pending.push(member);
    }
  }
  flush();
  return { groups, groupOf, blocksOf };
}

/** The parts a reply draws: its own blocks, and a group's key where the group's first call stands. */
function replyParts(message: string, count: number, runs: Runs): { folded: boolean; own: string[] } {
  let folded = false;
  const own: string[] = [];
  for (let i = 0; i < count; i++) {
    const key = runs.groupOf.get(`${message}#${i}`);
    if (key === undefined) { own.push(blockPart(i)); continue; }
    folded = true;
    const first = runs.groups.get(key)?.[0];
    if (first?.message === message && first.block === i) own.push(key);
  }
  return { folded, own };
}

/** Folds the runs of calls of `units` (the timeline's, in order) into groups. */
export function layoutTools(units: readonly Unit[]): ToolLayout {
  const runs = collectRuns(units);
  const parts = new Map<string, string[]>();
  const hidden = new Set<string>();
  for (const [message, count] of runs.blocksOf) {
    const { folded, own } = replyParts(message, count, runs);
    if (!folded) continue;
    if (own.length === 0) hidden.add(message);
    else parts.set(message, own);
  }
  return { groups: runs.groups, parts, hidden };
}

/** How a call of a group ended; `declined`: the person declined the card it raised, neither done nor failed. */
export type CallState = "done" | "failed" | "waiting" | "declined";

export interface GroupSummary {
  /** Every call of the group. */
  readonly total: number;
  /** Each tool by its first call, with how many times it ran. */
  readonly tools: { name: string; count: number }[];
  readonly failed: number;
  /** Calls never answered. */
  readonly waiting: number;
  /** Calls whose card the person declined: counted apart, never as failed. */
  readonly declined: number;
}

/** A group's mark: a call's, or `partial` when some calls failed and others did not. */
export type GroupState = CallState | "partial";

/**
 * The group's mark: ✕ when every call failed, ⚠ when only some did (a declined call is neither),
 * a dot when one was never answered, – when every call was declined, else ✓.
 */
export function groupState(summary: GroupSummary): GroupState {
  if (summary.failed > 0) return summary.failed === summary.total ? "failed" : "partial";
  if (summary.waiting > 0) return "waiting";
  return summary.total > 0 && summary.declined === summary.total ? "declined" : "done";
}

/** What a group's summary says of its calls (`name`: as the person reads it). */
export function summarize(calls: readonly { name: string; state: CallState }[]): GroupSummary {
  const counts = new Map<string, number>();
  let failed = 0;
  let waiting = 0;
  let declined = 0;
  for (const c of calls) {
    counts.set(c.name, (counts.get(c.name) ?? 0) + 1);
    if (c.state === "failed") failed++;
    if (c.state === "waiting") waiting++;
    if (c.state === "declined") declined++;
  }
  return { total: calls.length, tools: [...counts].map(([name, count]) => ({ name, count })), failed, waiting, declined };
}

/** "Files · search ×3, Files · read ×7": the tools of a summary, a tool run once without its count. */
export function toolsText(summary: GroupSummary): string {
  return summary.tools.map((t) => (t.count > 1 ? `${t.name} ×${t.count}` : t.name)).join(", ");
}
