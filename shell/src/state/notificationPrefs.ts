// Settings › Notifications (row 190, D4; mockup generic/notifications.html): what reaches the
// person per kind of bell entry (toast, sound, desktop notification), the sounds' volume, Do not
// disturb, toast durations, the toasts' corner and each workspace's level. No server storage: kept on this computer in
// localStorage, like the theme (state/theme.ts), under one key, so every window of the same origin
// shares them and follows a change made in another (the `storage` event). Every default is the
// mockup's. Parsing is pure and never throws: a stored value that does not read keeps its default.

import type { NotificationKind } from "@bindings/NotificationKind";
import { createStore, produce, reconcile } from "solid-js/store";
import { NOTIFICATION_KINDS } from "../api/notificationWire";
import { readStoredJson, writeStored } from "./browserStorage";
import { isRecord } from "../api/patch";

/** localStorage's key. */
export const NOTIFICATION_PREFS_KEY = "papote.notifications";

/** The six built-in sounds, in the settings' order. */
export const SOUND_NAMES = ["chime", "knock", "pop", "tick", "bell", "marimba"] as const;
export type SoundName = (typeof SOUND_NAMES)[number];

/**
 * Which toasts hide by themselves (Advanced): every toast after `toastSeconds` (the default), only
 * a finished turn, or none. The stored names are kept from when the times were fixed (6 s, 10 s).
 */
export const TOAST_DURATIONS = ["all-10s", "turn-6s", "stay"] as const;
export type ToastDuration = (typeof TOAST_DURATIONS)[number];

/** How long a timed toast stays, in seconds, between these. */
export const TOAST_SECONDS_MIN = 2;
export const TOAST_SECONDS_MAX = 60;
export const TOAST_SECONDS_DEFAULT = 8;

/**
 * The window's corner the toasts stand in from regular width (Advanced): left and right are the
 * window's physical sides, also right to left. A phone's stack is always at the bottom.
 */
export const TOAST_POSITIONS = ["top-left", "top-right", "bottom-left", "bottom-right"] as const;
export type ToastPosition = (typeof TOAST_POSITIONS)[number];

/** A workspace's level: everything, only what needs the person, or the bell alone. */
export const WORKSPACE_MODES = ["everything", "needs-me", "bell-only"] as const;
export type WorkspaceMode = (typeof WORKSPACE_MODES)[number];

export interface KindPrefs {
  toast: boolean;
  sound: boolean;
  soundName: SoundName;
  desktop: boolean;
}

export interface NotificationPrefs {
  kinds: Record<NotificationKind, KindPrefs>;
  /** 0 to 100. */
  volume: number;
  /** Sounds play only while Papote is not in front. */
  soundOnlyAway: boolean;
  /** Do not disturb until this time (ms since the epoch); null: off. */
  dndUntil: number | null;
  /** Do not disturb every night, 22:00 to 8:00. */
  nightly: boolean;
  /** A conversation that needs the person still shows its toast and plays its sound under Do not disturb. */
  needsYouThrough: boolean;
  /** A desktop notification shows the entry's text; off, only the workspace and the kind. */
  showText: boolean;
  toastDuration: ToastDuration;
  /** How long a timed toast stays, `TOAST_SECONDS_MIN` to `TOAST_SECONDS_MAX`. */
  toastSeconds: number;
  toastPosition: ToastPosition;
  /** By workspace slug; absent is `everything`. */
  workspaces: Record<string, WorkspaceMode>;
}

export const DEFAULT_PREFS: NotificationPrefs = {
  kinds: {
    "needs-you": { toast: true, sound: true, soundName: "knock", desktop: true },
    notify: { toast: true, sound: true, soundName: "chime", desktop: true },
    "turn-finished": { toast: true, sound: true, soundName: "pop", desktop: true },
    notice: { toast: true, sound: false, soundName: "tick", desktop: false },
    "plugin-updated": { toast: true, sound: false, soundName: "tick", desktop: false },
  },
  volume: 70,
  soundOnlyAway: true,
  dndUntil: null,
  nightly: false,
  needsYouThrough: false,
  showText: true,
  toastDuration: "all-10s",
  toastSeconds: TOAST_SECONDS_DEFAULT,
  toastPosition: "bottom-left",
  workspaces: {},
};

function oneOf<T extends string>(list: readonly T[], value: unknown, fallback: T): T {
  return list.find((v) => v === value) ?? fallback;
}

