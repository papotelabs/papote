// Where a bell entry leads and what a desktop notification of it says. Pure, and free of Solid
// and of any store: the push service worker (src/push/) builds its notifications with these.

import type { NotificationParams } from "@bindings/NotificationParams";
import type { WorkspaceEntry } from "@bindings/WorkspaceEntry";
import { notifyTarget, type NotifyTarget } from "./cardOutcomes";
import { cutText } from "./textCut";
import { kindWords, nt } from "./notificationStrings";
import { entryTarget, workspaceHref } from "./routes";

/** A desktop notification's and a finished turn's text is cut to this. */
export const DESKTOP_TEXT_MAX = 140;

/** A workspace's Activity pane, `/w/<ws>?rpane=activity`, filtered to `plugin` with `&plugin=<id>`. */
export function activityHref(slug: string, plugin: string | null = null): string {
  const filter = plugin === null ? "" : `&plugin=${encodeURIComponent(plugin)}`;
  return `${workspaceHref(slug)}?rpane=activity${filter}`;
}

/** A plugin's display name: as the workspace `ws` lists it, else as any workspace does, else its id. */
export function pluginNameIn(list: readonly WorkspaceEntry[], plugin: string, ws?: string): string {
  const named = (w: WorkspaceEntry) => w.plugins.find((p) => p.id === plugin)?.name;
  const here = list.find((w) => w.slug === ws);
  return (here && named(here)) ?? list.map(named).find((n) => n !== undefined) ?? plugin;
}

/** Where a plugin's notification leads: an in-app route, or a `show:` link. */
export type EntryLink = Extract<NotifyTarget, { kind: "route" | "show" }>;

/**
 * A plugin's notification (`plugin.notify`: a `notify` of a workspace about no conversation) whose
 * button is a link the shell can open: opening the entry follows it, as its button does. Null for
 * any other entry, or a link that is no route nor `show:` link.
 */
export function entryLink(n: NotificationParams): EntryLink | null {
  if (n.kind !== "notify" || n.conversation !== undefined || n.workspace === undefined) return null;
  const action = n.action;
  if (action === undefined || !("link" in action)) return null;
  const target = notifyTarget(action);
  return target.kind === "route" || target.kind === "show" ? target : null;
}

/**
 * Where opening the entry leads: its conversation (needs you, a turn, a notify without a button
 * of its own), a plugin's notification's link (its route, or its `show:` link as written), or its
 * workspace's Activity (a notice); null when it names neither.
 */
export function entryHref(n: NotificationParams): string | null {
  if (n.conversation !== undefined) return entryTarget(n.conversation, n.workspace ?? null, "");
  const link = entryLink(n);
  if (link !== null) return link.kind === "route" ? link.route : showLinkOf(n);
  if (n.workspace !== undefined) return activityHref(n.workspace);
  return null;
}

/** The entry's `show:` link as written (entryLink read it as one). */
function showLinkOf(n: NotificationParams): string | null {
  const action = n.action;
  return action !== undefined && "link" in action ? action.link : null;
}

/** The toast's and desktop notification's title line. */
export function entryTitle(n: NotificationParams): string {
  if (n.kind === "needs-you") return nt("toast.needs", { title: n.title });
  if (n.kind === "turn-finished") return nt("toast.turn", { title: n.title });
  return n.title;
}

/**
 * A desktop notification's title and text. Without the text (Advanced › Show the text off): the
 * workspace and the kind alone, for a shared screen.
 */
export function desktopText(n: NotificationParams, showText: boolean, workspaceName: string | null): { title: string; body: string | null } {
  if (!showText) {
    return { title: nt("desk.hidden", { workspace: workspaceName ?? nt("desk.papote"), kind: kindWords(n.kind) }), body: null };
  }
  return { title: cutText(entryTitle(n), DESKTOP_TEXT_MAX), body: n.body === undefined ? null : cutText(n.body, DESKTOP_TEXT_MAX) };
}
