// Explain (on every card and tool call of a conversation): the card as Markdown for the server's
// hidden model call (`card.explain`), and the cache of what it answered, so a re-render or a
// reopened conversation never asks twice. The builders and the cache are pure; the cache is handed
// the request, and the shell's own instance (`explains`) the real one.

import type { Card } from "@bindings/Card";
import { createSignal } from "solid-js";
import { explainCard, messageOf } from "./client";
import type { ToolResult } from "./command";
import { exs, type ExplainKey } from "./explainStrings";
import { argsText, code, cut, fenced, pluginOfTool } from "./investigate";
import { keptRead, keptStore } from "./kept";

/** The card text sent is cut to this many characters (the server refuses more). */
export const CARD_MAX = 16000;
/** A tool call's result, in the text, is cut past this many characters. */
export const RESULT_MAX = 4000;
/** A long field of a card (its details, a preview) is cut past this many characters. */
export const FIELD_MAX = 3000;
/** The cache keeps this many entries. */
export const CACHE_MAX = 200;

/** `text` cut so it, with the note of what was cut, fits `max` characters. */
export function fit(text: string, max: number): string {
  if (text.length <= max) return text;
  const note = exs("msg.cut", { count: text.length });
  let keep = text.slice(0, Math.max(0, max - note.length));
  // Not in the middle of a surrogate pair.
  if (/[\uD800-\uDBFF]$/.test(keep)) keep = keep.slice(0, -1);
  return `${keep}${exs("msg.cut", { count: text.length - keep.length })}`;
}

function fact(label: ExplainKey, value: string): string {
  return `- ${exs(label)}: ${value}`;
}

/** One line of text for a list item: newlines flattened. */
function oneLine(text: string): string {
  return text
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line !== "")
    .join(" ");
}

function questionSections(data: Extract<Card, { kind: "question" }>["data"]): string[] {
  return data.questions.map((q) => {
    const lines = [
      `### ${oneLine(q.header)}`,
      "",
      fact("msg.question", oneLine(q.question)),
      `- ${q.multiSelect ? exs("msg.multi") : exs("msg.single")}`,
    ];
    for (const o of q.options) {
      lines.push(`- ${exs("msg.option")} ${code(o.label)}: ${oneLine(o.description)}`);
      if (o.preview !== undefined && o.preview !== "") lines.push("", fenced(cut(o.preview, FIELD_MAX), "markdown"));
    }
    return lines.join("\n");
  });
}

function confirmationSections(data: Extract<Card, { kind: "confirmation" }>["data"]): string[] {
  const facts = [fact("msg.action", oneLine(data.action)), fact("msg.why", data.why)];
  if (data.tool !== undefined) facts.push(fact("msg.tool", code(data.tool)));
  if (data.host !== undefined) facts.push(fact("msg.host", code(data.host)));
  if (data.plugin !== undefined) facts.push(fact("msg.plugin", `${data.plugin.name} (${code(data.plugin.id)})`));
  if (data.target !== undefined) facts.push(fact("msg.target", oneLine(data.target)));
  if (data.firstUse === true) facts.push(`- ${exs("msg.firstUse")}`);
  if (data.typeToConfirm !== undefined) facts.push(`- ${exs("msg.typed")}`);
  const sections = [facts.join("\n")];
  const warnings = data.warnings ?? [];
  if (warnings.length > 0) sections.push(`${exs("msg.warnings")}:\n${warnings.map((w) => `- ${oneLine(w)}`).join("\n")}`);
  const choices = data.choices ?? [];
  if (choices.length > 0) sections.push(`${exs("msg.choices")}:\n${choices.map((c) => `- ${code(c.title)}${c.danger === true ? " (danger)" : ""}`).join("\n")}`);
  if (data.details !== "") sections.push(`${exs("msg.details")}:\n\n${fenced(cut(data.details, FIELD_MAX), "markdown")}`);
  return sections;
}

/**
 * The card as Markdown for the explainer: its kind, owner, status, the answer when given, then
 * what its kind holds (each question with its options, a confirmation's action, details and
 * choices; any other kind its plain-text fallback and its data as JSON). A secret card tells
 * its fallback only, never its data. Cut to `CARD_MAX`.
 */
export function buildCardText(card: Card): string {
  const head = [
    fact("msg.kind", code(card.kind)),
    fact("msg.owner", code(card.owner)),
    ...(card.status === null ? [] : [fact("msg.status", card.status)]),
  ];
  if (card.outcome !== null) head.push(fact("msg.outcome", code(cut(JSON.stringify(card.outcome), 500))));
  const own = card.owner === "papote";
  const sections: string[] = [`# ${exs("msg.card")}`, head.join("\n")];
  if (own && card.kind === "question") sections.push(...questionSections((card as Extract<Card, { kind: "question" }>).data));
  else if (own && card.kind === "confirmation") sections.push(...confirmationSections((card as Extract<Card, { kind: "confirmation" }>).data));
  else {
    if (typeof card.fallback === "string" && card.fallback.trim() !== "") {
      sections.push(`${exs("msg.fallback")}:\n\n${fenced(cut(card.fallback, FIELD_MAX), "text")}`);
    }
    if (!(own && card.kind === "secret")) {
      const data = argsText((card as { data?: unknown }).data);
      sections.push(`${exs("msg.data")}:\n\n${fenced(data.text, data.json ? "json" : "text")}`);
    }
  }
  return fit(`${sections.join("\n\n")}\n`, CARD_MAX);
}

/**
 * A tool call as Markdown for the explainer: the tool and its plugin, its arguments as the model
 * sent them (`argsText`), and its result: failed or not, its text cut to `RESULT_MAX`; or that it
 * has none yet. Cut to `CARD_MAX`.
 */
