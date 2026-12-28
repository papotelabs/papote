// The workspaces and conversations the Ctrl K palette finds by name (state/paletteNameHits.ts), from
// what the shell already holds (the workspace list, the `conversations` topic Home uses): no call
// per keystroke. A name matches as a command's title does (keys/commandMatch.ts): every word of the
// query stands in it, case and accents ignored. Workspaces whose name starts with the query come
// first, then in Home's order; conversations the most recently active first. A few of each.

import type { Conversation } from "@bindings/Conversation";
import type { Workspace } from "@bindings/Workspace";
import { fold } from "../keys/commandMatch";
import { agentHref, workspaceNameOf } from "./agentsMenu";
import { OUTSIDE_LABEL, byRecent, presentConversations } from "./conversationGroups";
import { titleOrUntitled } from "./conversationStrings";
import { workspaceReturnHref } from "./placeMemory";

/** The rows of each group, at most. */
export const NAME_LIMIT = 6;

export interface NameRow {
  kind: "workspace" | "conversation";
  /** The workspace's slug, or the conversation's id. */
  id: string;
  /** The workspace's name, or the conversation's title (its words for one without). */
  title: string;
  /** Where the query stands in the title, to mark it; null when its words stand apart. */
  mark: { start: number; end: number } | null;
  /** A conversation's workspace by its slug, null outside any; a workspace's own slug. */
  workspace: string | null;
  /** The quiet text after the title: a conversation's workspace by its name. */
  detail: string | null;
}

export interface NameRows {
  workspaces: NameRow[];
  conversations: NameRow[];
  /** How many of each match in all, whatever was listed. */
  totals: { workspaces: number; conversations: number };
}

/** Where the folded query `q` (its `words`) stands in `title`: -1 when only its words do; null when they do not. */
function placeOf(title: string, q: string, words: readonly string[]): { at: number; mark: NameRow["mark"] } | null {
  const folded = fold(title);
  if (!words.every((w) => folded.includes(w))) return null;
  const at = folded.indexOf(q);
  // Folding keeps the length of most titles; when it does not, no mark rather than a wrong one.
  return { at, mark: at >= 0 && folded.length === title.length ? { start: at, end: at + q.length } : null };
}

/** The workspaces and conversations whose name holds `query`, at most `limit` of each; none for an empty query. */
export function nameRows(
  query: string,
  workspaces: readonly Pick<Workspace, "slug" | "name">[],
  conversations: Readonly<Record<string, Conversation | null>> | undefined,
  limit: number = NAME_LIMIT,
): NameRows {
  const q = fold(query.trim());
  if (q === "") return { workspaces: [], conversations: [], totals: { workspaces: 0, conversations: 0 } };
  const words = q.split(/\s+/);
  const starts: NameRow[] = [];
  const holds: NameRow[] = [];
  for (const w of workspaces) {
    const place = placeOf(w.name, q, words);
    if (place === null) continue;
    (place.at === 0 ? starts : holds).push({ kind: "workspace", id: w.slug, title: w.name, mark: place.mark, workspace: w.slug, detail: null });
  }
  const found: NameRow[] = [];
  let matching = 0;
  for (const c of presentConversations(conversations ?? {}).sort(byRecent)) {
    const title = titleOrUntitled(c.title);
    const place = placeOf(title, q, words);
    if (place === null) continue;
    matching += 1;
    if (found.length === limit) continue;
    const detail = c.workspace === null ? OUTSIDE_LABEL : workspaceNameOf(c.workspace, workspaces);
    found.push({ kind: "conversation", id: c.id, title, mark: place.mark, workspace: c.workspace, detail });
  }
  const spaces = [...starts, ...holds];
  return { workspaces: spaces.slice(0, limit), conversations: found, totals: { workspaces: spaces.length, conversations: matching } };
}

/**
 * Where a row leads: a workspace where it was left, as the switcher's row does; a conversation as
 * the agents menu's row does (in place on the tab shown when it is the workspace on screen's).
 * `address`: the page's path and query; `framed`: the workspace whose panel it holds.
 */
export function nameHref(row: Pick<NameRow, "kind" | "id" | "workspace">, address: string, framed: string | null): string {
  return row.kind === "workspace" ? workspaceReturnHref(row.id) : agentHref({ id: row.id, workspace: row.workspace }, address, framed);
}
