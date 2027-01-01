// The conversation list as a tree: a conversation another one started or prepared
// (`preparedBy.conversation`) nests under it. Pure: the caller gives the rows already in the order
// wanted among siblings (the list's sort or own order), and gets that order kept at each level.

import type { Conversation } from "@bindings/Conversation";
import { createSignal } from "solid-js";
import { chipState } from "./conversationQuery";
import { keptSignal } from "./kept";
import { isSecretId } from "./secretConversation";

/** A row with the rows nested under it, in the order they came. */
export interface ConversationNode<T> {
  row: T;
  /** 0 at top level. */
  depth: number;
  children: ConversationNode<T>[];
}

/** The parts of a conversation the tree reads. */
export type Treed = Pick<Conversation, "id"> & Partial<Pick<Conversation, "preparedBy">>;

/** How many levels the list indents; deeper rows keep this indent. */
export const MAX_INDENT = 4;

/**
 * `rows` as a forest. A row whose parent is not among `rows` is a root, as is one whose parent chain
 * leads back to itself (the first of a cycle, in `rows` order, is cut from its parent). Siblings keep
 * the order of `rows`; a row's duplicate ids are not expected.
 */
export function buildConversationTree<T extends Treed>(rows: readonly T[]): ConversationNode<T>[] {
  const ids = new Set(rows.map((r) => r.id));
  const parentOf = new Map<string, string>();
  for (const r of rows) {
    const p = r.preparedBy?.conversation;
    if (p !== undefined && ids.has(p)) parentOf.set(r.id, p);
  }
  // Cut a cycle at the first row that closes it.
  for (const r of rows) {
    const seen = new Set<string>([r.id]);
    for (let p = parentOf.get(r.id); p !== undefined; p = parentOf.get(p)) {
      if (seen.has(p)) {
        if (p === r.id) parentOf.delete(r.id);
        break;
      }
      seen.add(p);
    }
  }
  const nodes = new Map<string, ConversationNode<T>>(rows.map((row) => [row.id, { row, depth: 0, children: [] }]));
  const roots: ConversationNode<T>[] = [];
  for (const r of rows) {
    const node = nodes.get(r.id);
    if (node === undefined) continue;
    const parent = nodes.get(parentOf.get(r.id) ?? "");
    (parent ? parent.children : roots).push(node);
  }
  const place = (list: ConversationNode<T>[], depth: number) => {
    for (const n of list) {
      n.depth = depth;
      place(n.children, depth + 1);
    }
  };
  place(roots, 0);
  return roots;
}

/** The tree's rows depth-first, parent before its children; the children of an id in `folded` left out. */
export function flattenConversationTree<T>(roots: readonly ConversationNode<T>[], folded: ReadonlySet<string> = new Set(), idOf?: (row: T) => string): T[] {
  const out: T[] = [];
  const walk = (list: readonly ConversationNode<T>[]) => {
    for (const n of list) {
      out.push(n.row);
      if (n.children.length > 0 && !(idOf !== undefined && folded.has(idOf(n.row)))) walk(n.children);
    }
  };
  walk(roots);
  return out;
}

/** `rows` in tree order (siblings as they come), folded parents hiding their descendants. */
export function nestConversations<T extends Treed>(rows: readonly T[], folded: ReadonlySet<string>): T[] {
  return flattenConversationTree(buildConversationTree(rows), folded, (r) => r.id);
}

/**
 * Each row's newest `updatedAt` in its subtree (the row and every row nested below it, at any
 * level), by id: what the Last activity sort orders siblings by, so activity in a child moves the
 * whole tree it belongs to. A row whose parent is not among `rows` heads its own subtree.
 */
export function newestInSubtrees(rows: readonly (Treed & Pick<Conversation, "updatedAt">)[]): Map<string, number> {
  const out = new Map<string, number>();
  const walk = (list: readonly ConversationNode<Treed & Pick<Conversation, "updatedAt">>[]): number => {
    let newest = -Infinity;
    for (const n of list) {
      const own = Math.max(n.row.updatedAt, walk(n.children));
      out.set(n.row.id, own);
      newest = Math.max(newest, own);
    }
    return newest;
  };
  walk(buildConversationTree(rows));
  return out;
}

