// Who owns a process, as the core told the backend (`processes.owners`; wiki: Monitor plugin ›
// Who owns a process): the shape of `owner` on each row of `processes` and of `byConversation`,
// their checks, the words that name an owner and the link that opens a conversation. Pure.
//
// The owner mirrors the core's `ProcessOwner` (bindings/ProcessOwner.ts), plus `inherited`: true
// when the process got its owner from the process that started it. A kind this version does not
// know reads as no owner.

import type { PageEnv, PageId } from "./page.ts";
import type { SharedWords } from "./strings.ts";

interface Inherited {
  /** It got the owner from an ancestor, having no row of its own. */
  inherited: boolean;
}

export type Owner = Inherited & (
  | { kind: "conversation"; id: string; workspace: string | null; title: string | null }
  | { kind: "compaction"; conversation: string; workspace: string | null; title: string | null }
  | { kind: "plugin"; id: string; workspace: string | null }
  | { kind: "terminal"; session: string; conversation: string | null; workspace: string | null }
  | { kind: "browser" }
  | { kind: "server-child" }
);

/** One conversation's processes now (`byConversation`), memory in bytes, the peak over the range. */
export interface ConversationUse {
  id: string;
  title: string | null;
  workspace: string | null;
  processes: number;
  memoryNow: number;
  memoryPeak: number;
}

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const isNum = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
const str = (v: unknown): string | null => (typeof v === "string" ? v : null);

/** A row's `owner`, or null (none, or a shape this version does not read). */
export function asOwner(v: unknown): Owner | null {
  if (!isObj(v)) return null;
  const inherited = v.inherited === true;
  const workspace = str(v.workspace);
  switch (v.kind) {
    case "conversation": {
      const id = str(v.id);
      return id === null ? null : { kind: "conversation", id, workspace, title: str(v.title), inherited };
    }
    case "compaction": {
      const conversation = str(v.conversation);
      return conversation === null ? null : { kind: "compaction", conversation, workspace, title: str(v.title), inherited };
    }
    case "plugin": {
      const id = str(v.id);
      return id === null ? null : { kind: "plugin", id, workspace, inherited };
    }
    case "terminal": {
      const session = str(v.session);
      return session === null ? null : { kind: "terminal", session, conversation: str(v.conversation), workspace, inherited };
    }
    case "browser":
    case "server-child":
      return { kind: v.kind, inherited };
    default:
      return null;
  }
}

/** `byConversation`'s rows, a malformed one left out; empty when absent. */
export function asConversations(v: unknown): ConversationUse[] {
  if (!Array.isArray(v)) return [];
  const out: ConversationUse[] = [];
  for (const r of v) {
    if (!isObj(r) || typeof r.id !== "string" || !isNum(r.memoryNow)) continue;
    out.push({
      id: r.id,
      title: str(r.title),
      workspace: str(r.workspace),
      processes: isNum(r.processes) ? r.processes : 0,
      memoryNow: r.memoryNow,
      memoryPeak: isNum(r.memoryPeak) ? Math.max(r.memoryPeak, r.memoryNow) : r.memoryNow,
    });
  }
  return out;
}

/** The conversation an owner belongs to (a compaction's is its conversation's); null for the others. */
export function conversationOf(o: Owner | null | undefined): { id: string; title: string | null; workspace: string | null } | null {
  if (o?.kind === "conversation") return { id: o.id, title: o.title, workspace: o.workspace };
  if (o?.kind === "compaction") return { id: o.conversation, title: o.title, workspace: o.workspace };
  return null;
}

/** The last part of a folder's path (`C:\work\papote\shell` gives `shell`). */
export function folderName(path: string): string {
  const parts = path.split(/[\\/]+/).filter((p) => p !== "");
  return parts.at(-1) ?? path;
}

/** A plugin's name from its id, as the view knows no other: `rust` gives `Rust`. */
export function pluginName(id: string, locale: string): string {
  return id.charAt(0).toLocaleUpperCase(locale) + id.slice(1);
}

/** What the core's owner row names: the process it registered (a terminal's shell), for its name and folder. */
export interface OwnerRoot {
  name: string;
  folder?: string;
}

/**
 * The words that name `o`: a conversation's title (a compaction's says so), "Rust plugin",
 * "Terminal · pwsh in shell" (`root`, the shell; `fullFolder` for the whole path), "Browser".
 */
export function ownerText(o: Owner, root: OwnerRoot | null, words: SharedWords, locale: string, fullFolder = false): string {
  switch (o.kind) {
    case "conversation":
      return o.title ?? words.t("owner.untitled");
    case "compaction":
      return words.t("owner.compaction", { title: o.title ?? words.t("owner.untitled") });
    case "plugin":
      return words.t("owner.plugin", { name: pluginName(o.id, locale) });
    case "terminal": {
      const shell = root?.name ?? words.t("owner.shell");
      if (!root?.folder) return words.t("owner.terminal", { shell });
      return words.t("owner.terminalIn", { shell, folder: fullFolder ? root.folder : folderName(root.folder) });
    }
    case "browser":
      return words.t("owner.browser");
    case "server-child":
      return words.t("owner.papote");
  }
}

/**
 * A link that opens conversation `id`: on this workspace's address, beside the page the view is
 * on (`?c=`, wiki: URL format), when it is this workspace's; else its entry address `/c/<id>`,
 * which finds its workspace. `here` is the page's own place, its query without the range.
 */
export function conversationHref(e: PageEnv, here: { page: PageId; path: readonly string[]; query: Readonly<Record<string, string>> }, id: string, workspace: string | null): string {
  const mine = e.state.processes?.workspace ?? null;
  if (mine !== null && workspace === mine) return e.href(here.page, here.path, { ...here.query, c: id });
  return `/c/${encodeURIComponent(id)}`;
}
