// The conversation list's sort and the person's own order (wiki: App shell and workspace, The
// panel), kept per machine in localStorage. The sorts (State, Last activity, Created) order each
// group within it, as SelectList does; Last activity orders a tree of conversations by its newest
// row (`byNewestInTree`), the others each row by its own. The own order, SelectList's "Manual order", is the
// one the person dragged, kept per group by conversation id: a conversation it does not hold yet
// (a new one) comes first; an id no longer listed is dropped at the group's next write. A
// first-time person sees Last activity, newest first; choosing the own order for the first time
// starts each group from the order it showed. Moving into another group stays off: that is a
// workspace move, the row menu's.

import type { Conversation } from "@bindings/Conversation";
import type { ConversationState } from "@bindings/ConversationState";
import { createSignal } from "solid-js";
import { applyMove, compareOf, sortItems, type ReorderTarget, type SortOption, type SortState } from "../ui/lib/listOrder";
import { readStoredJson, writeStored } from "./browserStorage";
import type { ConversationGroup } from "./conversationGroups";
import { clt } from "./conversationListStrings";
import { newestInSubtrees } from "./conversationTree";
import { isSecretId } from "./secretConversation";

export const SORT_KEY = "papote.conversations.sort";
export const ORDER_KEY = "papote.conversations.order";

/**
 * How pressing a state is. Descending (the default's direction, which a sort chosen next keeps)
 * puts what needs the person first, then what runs, their turn, done and ended last.
 */
const URGENCY: Record<ConversationState, number> = { interrupted: 4, "needs-you": 4, working: 3, "your-turn": 2, done: 1, ended: 0 };

/**
 * Last activity over a group's rows: a tree (a conversation with the ones it started or prepared,
 * state/conversationTree.ts) sorts by the newest `updatedAt` anywhere in it, at every level, so
 * activity in a child moves its whole tree. The list nests the rows after the sort, keeping this
 * order among siblings.
 */
function byNewestInTree(rows: readonly Conversation[]): (a: Conversation, b: Conversation) => number {
  const newest = newestInSubtrees(rows);
  const of = (c: Conversation) => newest.get(c.id) ?? c.updatedAt;
  return (a, b) => of(a) - of(b);
}

export const CONVERSATION_SORTS: readonly SortOption<Conversation>[] = [
  { id: "state", label: clt("sort.state"), compare: (a, b) => URGENCY[a.state] - URGENCY[b.state] },
  { id: "activity", label: clt("sort.activity"), compare: (a, b) => a.updatedAt - b.updatedAt, compareIn: byNewestInTree },
  { id: "created", label: clt("sort.created"), compare: (a, b) => a.createdAt - b.createdAt },
];

export const DEFAULT_SORT: SortState = { id: "activity", direction: "descending" };

/** Ids in the person's order, by group (`groupKey`). */
export type ConversationOrders = ReadonlyMap<string, readonly string[]>;

/** A group's key among the orders: its workspace's slug, "" outside any workspace (no slug is empty). */
export const groupKey = (slug: string | null): string => slug ?? "";

/** A stored sort: null is the own order; absent or unknown, the default. */
export function parseSort(value: unknown): SortState | null {
  if (value === null) return null;
  if (typeof value !== "object") return DEFAULT_SORT;
  const { id, direction } = value as Record<string, unknown>;
  const known = CONVERSATION_SORTS.find((o) => o.id === id);
  return known && (direction === "ascending" || direction === "descending") ? { id: known.id, direction } : DEFAULT_SORT;
}

/** Stored orders: each group's ids, its non-text entries dropped; anything else, none. */
export function parseOrders(value: unknown): ConversationOrders {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return new Map();
  const out = new Map<string, string[]>();
  for (const [key, ids] of Object.entries(value as Record<string, unknown>)) {
    if (Array.isArray(ids)) out.set(key, (ids as unknown[]).filter((id): id is string => typeof id === "string"));
  }
  return out;
}

/** `rows` in `order`: those it does not hold first, as they come, then the others in its order. */
export function inOwnOrder(rows: readonly Conversation[], order: readonly string[] | undefined): Conversation[] {
  if (!order) return [...rows];
  const at = new Map(order.map((id, i) => [id, i]));
  const fresh = rows.filter((c) => !at.has(c.id));
  const kept = rows.filter((c) => at.has(c.id)).sort((a, b) => (at.get(a.id) ?? 0) - (at.get(b.id) ?? 0));
  return [...fresh, ...kept];
}

/** The groups as the list gets them: as they come under a sort (SelectList sorts them), else in the own order. */
export function shownGroups(groups: readonly ConversationGroup[], sort: SortState | null, orders: ConversationOrders): readonly ConversationGroup[] {
  if (sort !== null) return groups;
  return groups.map((g) => ({ ...g, rows: inOwnOrder(g.rows, orders.get(groupKey(g.slug))) }));
}

/** The orders once the own order is chosen while `from` is in force: a group without one starts from the order `from` shows. */
export function seedOrders(groups: readonly ConversationGroup[], from: SortState | null, orders: ConversationOrders): ConversationOrders {
  if (from === null) return orders;
  const option = CONVERSATION_SORTS.find((o) => o.id === from.id);
  const out = new Map(orders);
  for (const g of groups) {
    const key = groupKey(g.slug);
    if (!out.has(key)) out.set(key, sortItems(g.rows, compareOf(option, g.rows), from.direction).map((c) => c.id));
  }
  return out;
}

/** The orders once `keys` of `groups[to.group]` (the groups shown, in the own order) move to `to`; its gone ids dropped. */
export function movedOrders(groups: readonly ConversationGroup[], keys: readonly string[], to: ReorderTarget, orders: ConversationOrders): ConversationOrders {
  const group = groups[to.group];
  if (!group) return orders;
  const ids = applyMove([group.rows.map((c) => c.id)], keys, { ...to, group: 0 })[0] ?? [];
  return new Map(orders).set(groupKey(group.slug), ids);
}

const [sort, setSort] = createSignal(parseSort(readStoredJson(SORT_KEY)));
const [orders, setOrders] = createSignal(parseOrders(readStoredJson(ORDER_KEY)));

/** The sort in force; null: the own order. */
export const conversationSort = sort;
export const conversationOrders = orders;

function saveOrders(next: ConversationOrders): void {
  setOrders(next);
  // The ids of secret conversations stay in memory: nothing of them reaches storage.
  const kept = new Map([...next].map(([group, ids]): [string, string[]] => [group, ids.filter((id) => !isSecretId(id))]));
  writeStored(ORDER_KEY, JSON.stringify(Object.fromEntries(kept)));
}

/** The person chose a sort, or the own order (null), over `groups` as they come. Kept even when storage refuses it. */
export function chooseConversationSort(next: SortState | null, groups: readonly ConversationGroup[]): void {
  if (next === null) saveOrders(seedOrders(groups, sort(), orders()));
  setSort(next);
  writeStored(SORT_KEY, JSON.stringify(next));
}

/** The person moved `keys` within a group of `groups`, the groups shown. */
export function moveConversations(groups: readonly ConversationGroup[], keys: readonly string[], to: ReorderTarget): void {
  saveOrders(movedOrders(groups, keys, to, orders()));
}
