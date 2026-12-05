// Where a bell entry leads and what a desktop notification of it says. Pure.

import type { NotificationParams } from "@bindings/NotificationParams";
import { cutText } from "./notificationRules";
import { kindWords, nt } from "./notificationStrings";
import { entryTarget, workspaceHref } from "./routes";

/** A desktop notification's and a finished turn's text is cut to this. */
export const DESKTOP_TEXT_MAX = 140;

/** A workspace's Activity pane, `/w/<ws>?rpane=activity`, filtered to `plugin` with `&plugin=<id>`. */
export function activityHref(slug: string, plugin: string | null = null): string {
  const filter = plugin === null ? "" : `&plugin=${encodeURIComponent(plugin)}`;
  return `${workspaceHref(slug)}?rpane=activity${filter}`;
}

/**
 * Where opening the entry leads: its conversation (needs you, a turn, a notify without a button
 * of its own), or its workspace's Activity (a notice); null when it names neither.
 */
export function entryHref(n: NotificationParams): string | null {
  if (n.conversation !== undefined) return entryTarget(n.conversation, n.workspace ?? null, "");
  if (n.workspace !== undefined) return activityHref(n.workspace);
  return null;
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
