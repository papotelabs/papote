// A `shell.search` provider's answer, read as data (wiki: Core slot handlers, "shell.search"):
// `{ seq, results: [{ id, title, group?, detail?, icon?, target | action, score?, secondary?,
// shortcut? }], more? }`. Anything malformed is left out, never thrown. Pure.

import { isRecord } from "../api/json";
import { canonical } from "./chord";

export type SearchAction = { route: string } | { command: string; args: Record<string, unknown> };

export interface SearchResult {
  /** `<provider key>\n<id>`: unique across the palette. */
  key: string;
  id: string;
  /** The provider (`<plugin>.<id>`) and its plugin. */
  provider: string;
  plugin: string;
  group: string;
  title: string;
  /** Plain text under the title; a `{ count }` detail waits for the editor (piece 11): none yet. */
  detail: string | null;
  icon: string | null;
  /** Exactly one of `target` (a link) and `action`. */
  target: string | null;
  action: SearchAction | null;
  score: number;
  /** Never the palette's default. */
  secondary: boolean;
  /** A canonical key that runs it from anywhere in the palette. */
  shortcut: string | null;
}

export interface ProviderAnswer {
  provider: string;
  results: SearchResult[];
  more: number;
}

const MAX_TITLE = 200;
const MAX_DETAIL = 300;
/** Ids and names are short; a longer one is malformed. */
const MAX_ID = 200;

function text(value: unknown, max: number): string | null {
  if (typeof value !== "string") return null;
  const t = value.trim();
  return t === "" ? null : t.slice(0, max);
}

function actionOf(value: unknown): SearchAction | null {
  if (!isRecord(value)) return null;
  if (typeof value.route === "string" && value.command === undefined) return { route: value.route };
  if (typeof value.command === "string" && value.route === undefined && value.command !== "" && value.command.length <= MAX_ID) {
    return { command: value.command, args: isRecord(value.args) ? value.args : {} };
  }
  return null;
}

/** One result, or null when it breaks a rule (no id or title, both or neither of target and action). */
export function readResult(raw: unknown, provider: string, plugin: string, defaultGroup: string): SearchResult | null {
  if (!isRecord(raw)) return null;
  const id = text(raw.id, MAX_ID);
  const title = text(raw.title, MAX_TITLE);
  if (id === null || title === null) return null;
  const target = typeof raw.target === "string" && raw.target !== "" ? raw.target : null;
  const action = actionOf(raw.action);
  if ((target === null) === (action === null)) return null;
  return {
    key: `${provider}\n${id}`,
    id,
    provider,
    plugin,
    group: text(raw.group, MAX_TITLE) ?? defaultGroup,
    title,
    detail: text(raw.detail, MAX_DETAIL),
    icon: text(raw.icon, MAX_ID),
    target,
    action,
    score: typeof raw.score === "number" && Number.isFinite(raw.score) ? raw.score : 0,
    secondary: raw.secondary === true,
    shortcut: typeof raw.shortcut === "string" ? canonical(raw.shortcut) : null,
  };
}

/** The `secondary` rows taken on top of `limit` (Files' "Find in…" and "Search in all files"). */
export const MAX_SECONDARY = 8;

/**
 * A provider's answer for `seq`: at most `limit` results that are not `secondary` and
 * `MAX_SECONDARY` that are (a provider adds those on top of the limit), ids unique (a repeated id
 * is dropped); null when it is not for `seq` or not an answer at all.
 */
export function readAnswer(
  raw: unknown,
  seq: number,
  limit: number,
  provider: { key: string; plugin: string; title: string },
): ProviderAnswer | null {
  if (!isRecord(raw) || raw.seq !== seq || !Array.isArray(raw.results)) return null;
  const seen = new Set<string>();
  const results: SearchResult[] = [];
  let main = 0;
  let secondary = 0;
  // A provider lists its secondary rows after the others: read past the limit for them, not forever.
  const walk = Math.max(0, limit) + MAX_SECONDARY + 64;
  for (const entry of raw.results.slice(0, walk)) {
    if (main >= limit && secondary >= MAX_SECONDARY) break;
    const r = readResult(entry, provider.key, provider.plugin, provider.title);
    if (r === null || seen.has(r.id)) continue;
    if (r.secondary ? secondary >= MAX_SECONDARY : main >= limit) continue;
    if (r.secondary) secondary += 1;
    else main += 1;
    seen.add(r.id);
    results.push(r);
  }
  const more = typeof raw.more === "number" && Number.isInteger(raw.more) && raw.more > 0 ? raw.more : 0;
  return { provider: provider.key, results, more };
}

/** How many results match in all: those listed that are not `secondary`, and `more`. */
export function answerTotal(answer: ProviderAnswer): number {
  return answer.results.filter((r) => !r.secondary).length + answer.more;
}

/** `answer` with result `id`'s detail set (`search.update`); null when it has no such result. */
export function withDetail(answer: ProviderAnswer, id: string, detail: string | null): ProviderAnswer | null {
  if (!answer.results.some((r) => r.id === id)) return null;
  return { ...answer, results: answer.results.map((r) => (r.id === id ? { ...r, detail } : r)) };
}

