// What the tab and the panel draw, worked out from the backend's answer without drawing: a size,
// a model's details, the share of a loaded model on the GPU, when it unloads, and the server's
// badge. Plain functions, tested in test/model.test.ts.

import type { StatusState } from "@papote/plugin";
import type { LocalModel, RunningModel, ServerState } from "../shared/types.ts";
import type { Key, Strings } from "./strings.ts";

/** How often the views read Ollama again while shown, in ms. */
export const REFRESH_MS = 30_000;

/**
 * Past this far ahead, an unload time means "never": Ollama run with `keep_alive: -1` answers a
 * date centuries away.
 */
export const NEVER_AFTER_MS = 365 * 86_400_000;

/** A size in words, or "–" when Ollama did not say. */
export function sizeText(bytes: number | null, s: Strings): string {
  return bytes === null ? "–" : s.bytes(bytes);
}

/** The sum of the sizes known. */
export function totalBytes(list: readonly { size: number | null }[]): number {
  return list.reduce((sum, m) => sum + (m.size ?? 0), 0);
}

/** `3.2B · Q4_K_M`: the parameters and the quantization said, or "". */
export function detailOf(m: Pick<LocalModel, "parameterSize" | "quantization">): string {
  return [m.parameterSize, m.quantization].filter((x): x is string => x !== null && x !== "").join(" · ");
}

/** The share of a loaded model on the GPU, 0 to 1; null when a size is unknown. */
export function gpuShare(m: Pick<RunningModel, "size" | "sizeVram">): number | null {
  if (m.size === null || m.sizeVram === null) return null;
  if (m.size <= 0) return null;
  return Math.min(1, Math.max(0, m.sizeVram / m.size));
}

/** Where a loaded model sits, as `ollama ps` says it: `100% GPU`, `100% CPU`, `48% CPU / 52% GPU`. */
export function processorText(m: Pick<RunningModel, "size" | "sizeVram">, s: Strings): string {
  const gpu = gpuShare(m);
  if (gpu === null) return "–";
  // Rounded as shown: a share that rounds to a whole side is that side alone.
  const gpuPercent = Math.round(gpu * 100);
  if (gpuPercent >= 100) return s.t("gpu", { percent: s.percent(1) });
  if (gpuPercent <= 0) return s.t("cpu", { percent: s.percent(1) });
  return s.t("split", { cpu: s.percent(1 - gpuPercent / 100), gpu: s.percent(gpuPercent / 100) });
}

/** An ISO time in ms, or null. */
export function isoMs(iso: string | null): number | null {
  if (!iso) return null;
  const ms = Date.parse(iso);
  return Number.isFinite(ms) ? ms : null;
}

/** When a loaded model unloads: at a time to come, never, already (it is unloading), or not said. */
export type Expiry = { kind: "at"; ms: number } | { kind: "never" } | { kind: "past" } | { kind: "unknown" };

export function expiryOf(iso: string | null, now: number): Expiry {
  const ms = isoMs(iso);
  if (ms === null) return { kind: "unknown" };
  if (ms <= now) return { kind: "past" };
  if (ms - now > NEVER_AFTER_MS) return { kind: "never" };
  return { kind: "at", ms };
}

/** The server's badge: its state on the shared vocabulary, and its word. Not running is a state to act on, never a failure. */
export function serverLook(server: ServerState): { state: StatusState; word: Key } {
  switch (server) {
    case "up": return { state: "succeeded", word: "up" };
    case "down": return { state: "warning", word: "down" };
    case "refused": return { state: "error", word: "refused" };
    default: return { state: "warning", word: "notOllama" };
  }
}

/** `columns` of the Dashboard's context, 1 to 4; 1 when it says none. */
export function columnsOf(context: unknown): number {
  const c = typeof context === "object" && context !== null ? (context as Record<string, unknown>).columns : undefined;
  return typeof c === "number" && Number.isInteger(c) && c >= 1 && c <= 4 ? c : 1;
}