export function buildToolCallText(tool: string, input: unknown, result: ToolResult | undefined): string {
  const plugin = pluginOfTool(tool);
  const facts = [fact("msg.name", code(tool))];
  if (plugin !== undefined) facts.push(fact("msg.plugin", code(plugin)));
  const sections = [`# ${exs("msg.toolCall")}`, facts.join("\n")];
  if (input !== undefined) {
    const args = argsText(input);
    sections.push(`${exs("msg.args")}:\n\n${fenced(args.text, args.json ? "json" : "text")}`);
  }
  if (result === undefined) sections.push(exs("msg.noResult"));
  else sections.push(`${result.isError ? exs("msg.failed") : exs("msg.ok")}\n\n${exs("msg.result")}:\n\n${fenced(cut(result.content, RESULT_MAX), "text")}`);
  return fit(`${sections.join("\n\n")}\n`, CARD_MAX);
}

/** The cache key of a card. */
export function cardKey(card: Pick<Card, "id">): string {
  return `card:${card.id}`;
}

/** The cache key of a tool call. */
export function toolCallKey(callId: string): string {
  return `tool:${callId}`;
}

/** Where an explanation stands. */
export type ExplainState = { state: "loading" } | { state: "done"; text: string } | { state: "failed"; message: string };

/** What a cache asks to explain: the conversation and the card's Markdown. */
export type ExplainRequest = (conversation: string, card: string) => Promise<string>;

/** A cache of explanations, by conversation and key; see {@link createExplainCache}. */
export interface ExplainCache {
  /** The entry, if any; read in a Solid computation it tracks the cache. */
  get(conversation: string, key: string): ExplainState | undefined;
  /** Asks once: nothing when the entry is loading or done; a failed entry is asked again. `text` is built only when asked. */
  explain(conversation: string, key: string, text: () => string): Promise<void>;
  /** Clears a failed entry and asks again; nothing for another state. */
  retry(conversation: string, key: string, text: () => string): Promise<void>;
  /** Calls `fn` on every change; answers how to stop. */
  subscribe(fn: () => void): () => void;
}

/**
 * A cache over `ask`, holding the last `max` entries (the oldest are dropped, never one that
 * loads). One request per entry whatever the clicks; a failure is kept as `failed` until a retry.
 */
export function createExplainCache(ask: ExplainRequest, max = CACHE_MAX, kept?: ExplainKept): ExplainCache {
  const entries = new Map<string, ExplainState>();
  const listeners = new Set<() => void>();
  const [rev, bump] = createSignal(0);
  const idOf = (conversation: string, key: string) => `${conversation}\n${key}`;
  const changed = () => {
    bump((n) => n + 1);
    for (const fn of [...listeners]) fn();
  };
  const set = (id: string, value: ExplainState) => {
    entries.delete(id);
    entries.set(id, value);
    for (const [other, v] of entries) {
      if (entries.size <= max) break;
      if (v.state !== "loading" && other !== id) entries.delete(other);
    }
    changed();
  };
  /** The entry held, else the answer kept from an earlier session, held from now on. */
  const held = (conversation: string, key: string): ExplainState | undefined => {
    const id = idOf(conversation, key);
    const existing = entries.get(id);
    if (existing !== undefined) return existing;
    const answer = kept?.read(conversation, key);
    if (answer === undefined) return undefined;
    const done: ExplainState = { state: "done", text: answer };
    entries.set(id, done);
    return done;
  };
  const run = async (conversation: string, key: string, text: () => string): Promise<void> => {
    const id = idOf(conversation, key);
    const existing = held(conversation, key);
    if (existing !== undefined && existing.state !== "failed") return;
    const mine: ExplainState = { state: "loading" };
    set(id, mine);
    try {
      const answer = await ask(conversation, text());
      if (entries.get(id) !== mine) return;
      set(id, { state: "done", text: answer });
      kept?.write(conversation, key, answer);
    } catch (err) {
      if (entries.get(id) === mine) set(id, { state: "failed", message: messageOf(err) });
    }
  };
  return {
    get(conversation, key) {
      rev();
      return held(conversation, key);
    },
    explain: run,
    retry(conversation, key, text) {
      const id = idOf(conversation, key);
      if (entries.get(id)?.state !== "failed") return Promise.resolve();
      entries.delete(id);
      return run(conversation, key, text);
    },
    subscribe(fn) {
      listeners.add(fn);
      return () => { listeners.delete(fn); };
    },
  };
}

/** Where a cache keeps its answers across sessions, and reads them back. */
export interface ExplainKept {
  read(conversation: string, key: string): string | undefined;
  write(conversation: string, key: string, text: string): void;
}

/** An answer kept is at most this long; a longer one is asked again in a later session. */
export const KEPT_ANSWER_MAX = 8000;
/** Answers kept at most, the least recently written dropped first. */
export const KEPT_ANSWERS = 40;

// Per conversation (a secret one's never reach storage): `<conversation>/<key>`.
const answers = keptStore("frame.explain.answer", "", keptRead.text(KEPT_ANSWER_MAX), { scope: "conversation", max: KEPT_ANSWERS });

/** The shell's cache of explanations, over `card.explain`; its answers kept (`frame.explain.answer`). */
export const explains = createExplainCache(explainCard, CACHE_MAX, {
  read: (conversation, key) => {
    const text = answers.get(`${conversation}/${key}`);
    return text === "" ? undefined : text;
  },
  write: (conversation, key, text) => { if (text.length <= KEPT_ANSWER_MAX) answers.set(`${conversation}/${key}`, text); },
});
