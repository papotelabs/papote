// What the tab and the panel draw, worked out from the backend's answer without drawing: a size,
// a model's details, the share of a loaded model on the GPU, when it unloads, and the server's
// badge. Plain functions, tested in test/model.test.ts.

import type { StatusState } from "@papote/plugin";
import { sentence } from "@papote/plugin/provider";
import type { CatalogueEntry, Download, LocalModel, OllamaState, RunningModel, ServerState } from "../shared/types.ts";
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

/** A model's row state: loaded now, on disk only, being loaded, being deleted. */
export type RowState = "loaded" | "onDisk" | "loading" | "deleting";

/** The state of the local model `name`, and what `/api/ps` says of it when loaded. */
export function rowState(name: string, st: Pick<OllamaState, "running" | "loading" | "removing">): { state: RowState; running: RunningModel | null } {
  const running = st.running?.find((m) => m.name === name) ?? null;
  if (st.removing === name) return { state: "deleting", running };
  if (running) return { state: "loaded", running };
  if (st.loading.includes(name)) return { state: "loading", running: null };
  return { state: "onDisk", running: null };
}

/** The download's share done, 0 to 100; null when its size is not known. */
export function downloadPercent(d: Pick<Download, "completed" | "total">): number | null {
  if (d.total === null || d.total <= 0) return null;
  return Math.min(100, Math.max(0, Math.round((d.completed / d.total) * 100)));
}

/** `2.14 GB of 5.23 GB · 38 MB/s · about 1 min left`: what is known of it. */
export function downloadLine(d: Download, s: Strings): string {
  const parts = [d.total === null ? s.t("amountSoFar", { done: s.bytes(d.completed) }) : s.t("amount", { done: s.bytes(d.completed), total: s.bytes(d.total) })];
  if (d.rate !== null && d.rate > 0) parts.push(s.t("rate", { rate: s.bytes(d.rate) }));
  if (d.remainingMs !== null && d.remainingMs > 0) parts.push(s.t("left", { time: s.duration(Math.max(60_000, Math.ceil(d.remainingMs / 60_000) * 60_000)) }));
  return parts.join(" · ");
}

/** `0.6b to 235b`, or the sizes one by one when there are three or fewer. */
export function sizeRange(sizes: readonly string[], s: Strings): string {
  if (sizes.length <= 3) return sizes.join(", ");
  return s.t("sizeRange", { from: sizes[0] ?? "", to: sizes.at(-1) ?? "" });
}

/** A catalogue entry's second line: what it is, its sizes, how often downloaded, when updated. */
export function entryDetail(e: CatalogueEntry, s: Strings, now: number): string {
  const facts: string[] = [];
  if (e.sizes.length > 0) facts.push(sizeRange(e.sizes, s));
  if (e.downloads !== null) facts.push(s.t("downloadsCount", { count: s.compact(e.downloads) }));
  const updated = isoMs(e.updated);
  if (updated !== null) facts.push(s.t("updatedAgo", { time: s.ago(updated, now) }));
  // A sentence whatever its punctuation, so the facts never run into it.
  const about = e.description ? sentence(e.description) : s.t("noDescription");
  return facts.length > 0 ? `${about} ${facts.join(" · ")}` : about;
}

/** A part of a name, as the registry takes it: letters, digits, `.`, `-`, `_`, starting with a letter or digit. */
const PART = /^[A-Za-z0-9][A-Za-z0-9._-]{0,79}$/;
const TAG = /^[A-Za-z0-9_][A-Za-z0-9._-]{0,79}$/;

/**
 * `qwen3:8b`, `qwen3` (the tag `latest`) or `user/model:tag`, split: the model as ollama.com names
 * it and its tag; null when it is no such name (the backend checks it again before any URL).
 * `library/qwen3` is the library's own `qwen3`, as the backend reads it; another namespace stays.
 */
export function parseName(text: string): { model: string; tag: string; full: string } | null {
  const trimmed = text.trim();
  const colon = trimmed.indexOf(":");
  const path = colon === -1 ? trimmed : trimmed.slice(0, colon);
  const tag = colon === -1 ? "latest" : trimmed.slice(colon + 1);
  const parts = path.split("/");
  if (parts.length > 2 || !parts.every((p) => PART.test(p) && !p.includes("..")) || !TAG.test(tag) || tag.includes("..")) return null;
  const model = parts.length === 2 && parts[0] === "library" ? (parts[1] ?? path) : path;
  return { model, tag, full: `${model}:${tag}` };
}

/** The tags of `model` on this computer, by Ollama's names (`qwen3:4b`). */
export function localTags(model: string, local: readonly Pick<LocalModel, "name">[]): Set<string> {
  const tags = new Set<string>();
  for (const m of local) {
    const p = parseName(m.name);
    if (p?.model === model) tags.add(p.tag);
  }
  return tags;
}

/** `columns` of the Dashboard's context, 1 to 4; 1 when it says none. */
export function columnsOf(context: unknown): number {
  const c = typeof context === "object" && context !== null ? (context as Record<string, unknown>).columns : undefined;
  return typeof c === "number" && Number.isInteger(c) && c >= 1 && c <= 4 ? c : 1;
}
