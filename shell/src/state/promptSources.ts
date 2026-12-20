// Which instruction files each model call of a conversation was given (Message.promptSources),
// and what changed from the call before it. A message carries them when its model call recorded
// them (an outside agent's session: the first message of each segment); older messages and the
// others carry none and show nothing. Calls are compared within one lane: the conversation's own
// turns, or one called agent's nested runs, whose instructions are another agent's and would read
// as a change at every step in and out.

import type { AgentOrigin } from "@bindings/AgentOrigin";
import type { Message } from "@bindings/Message";
import type { PromptSource } from "@bindings/PromptSource";
import type { PromptSources } from "@bindings/PromptSources";
import type { Turn } from "@bindings/Turn";
import { createMemo } from "solid-js";

/** How one file differs from the previous call's: `changed` carries the fingerprint it had. */
export type SourceDiff =
  | { change: "added" | "removed"; source: PromptSource }
  | { change: "changed"; source: PromptSource; before: string };

/** One call's instructions, and what changed from the previous call of its lane. */
export interface PromptView {
  sources: PromptSources;
  /** When the reply was made (ms): the date a text it was sent is shown under (state/promptText.ts). */
  at: number;
  /** When the previous call of its lane was made, the one a `removed` file was last sent with; null on the first. */
  beforeAt: number | null;
  /**
   * null: the first call of its lane, or the same text as the one before. Else the files that
   * differ, empty when no file does: the parts Papote writes from data changed.
   */
  changes: readonly SourceDiff[] | null;
}

/** One message, in the conversation's order, as the comparison reads it. */
export interface PromptEntry {
  id: string;
  /** Which calls it is compared with: "" for the conversation's own, the called agent's name for a nested run. */
  lane: string;
  /** When it was made (ms). */
  at: number;
  sources: PromptSources | undefined;
}

/** The short form of a fingerprint shown beside a file: its first 12 hex digits. */
export function shortFingerprint(fingerprint: string): string {
  return fingerprint.slice(0, 12);
}

function originKey(origin: AgentOrigin): string {
  return origin.kind === "plugin" ? `plugin:${origin.plugin}` : origin.kind;
}

/** What names one file across calls: its kind, where it comes from and its path. */
export function sourceKey(source: PromptSource): string {
  return `${source.kind}\u0000${originKey(source.origin)}\u0000${source.path}`;
}

/** The files that differ from `before` to `after`: removed first, in `before`'s order, then the rest in `after`'s. */
export function diffSources(before: readonly PromptSource[], after: readonly PromptSource[]): SourceDiff[] {
  const was = new Map(before.map((s) => [sourceKey(s), s]));
  const now = new Set(after.map(sourceKey));
  const out: SourceDiff[] = [];
  for (const s of before) if (!now.has(sourceKey(s))) out.push({ change: "removed", source: s });
  for (const s of after) {
    const old = was.get(sourceKey(s));
    if (old === undefined) out.push({ change: "added", source: s });
    else if (old.fingerprint !== s.fingerprint) out.push({ change: "changed", source: s, before: old.fingerprint });
  }
  return out;
}

/** Each message that carries instructions, by id, with what changed from the previous one of its lane. */
export function promptViews(entries: readonly PromptEntry[]): Map<string, PromptView> {
  const out = new Map<string, PromptView>();
  const last = new Map<string, { sources: PromptSources; at: number }>();
  for (const e of entries) {
    if (e.sources === undefined) continue;
    const prev = last.get(e.lane);
    const changes = prev === undefined || prev.sources.fingerprint === e.sources.fingerprint ? null : diffSources(prev.sources.sources, e.sources.sources);
    out.set(e.id, { sources: e.sources, at: e.at, beforeAt: prev?.at ?? null, changes });
    last.set(e.lane, { sources: e.sources, at: e.at });
  }
  return out;
}

/** A reply folded into a tool group whose call was given other instructions than the call before. */
export interface FoldedChange {
  message: string;
  view: PromptView;
}

/**
 * The changes a tool group holds, in order: those of its replies folded whole into it (`hidden`),
 * which are not drawn themselves. A reply drawn itself shows its own, so it is left out.
 */
export function foldedChanges(
  messages: readonly string[],
  hidden: (id: string) => boolean,
  prompt: ((id: string) => PromptView | undefined) | undefined,
): FoldedChange[] {
  if (prompt === undefined) return [];
  const out: FoldedChange[] = [];
  for (const id of messages) {
    if (!hidden(id)) continue;
    const view = prompt(id);
    if (view?.changes) out.push({ message: id, view });
  }
  return out;
}

/**
 * The views of a conversation's messages, `items` its timeline (`m:<id>` keys for messages). Reads
 * each message's role, turn, time and instructions only, so text streaming in does not recompute it.
 */
export function createPromptViews(
  messages: () => Record<string, Message | null | undefined>,
  turns: () => Record<string, Turn | undefined>,
  items: () => readonly string[],
): (id: string) => PromptView | undefined {
  const views = createMemo(() => {
    const entries: PromptEntry[] = [];
    for (const key of items()) {
      const m = key.startsWith("m:") ? messages()[key.slice(2)] : undefined;
      if (m?.role !== "assistant" || m.promptSources === undefined) continue;
      entries.push({ id: m.id, lane: turns()[m.turnId]?.parent?.agent ?? "", at: m.createdAt, sources: m.promptSources });
    }
    return promptViews(entries);
  });
  return (id) => views().get(id);
}
