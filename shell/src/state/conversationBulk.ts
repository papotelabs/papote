// What the list rows' menu offers when it opens on a row of a selection of two or more: each item
// applies to the selected conversations it fits, by the single menu's rule (conversationMenu.ts,
// wiki: App shell and workspace, The panel), and shows when it fits at least one. As the single
// menu does, End and Delete show disabled with what to do first when they fit none, and Move shows
// only when one is outside any workspace. No DOM here, so it is tested alone
// (test/conversationBulk.test.ts).

import type { Conversation } from "@bindings/Conversation";
import type { ConversationState } from "@bindings/ConversationState";
import type { BulkStringKey } from "./bulkStrings";
import { canMove, conversationOffers, stateOffers, type StateAction, type StateOffer } from "./conversationMenu";
import { sharesFolder } from "./sharedFolder";

type Row = Pick<Conversation, "id" | "workspace" | "state"> & Partial<Pick<Conversation, "workingFolder" | "ownWorkingFolder">>;

/** One bulk item: the ids it applies to, and why it cannot be chosen now (`null`: it can). */
export interface BulkOffer {
  ids: string[];
  why: BulkStringKey | null;
}

export interface BulkStateOffer extends BulkOffer {
  action: StateAction;
  to: StateOffer["to"];
}

export interface BulkOffers {
  /** How many are selected: an item that fits fewer says so. */
  total: number;
  /** Move to a workspace…: `null` when every selected one is in a workspace. */
  move: BulkOffer | null;
  /** Mark done, Reopen, End: those that fit or show disabled, in the single menu's order. */
  states: BulkStateOffer[];
  delete: BulkOffer;
}

const ORDER: StateAction[] = ["done", "reopen", "ended"];
const TARGET: Record<StateAction, StateOffer["to"]> = { done: "done", reopen: "your-turn", ended: "ended" };

/** Why an item fits none: the states that block it, as the single menu says it, for several. */
function blockedWhy(states: ConversationState[]): BulkStringKey | null {
  const working = states.includes("working");
  const waiting = states.includes("needs-you") || states.includes("interrupted");
  if (working && waiting) return "why.stopOrAnswer";
  if (working) return "why.stop";
  if (waiting) return "why.answer";
  return null;
}

/**
 * The rows `action` applies to, the states of those that offer it but are blocked, and how many
 * were skipped: End N leaves out a conversation with a working folder of its own, whose end
 * actions each need their own dialog (wiki: App shell and workspace, The panel). One that works in
 * a folder it does not own has none (state/sharedFolder.ts): it ends plainly, the folder kept.
 */
function sortForAction(rows: readonly Row[], action: StateAction): { ids: string[]; blocked: ConversationState[]; skipped: number } {
  const ids: string[] = [];
  const blocked: ConversationState[] = [];
  let skipped = 0;
  for (const row of rows) {
    if (action === "ended" && row.workingFolder !== undefined && !sharesFolder(row)) {
      skipped += 1;
      continue;
    }
    const offer = stateOffers(row.state).find((o) => o.action === action);
    if (offer === undefined) continue;
    if (offer.why === null) ids.push(row.id);
    else blocked.push(row.state);
  }
  return { ids, blocked, skipped };
}

export function bulkOffers(rows: readonly Row[]): BulkOffers {
  const states: BulkStateOffer[] = [];
  for (const action of ORDER) {
    const { ids, blocked, skipped } = sortForAction(rows, action);
    const why = ids.length > 0 ? null : blockedWhy(blocked) ?? (skipped > 0 ? "why.ownEnd" : null);
    if (ids.length > 0 || why !== null) states.push({ action, to: TARGET[action], ids, why });
  }
  const outside = rows.filter((r) => r.workspace === null);
  const movable = outside.filter((r) => canMove(r.state)).map((r) => r.id);
  const deletable = rows.filter((r) => conversationOffers(r, { frame: null, full: true }).deleteWhy === null).map((r) => r.id);
  return {
    total: rows.length,
    move: outside.length === 0 ? null : { ids: movable, why: movable.length > 0 ? null : "why.move" },
    states,
    delete: { ids: deletable, why: deletable.length > 0 ? null : blockedWhy(rows.map((r) => r.state)) ?? "why.stop" },
  };
}

/** The menu acts on the selection when its row is in a selection of two or more; else on its row. */
export function menuTargets(row: string, selected: readonly string[]): string[] {
  return selected.length >= 2 && selected.includes(row) ? [...selected] : [row];
}

/** What a bulk call came to: the ids it succeeded for, and the failures in the ids' order. */
export interface BulkResult<T = unknown> {
  done: { id: string; value: T }[];
  failed: { id: string; error: unknown }[];
}

/** Calls `call` for every id at once; one failing stops none of the others. */
export async function runEach<T>(ids: readonly string[], call: (id: string) => Promise<T>): Promise<BulkResult<T>> {
  const settled = await Promise.allSettled(ids.map((id) => call(id)));
  const result: BulkResult<T> = { done: [], failed: [] };
  settled.forEach((s, i) => {
    const id = ids[i] ?? "";
    if (s.status === "fulfilled") result.done.push({ id, value: s.value });
    else result.failed.push({ id, error: s.reason });
  });
  return result;
}

/**
 * The row focus goes to once `removed` leave the list: `from` if it stays, else the first kept row
 * after it, else the last kept row before it; `null` when none is left or `from` is not listed.
 */
export function focusAfterRemoval(keys: readonly string[], removed: ReadonlySet<string>, from: string): string | null {
  const at = keys.indexOf(from);
  if (at < 0) return null;
  for (let i = at; i < keys.length; i += 1) {
    const key = keys[i];
    if (key !== undefined && !removed.has(key)) return key;
  }
  for (let i = at - 1; i >= 0; i -= 1) {
    const key = keys[i];
    if (key !== undefined && !removed.has(key)) return key;
  }
  return null;
}
