// Checks of what the backend sends the views. An event's data and an answer are checked like any
// input: a backend of another version may send another shape.

import type { LogLinkEvent } from "@papote/plugin/view";
import type { Flood, History, Probe, ProbeName, Roll, TickerState } from "../shared/types.ts";

export function isHistory(data: unknown): data is History {
  if (typeof data !== "object" || data === null) return false;
  const h = data as Partial<History>;
  return Number.isInteger(h.count) && Array.isArray(h.recent) && h.recent.every((r: Partial<Roll> | null) =>
    typeof r === "object" && r !== null && Array.isArray(r.rolls) && Number.isInteger(r.total)
    && Number.isInteger(r.count) && Number.isInteger(r.sides));
}

const PROBE_NAMES: readonly ProbeName[] = ["read-workspace", "write-workspace", "leave-sandbox"];

/** `probe`'s answer: the views say it in their own words, from `what`, `allowed` and `path`. */
export function isProbe(data: unknown): data is Probe {
  if (typeof data !== "object" || data === null) return false;
  const p = data as Partial<Probe>;
  return (PROBE_NAMES as readonly unknown[]).includes(p.what) && typeof p.path === "string" && typeof p.allowed === "boolean";
}

/** Saved data is not checked by anyone else: a card from an older version may lack fields. */
export function isRoll(data: unknown): data is Roll {
  if (typeof data !== "object" || data === null) return false;
  const r = data as Partial<Roll>;
  return Number.isInteger(r.count) && Number.isInteger(r.sides) && Number.isInteger(r.total)
    && Array.isArray(r.rolls) && r.rolls.every((n) => Number.isInteger(n));
}

/** `log.flood`'s answer. */
export function isFlood(data: unknown): data is Flood {
  if (typeof data !== "object" || data === null) return false;
  const f = data as Partial<Flood>;
  return Number.isInteger(f.lines) && Number.isInteger(f.notices);
}

export function isTickerState(data: unknown): data is TickerState {
  if (typeof data !== "object" || data === null) return false;
  const t = data as Partial<TickerState>;
  return typeof t.on === "boolean" && Number.isInteger(t.line);
}

/** A `link` event of `ui-log` as the contract has it (wiki: Log widget, "Links"). */
export function isLogLink(data: unknown): data is LogLinkEvent {
  if (typeof data !== "object" || data === null) return false;
  const l = data as Record<string, unknown>;
  const optionalInt = (v: unknown) => v === undefined || Number.isInteger(v);
  if (l.kind === "url") return typeof l.href === "string";
  return l.kind === "path" && typeof l.path === "string" && (l.resolved === undefined || typeof l.resolved === "string")
    && optionalInt(l.line) && optionalInt(l.col);
}
