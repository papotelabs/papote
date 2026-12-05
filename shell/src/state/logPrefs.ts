// Settings › General › Logs (wiki: Log widget, "Settings: the cap is the person's"): how many lines
// and how much text each log keeps in memory. A memory budget is this computer's, not a
// workspace's: kept in localStorage like the theme, under one key, followed across windows (the
// `storage` event). A stored value that does not read keeps its default; parsing never throws.

import { LOG_LINES, LOG_MIB } from "@papote/plugin";
import { createSignal } from "solid-js";
import { readStoredJson, writeStored } from "./browserStorage";

/** localStorage's key. */
export const LOG_PREFS_KEY = "papote.logs";

/** The memory choices offered, in MiB (the mockup's list). */
export const LOG_MIB_CHOICES = [1, 2, 4, 8, 16, 32, 64] as const;

export interface LogPrefs {
  /** Lines kept per log, 100 to 100,000. */
  maxLines: number;
  /** Text kept per log, in MiB, 1 to 64. */
  maxMib: number;
}

export const DEFAULT_LOG_PREFS: LogPrefs = { maxLines: LOG_LINES.default, maxMib: LOG_MIB.default };

/** Group separators a person may type in a number ("10,000", "10 000", "10.000", "10'000"; `\s` takes the no-break spaces). */
const GROUPING = /[\s,._']/g;

/** The number a field holds: a number as is, a typed string without its group separators, else NaN. */
function numberTyped(value: unknown): number {
  if (typeof value === "number") return value;
  if (typeof value !== "string" || value.trim() === "") return Number.NaN;
  return Number(value.replace(GROUPING, ""));
}

/** A line cap typed by the person: a whole number in range, else null (the field says so). */
export function linesOf(value: unknown): number | null {
  const n = numberTyped(value);
  return Number.isInteger(n) && n >= LOG_LINES.min && n <= LOG_LINES.max ? n : null;
}

function mibOf(value: unknown): number | null {
  return typeof value === "number" && (LOG_MIB_CHOICES as readonly number[]).includes(value) ? value : null;
}

export function parseLogPrefs(value: unknown): LogPrefs {
  if (typeof value !== "object" || value === null) return { ...DEFAULT_LOG_PREFS };
  const v = value as Record<string, unknown>;
  return {
    maxLines: linesOf(v.maxLines) ?? DEFAULT_LOG_PREFS.maxLines,
    maxMib: mibOf(v.maxMib) ?? DEFAULT_LOG_PREFS.maxMib,
  };
}

const [prefs, setPrefs] = createSignal<LogPrefs>(parseLogPrefs(readStoredJson(LOG_PREFS_KEY)));

/** The caps now; reactive. */
export const logPrefs = prefs;

/**
 * Applies at once (the open logs drop their oldest lines if over) and saves on this computer;
 * false when it could not be saved (it still holds until Papote closes).
 */
export function setLogPrefs(next: LogPrefs): boolean {
  const checked = parseLogPrefs(next);
  setPrefs(checked);
  const isDefault = checked.maxLines === DEFAULT_LOG_PREFS.maxLines && checked.maxMib === DEFAULT_LOG_PREFS.maxMib;
  return writeStored(LOG_PREFS_KEY, isDefault ? null : JSON.stringify(checked));
}

if (typeof window !== "undefined") {
  window.addEventListener("storage", (e) => {
    if (e.key !== LOG_PREFS_KEY && e.key !== null) return;
    setPrefs(parseLogPrefs(readStoredJson(LOG_PREFS_KEY)));
  });
}
