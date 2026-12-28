// What the Processes page says of a process's owner (mockups monitor-plugin#processes and
// #culprit): the cell beside its name (a conversation's title as a link that opens it, "Rust
// plugin", "Terminal · pwsh in shell", "Browser"; muted for what inherited it), the drawer's
// "Started by" and, for an agent session, its next step. Monitor only reads: the next step is the
// conversation's.

import { el, type ElementNode } from "@papote/plugin/view";
import type { Proc } from "../../shared/answers.ts";
import { conversationHref, conversationOf, ownerText, type Owner, type OwnerRoot } from "../../shared/owner.ts";
import type { PageEnv } from "../../shared/page.ts";
import type { ProcessesWords } from "./strings.ts";

/** The owner as a process's row shows it. */
export interface OwnerCell {
  text: string;
  /** The link that opens its conversation; null for the other owners. */
  href: string | null;
  inherited: boolean;
}

/**
 * The process the owner's row names, for a terminal's shell name and folder: `p` itself, or the
 * nearest ancestor holding the owner as its own. Null when it is not in `procs`.
 */
export function ownerRootOf(procs: readonly Proc[], p: Proc): OwnerRoot | null {
  const byPid = new Map(procs.map((q) => [q.pid, q]));
  const seen = new Set<number>();
  let at: Proc | undefined = p;
  while (at && !seen.has(at.pid)) {
    if (at.owner && !at.owner.inherited) return { name: at.name, ...(at.folder ? { folder: at.folder } : {}) };
    seen.add(at.pid);
    at = at.parentPid === null ? undefined : byPid.get(at.parentPid);
  }
  return null;
}

/** The page's own place, for a link that keeps it while it opens a conversation beside it. */
function here(e: PageEnv): { page: "processes"; path: readonly string[]; query: Record<string, string> } {
  const { range: _range, ...query } = e.query;
  return { page: "processes", path: e.path, query };
}

/** The link that opens the conversation `o` belongs to, or null. */
export function ownerHref(e: PageEnv, o: Owner | null): string | null {
  const c = conversationOf(o);
  return c ? conversationHref(e, here(e), c.id, c.workspace) : null;
}

/** What `p`'s row says of its owner; null when it has none. */
export function ownerCell(e: PageEnv, p: Proc, fullFolder = false): OwnerCell | null {
  const o = p.owner;
  if (!o) return null;
  const root = ownerRootOf(e.state.processes?.processes ?? [], p);
  return { text: ownerText(o, root, e.words, e.formats.locale, fullFolder), href: ownerHref(e, o), inherited: o.inherited };
}

/** The key a drawn owner is rebuilt on. */
export function ownerKey(c: OwnerCell | null): string {
  return c ? `${c.text}\n${c.href ?? ""}\n${String(c.inherited)}` : "none";
}

/** The owner beside a process's name, on one line: the conversation as a link, the others as text; muted when inherited. */
export function ownerNode(c: OwnerCell | null): ElementNode {
  if (!c) return el("ui-stack", { gap: 0 });
  const look = c.inherited ? { emphasis: "low" as const } : {};
  const content = c.href ? el("ui-link", { href: c.href }, [c.text]) : c.text;
  return el("ui-text", { size: "small", truncate: true, ...look }, [content]);
}

/** The drawer's "Started by" value: "Conversation <title>", "Rust plugin · for dev", "Terminal · pwsh in C:\…". */
export function startedByNode(e: PageEnv, p: Proc, w: ProcessesWords): ElementNode {
  const c = ownerCell(e, p, true);
  const o = p.owner;
  if (!c || !o) return el("ui-text", { size: "small", emphasis: "low" }, [w.t("startedByUnknown")]);
  const parts: (string | ElementNode)[] = [];
  if (o.kind === "conversation") parts.push(w.t("startedByConversation"), " ");
  parts.push(c.href ? el("ui-link", { href: c.href }, [c.text]) : c.text);
  if (o.kind === "plugin" && o.workspace !== null) parts.push(" · ", w.t("startedByFor", { workspace: o.workspace }));
  if (o.inherited) parts.push(" · ", w.t("startedByInherited"));
  return el("ui-text", { size: "small" }, parts);
}

/** Whether the drawer of `p` shows the agent's next step: an agent session a conversation owns. */
export function hasNextStep(p: Proc | null): boolean {
  return p !== null && p.kind === "agent" && conversationOf(p.owner) !== null;
}

/** An agent session's next step: its conversation's, with the link that opens it. */
export function nextStepNode(e: PageEnv, p: Proc, w: ProcessesWords): ElementNode {
  const href = ownerHref(e, p.owner);
  return el("ui-callout", { title: w.t("nextStep") }, [
    el("ui-text", { size: "small" }, [w.t("nextStepAgent")]),
    ...(href ? [el("ui-link", { href }, [e.words.t("owner.open")])] : []),
  ]);
}