function bool(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

function kindOf(value: unknown, fallback: KindPrefs): KindPrefs {
  if (!isRecord(value)) return { ...fallback };
  return {
    toast: bool(value.toast, fallback.toast),
    sound: bool(value.sound, fallback.sound),
    soundName: oneOf(SOUND_NAMES, value.soundName, fallback.soundName),
    desktop: bool(value.desktop, fallback.desktop),
  };
}

/** A stored value as preferences: each field that does not read keeps its default. */
export function parsePrefs(value: unknown): NotificationPrefs {
  const d = DEFAULT_PREFS;
  if (!isRecord(value)) return structuredClone(d);
  const kinds = isRecord(value.kinds) ? value.kinds : {};
  const workspaces: Record<string, WorkspaceMode> = {};
  if (isRecord(value.workspaces)) {
    for (const [slug, mode] of Object.entries(value.workspaces)) {
      const m = WORKSPACE_MODES.find((w) => w === mode);
      if (m !== undefined && m !== "everything") workspaces[slug] = m;
    }
  }
  const volume = typeof value.volume === "number" && Number.isFinite(value.volume) ? Math.round(Math.min(100, Math.max(0, value.volume))) : d.volume;
  const dndUntil = typeof value.dndUntil === "number" && Number.isFinite(value.dndUntil) ? value.dndUntil : null;
  return {
    kinds: Object.fromEntries(NOTIFICATION_KINDS.map((k) => [k, kindOf(kinds[k], d.kinds[k])])) as Record<NotificationKind, KindPrefs>,
    volume,
    soundOnlyAway: bool(value.soundOnlyAway, d.soundOnlyAway),
    dndUntil,
    nightly: bool(value.nightly, d.nightly),
    needsYouThrough: bool(value.needsYouThrough, d.needsYouThrough),
    showText: bool(value.showText, d.showText),
    toastDuration: oneOf(TOAST_DURATIONS, value.toastDuration, d.toastDuration),
    toastSeconds:
      typeof value.toastSeconds === "number" && Number.isFinite(value.toastSeconds)
        ? Math.round(Math.min(TOAST_SECONDS_MAX, Math.max(TOAST_SECONDS_MIN, value.toastSeconds)))
        : d.toastSeconds,
    toastPosition: oneOf(TOAST_POSITIONS, value.toastPosition, d.toastPosition),
    workspaces,
  };
}

/**
 * The per-workspace modes once `slug` is set to `mode`: "everything", the default, is kept by
 * leaving the workspace out, and a workspace `listed` no longer has (deleted) is dropped. Pure.
 */
export function withWorkspaceMode(
  modes: Readonly<Record<string, WorkspaceMode>>,
  slug: string,
  mode: WorkspaceMode,
  listed: (slug: string) => boolean,
): Record<string, WorkspaceMode> {
  const next = new Map(Object.entries(modes).filter(([s]) => s !== slug && listed(s)));
  if (mode !== "everything") next.set(slug, mode);
  return Object.fromEntries(next);
}

/* ---------- Do not disturb ---------- */

const HOUR_MS = 3_600_000;
/** The nightly schedule's hours, local time. */
export const NIGHT_FROM = 22;
export const NIGHT_TO = 8;

/** One hour from `now`. */
export function dndForAnHour(now: number): number {
  return now + HOUR_MS;
}

/** 8:00 tomorrow, local time. */
export function dndUntilTomorrow(now: number): number {
  const d = new Date(now);
  d.setDate(d.getDate() + 1);
  d.setHours(NIGHT_TO, 0, 0, 0);
  return d.getTime();
}

/** The next time the clock reads `hhmm` ("17:00"): today if still to come, else tomorrow; null when unreadable. */
export function dndUntilClock(hhmm: string, now: number): number | null {
  const m = /^(\d{1,2}):(\d{2})$/.exec(hhmm.trim());
  if (!m) return null;
  const h = Number(m[1]);
  const min = Number(m[2]);
  if (h > 23 || min > 59) return null;
  const d = new Date(now);
  d.setHours(h, min, 0, 0);
  if (d.getTime() <= now) d.setDate(d.getDate() + 1);
  return d.getTime();
}

function inNight(now: number): boolean {
  const h = new Date(now).getHours();
  return h >= NIGHT_FROM || h < NIGHT_TO;
}

/** When the nightly schedule that covers `now` ends: the next 8:00. */
function nightEnd(now: number): number {
  const d = new Date(now);
  if (d.getHours() >= NIGHT_FROM) d.setDate(d.getDate() + 1);
  d.setHours(NIGHT_TO, 0, 0, 0);
  return d.getTime();
}

/** Until when Do not disturb holds at `now`, the later of the two ways; null when it is off. */
export function dndEnd(prefs: Pick<NotificationPrefs, "dndUntil" | "nightly">, now: number): number | null {
  const manual = prefs.dndUntil !== null && now < prefs.dndUntil ? prefs.dndUntil : null;
  const nightly = prefs.nightly && inNight(now) ? nightEnd(now) : null;
  if (manual === null) return nightly;
  if (nightly === null) return manual;
  return Math.max(manual, nightly);
}

/** Whether Do not disturb holds at `now`. */
export function dndActive(prefs: Pick<NotificationPrefs, "dndUntil" | "nightly">, now: number): boolean {
  return dndEnd(prefs, now) !== null;
}

/* ---------- The live preferences ---------- */

const [prefs, setPrefsStore] = createStore<NotificationPrefs>(parsePrefs(readStoredJson(NOTIFICATION_PREFS_KEY)));

/** The preferences as the settings page, the bell and the toasts read them. */
export { prefs as notificationPrefs };

/**
 * Changes the preferences at once and saves them on this computer. Answers false when they could
 * not be saved (storage refused): they still hold until Papote closes.
 */
export function updatePrefs(change: (p: NotificationPrefs) => void): boolean {
  let saved = "";
  setPrefsStore(
    produce((p) => {
      change(p);
      saved = JSON.stringify(p);
    }),
  );
  return writeStored(NOTIFICATION_PREFS_KEY, saved);
}

let following = false;

/** Follows another window of this Papote changing them. */
export function followPrefsAcrossWindows(): void {
  if (following || typeof window === "undefined") return;
  following = true;
  window.addEventListener("storage", (e) => {
    if (e.key !== NOTIFICATION_PREFS_KEY && e.key !== null) return;
    setPrefsStore(reconcile(parsePrefs(readStoredJson(NOTIFICATION_PREFS_KEY))));
  });
}
