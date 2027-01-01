// What the views work out before they draw: no component here, so it is tested on its own.

import type { ComfyState, ImageSummary, JobSummary } from "../shared/types.ts";
import type { Strings } from "./strings.ts";

/** ComfyUI's own address, the one origin the tab frames. */
export const COMFY_URL = "http://127.0.0.1:8188";
/** How often the tab reads ComfyUI's state. */
export const STATE_MS = 3000;
/** How often a card reads its run while an image is being made (the `jobs` event comes too). */
export const CARD_MS = 2000;

/** Where ComfyUI is, as the tab tells it. */
export type Phase = "up" | "starting" | "down";

export function phaseOf(st: ComfyState): Phase {
  if (st.up) return "up";
  return st.run?.live ? "starting" : "down";
}

/** The folder Start uses: the one chosen, else the one found. */
export const startFolder = (st: ComfyState): string | null => st.folder ?? st.found;

/** `VRAM 4 GB / 16 GB`, or null when ComfyUI did not say. */
export function vramText(st: ComfyState, s: Strings): string | null {
  if (st.vramTotal === null || st.vramFree === null) return null;
  return s.t("vram", { used: s.bytes(Math.max(0, st.vramTotal - st.vramFree)), total: s.bytes(st.vramTotal) });
}

/** A prompt in one short line. */
export function shortPrompt(prompt: string, max = 60): string {
  const one = prompt.replace(/\s+/g, " ").trim();
  return one.length > max ? `${one.slice(0, max - 1).trimEnd()}…` : one;
}

/** The image of a run not over yet, the first. */
export const activeImage = (job: JobSummary): ImageSummary | null => job.images.find((i) => !["done", "failed", "cancelled"].includes(i.state)) ?? null;

/** `1024 × 1024`, or null. */
export function sizeText(width: number | null, height: number | null): string | null {
  return width !== null && height !== null ? `${width} × ${height}` : null;
}

/** Where an image not done is, in words. */
export function imageStateText(i: ImageSummary, s: Strings): string {
  switch (i.state) {
    case "waiting": return s.t("waiting");
    case "queued": return i.ahead ? s.t("queuedAhead", { ahead: i.ahead }) : s.t("queued");
    case "running": return s.t("generating");
    case "cancelled": return s.t("cancelled");
    case "failed": return s.t("imageFailed", { reason: i.error ?? "" });
    case "done": return "";
  }
}

/** The first line of what the model received: what the folded disclosure shows. */
export const firstLine = (text: string): string => text.split("\n")[0] ?? "";

/** Whether `text` may be a folder's whole path (the backend checks it again). */
export function looksAbsolute(text: string): boolean {
  return /^[A-Za-z]:[\\/]/.test(text) || text.startsWith("/");
}

/** A workflow id from its name: `Flux portrait` gives `flux-portrait`. */
export function idFromName(name: string): string {
  return trimDashes(name.toLowerCase().normalize("NFKD").replace(/[^a-z0-9]+/g, "-")).slice(0, 40);
}

/** `text` without the dashes at its ends, in one pass (a `-+$` pattern backtracks on long runs). */
function trimDashes(text: string): string {
  let from = 0;
  let to = text.length;
  while (from < to && text[from] === "-") from += 1;
  while (to > from && text[to - 1] === "-") to -= 1;
  return text.slice(from, to);
}

/** The run and image a tab address names: `image/<run>/<n>`. */
export function imageRoute(path: readonly string[]): { run: string; n: number } | null {
  if (path[0] !== "image" || path.length !== 3) return null;
  const run = path[1] ?? "";
  const n = Number(path[2]);
  return /^r[0-9a-z]{6,12}$/.test(run) && Number.isInteger(n) && n >= 1 && n <= 8 ? { run, n } : null;
}

/** Plain decimal notation only: `Number` also reads `0x10`, `1e3` as an integer, or `Infinity`. */
const WHOLE = /^-?[0-9]+$/;
const DECIMAL = /^-?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][-+]?[0-9]+)?$/;

/** The value a default field holds, typed for its input; `null` when empty or not of its kind. */
export function parseDefault(kind: string, text: string): string | number | boolean | null {
  const t = text.trim();
  if (kind === "text") return text;
  if (kind === "boolean") return t === "true" ? true : t === "false" ? false : null;
  if (kind === "integer") {
    const n = Number(t);
    return WHOLE.test(t) && Number.isSafeInteger(n) ? n : null;
  }
  const n = Number(t);
  return DECIMAL.test(t) && Number.isFinite(n) ? n : null;
}

/** Why a default field's text cannot be saved: typed, yet not of its input's kind. Empty is no
 * problem (for the seed, it means random). */
export function defaultProblem(kind: string, text: string): "notWhole" | "notNumber" | "notBoolean" | null {
  if (kind === "text" || text.trim() === "" || parseDefault(kind, text) !== null) return null;
  return kind === "integer" ? "notWhole" : kind === "boolean" ? "notBoolean" : "notNumber";
}
