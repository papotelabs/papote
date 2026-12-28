// What one bell entry does when it arrives (row 190, mockup generic/notifications.html): a toast,
// a sound, a desktop notification, or nothing beyond the bell. Pure: the moment (the time, whether
// Papote is in front, which conversation is on screen) is given, so the rules are tested alone.
//
// - The bell always gets it (state/bell.ts); nothing here changes that.
// - A conversation is on screen only while it is open and Papote is in front (its window visible
//   and focused) and has stayed there a moment (`SEEN_AFTER_FRONT_MS`, state/notifications.ts: a
//   desktop notification's click brings the window in front before it opens its own conversation).
//   Open behind another program, it is not: the person is not looking at it.
// - Already read, nothing. The conversation on screen: nothing, and it is marked read at once.
//   Open while Papote is not in front: as any other entry, and it stays unread.
// - A conversation seen (opened, or on screen when Papote comes in front again, or when the bell's
//   list loads): every unread entry about it is marked read, the folded earlier ones too (seenToMark).
// - A refusal notice (a plugin refused something outside any tool call): the bell and Activity
//   only, never a toast, a sound or a desktop notification (quietNotice).
// - The workspace's level: Bell only stops everything; Only when it needs me lets `needs-you` alone.
// - Do not disturb stops toasts, sounds and desktop notifications; with "Let needs you through" a
//   `needs-you` still shows its toast and plays its sound.
// - A sound plays only while Papote is not in front, unless that switch is off; a desktop
//   notification only while it is not in front.
// - A desktop notification handed to the system takes the toast's place: the person saw it there,
//   so coming back in front does not show it a second time (toastAfterDesktop). The bell keeps it.

import type { NotificationParams } from "@bindings/NotificationParams";
import { dndActive, type NotificationPrefs, type SoundName } from "./notificationPrefs";

export interface Moment {
  now: number;
  /** Papote's window is visible and has the focus. */
  front: boolean;
  /** The conversation open in this window; null when none, or not looked at yet. On screen only while `front`. */
  onScreen: string | null;
}

export interface Reaction {
  toast: boolean;
  /** How long the toast stays, in ms; null: until closed. */
  toastMs: number | null;
  sound: SoundName | null;
  desktop: boolean;
  /** Marked read at once: it is about the conversation on screen (open, and Papote in front). */
  markRead: boolean;
}

const NOTHING: Reaction = { toast: false, toastMs: null, sound: null, desktop: false, markRead: false };

/** How long a toast of `kind` stays under `prefs` (its `toastSeconds`); null: until closed. */
export function toastMsOf(kind: NotificationParams["kind"], prefs: Pick<NotificationPrefs, "toastDuration" | "toastSeconds">): number | null {
  const ms = prefs.toastSeconds * 1000;
  switch (prefs.toastDuration) {
    case "turn-6s":
      return kind === "turn-finished" ? ms : null;
    case "all-10s":
      return ms;
    case "stay":
      return null;
  }
}

/**
 * A `notice` that a plugin was refused something outside any tool call (a panel or a tab loading by
 * itself, a timer): no failure of the person's, nothing they wait on, so it raises nothing; the
 * bell and Activity keep it. A missing program or a locked store is something to mend, and reacts.
 */
export function quietNotice(n: Pick<NotificationParams, "kind" | "refused" | "programMissing" | "secretStoreLocked">): boolean {
  return n.kind === "notice" && n.refused !== undefined && n.programMissing === undefined && n.secretStoreLocked !== true;
}

export function reactionTo(n: NotificationParams, prefs: NotificationPrefs, m: Moment): Reaction {
  if (n.read || quietNotice(n)) return NOTHING;
  if (m.front && n.conversation !== undefined && n.conversation === m.onScreen) return { ...NOTHING, markRead: true };
  const mode = n.workspace === undefined ? "everything" : (prefs.workspaces[n.workspace] ?? "everything");
  if (mode === "bell-only" || (mode === "needs-me" && n.kind !== "needs-you")) return NOTHING;
  const k = prefs.kinds[n.kind];
  const quiet = dndActive(prefs, m.now);
  const through = quiet && n.kind === "needs-you" && prefs.needsYouThrough;
  if (quiet && !through) return NOTHING;
  const soundNow = k.sound && (!prefs.soundOnlyAway || !m.front);
  return {
    toast: k.toast,
    toastMs: toastMsOf(n.kind, prefs),
    sound: soundNow ? k.soundName : null,
    desktop: !through && k.desktop && !m.front,
    markRead: false,
  };
}

/**
 * Whether the entry's toast shows, once its desktop notification was tried: not when the system
 * took one (`desktopShown`), for the person already saw it there and a toast held while Papote was
 * away would greet them again on their return. A desktop notification refused (no permission, an
 * unsupported browser) leaves the toast.
 */
export function toastAfterDesktop(r: Pick<Reaction, "toast">, desktopShown: boolean): boolean {
  return r.toast && !desktopShown;
}

/**
 * The entries to mark read because their conversation is on screen (open, and Papote in front;
 * `onScreen` is null otherwise): the unread ones about it, less those already asked for while it
 * stays there (a refused mark is not sent again and again). Only the entries the bell holds: older
 * pages are the server's.
 */
export function seenToMark(entries: readonly NotificationParams[], onScreen: string | null, asked: ReadonlySet<string>): string[] {
  if (onScreen === null) return [];
  return entries.filter((e) => e.conversation === onScreen && !e.read && !asked.has(e.id)).map((e) => e.id);
}

/** A text cut to `max` characters on one line, with an ellipsis when cut. */
export function cutText(text: string, max: number): string {
  const line = text.replace(/\s+/g, " ").trim();
  if (line.length <= max) return line;
  const chars = Array.from(line);
  return chars.length <= max ? line : `${chars.slice(0, max - 1).join("").trimEnd()}…`;
}
