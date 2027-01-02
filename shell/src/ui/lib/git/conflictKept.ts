// What a `ui-conflict` keeps under its owner's `keep` (useKept.ts): the choice made for each
// conflict, tied to the text they were made on by a hash of it, so another text has none. Only a
// partial set is kept (Conflict.tsx): a complete one is the owner's to act on when it is made.

import type { ConflictChoice } from "@papote/plugin";

/** The choices made on one text: its hash, and each conflict's index with its choice. */
export interface KeptChoices {
  hash: string;
  choices: readonly (readonly [number, ConflictChoice])[];
}

/** The most choices kept: a file has no more conflicts than this that anyone resolves by hand. */
const MAX_CHOICES = 1000;
const CHOICES: ReadonlySet<unknown> = new Set<ConflictChoice>(["ours", "theirs", "both"]);

/** A short hash of `text` (FNV-1a, 32 bits) with its length: enough to tell one file's text from another. */
export function textHash(text: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return `${h.toString(16)}:${String(text.length)}`;
}

/** Kept choices read back: a hash and pairs of a conflict's index and a choice. */
export function readChoices(value: unknown): KeptChoices | undefined {
  const v = value as { hash?: unknown; choices?: unknown } | null;
  if (typeof v !== "object" || v === null || typeof v.hash !== "string" || !Array.isArray(v.choices)) return undefined;
  const choices: (readonly [number, ConflictChoice])[] = [];
  for (const pair of v.choices.slice(0, MAX_CHOICES)) {
    if (!Array.isArray(pair) || pair.length !== 2) return undefined;
    const [index, choice] = pair as [unknown, unknown];
    if (typeof index !== "number" || !Number.isInteger(index) || index < 0 || !CHOICES.has(choice)) return undefined;
    choices.push([index, choice as ConflictChoice]);
  }
  return { hash: v.hash, choices };
}

/** The choices of `kept` for the text of `hash` with `total` conflicts; none for another text. */
export function choicesFor(kept: KeptChoices | null, hash: string, total: number): ReadonlyMap<number, ConflictChoice> {
  if (kept === null || kept.hash !== hash) return new Map();
  return new Map(kept.choices.filter(([index]) => index < total));
}