/**
 * How many rows nested below each row, at any level, need the person's answer, by id (rows with
 * none left out): what a folded parent's toggle warns of, as folding hides them.
 */
export function needsYouBelow(rows: readonly (Treed & Pick<Conversation, "state">)[]): Map<string, number> {
  const out = new Map<string, number>();
  const walk = (list: readonly ConversationNode<Treed & Pick<Conversation, "state">>[]): number => {
    let total = 0;
    for (const n of list) {
      const below = walk(n.children);
      if (below > 0) out.set(n.row.id, below);
      total += below + (chipState(n.row.state) === "needs-you" ? 1 : 0);
    }
    return total;
  };
  walk(buildConversationTree(rows));
  return out;
}

/** What a row needs of its place in the tree. */
export interface TreePlace {
  depth: number;
  /** Direct children. */
  children: number;
  /** Every row nested below it, at any level: what folding it hides. */
  descendants: number;
  /** Its parent's id; absent at top level. */
  parent?: string;
}

/** Each row's depth, children, descendants and parent, by id. */
export function treePlaces(rows: readonly Treed[]): Map<string, TreePlace> {
  const out = new Map<string, TreePlace>();
  const walk = (list: readonly ConversationNode<Treed>[], parent: string | undefined): number => {
    let total = 0;
    for (const n of list) {
      const place: TreePlace = { depth: n.depth, children: n.children.length, descendants: 0 };
      if (parent !== undefined) place.parent = parent;
      out.set(n.row.id, place);
      place.descendants = walk(n.children, n.row.id);
      total += 1 + place.descendants;
    }
    return total;
  };
  walk(buildConversationTree(rows), undefined);
  return out;
}

/** The ids above `id`, nearest first, by the `places` of its list. */
export function ancestorsOf(places: ReadonlyMap<string, TreePlace>, id: string): string[] {
  const out: string[] = [];
  for (let p = places.get(id)?.parent; p !== undefined && !out.includes(p); p = places.get(p)?.parent) out.push(p);
  return out;
}

/** The most folds kept on this machine. */
const FOLDS_KEPT = 500;
/** The folded parents kept across reloads: never a secret conversation's id (secretConversation.ts). */
const [keptFolds, setKeptFolds] = keptSignal<string[]>("dock.tree.folded", [], (v) =>
  (Array.isArray(v) ? v.filter((id): id is string => typeof id === "string" && id.length <= 200).slice(-FOLDS_KEPT) : undefined));
const [folded, setFoldedNow] = createSignal<ReadonlySet<string>>(new Set(keptFolds().filter((id) => !isSecretId(id))));
function setFolded(next: ReadonlySet<string>): void {
  setFoldedNow(next);
  setKeptFolds([...next].filter((id) => !isSecretId(id)).slice(-FOLDS_KEPT));
}

/** The ids of the folded parents, kept on this machine (unfolded by default). */
export const foldedConversations = folded;

/** Folds or unfolds a parent. */
export function toggleConversationFold(id: string): void {
  const next = new Set(folded());
  if (!next.delete(id)) next.add(id);
  setFolded(next);
}

/** Sets a parent folded or unfolded (no change, no new set). */
export function setConversationFold(id: string, fold: boolean): void {
  if (folded().has(id) === fold) return;
  toggleConversationFold(id);
}

/** Unfolds `ids`, so the rows below them show. */
export function unfoldConversations(ids: readonly string[]): void {
  const open = ids.filter((id) => folded().has(id));
  if (open.length === 0) return;
  const next = new Set(folded());
  for (const id of open) next.delete(id);
  setFolded(next);
}

/** Drops from the folds the ids not in `listed` (closed or unknown conversations). */
export function pruneConversationFolds(listed: ReadonlySet<string>): void {
  const gone = [...folded()].filter((id) => !listed.has(id));
  if (gone.length === 0) return;
  setFolded(new Set([...folded()].filter((id) => listed.has(id))));
}
