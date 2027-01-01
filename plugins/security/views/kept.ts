// What the Security tab keeps of the person's work past a tab switch, a reload or a restart
// (`keptState()` of @papote/plugin/view, whose header is the manual): "Show marked safe", which
// notes are folded and "Show more", and the Mark safe dialog left open with its reason and its
// "whole folder" choice. What is shown (the scanner row, the section) is the address's.
//
// Nothing kept here holds a secret's value, nor could: a finding is named by its id alone, and a
// restored Mark safe dialog only reopens, with what was typed; nothing is marked safe until the
// person presses Confirm. TruffleHog's consent is never kept.

import { keptState } from "@papote/plugin/view";

/** The Mark safe dialog left open: on which finding, what was typed, whether the whole folder. */
export interface MarkDraft {
  finding: string;
  reason: string;
  wholeFolder: boolean;
}

/** The longest reason, and finding id, kept. */
const MAX_TEXT = 4000;

const text = (v: unknown): v is string => typeof v === "string" && v.length <= MAX_TEXT;

/** A kept dialog, checked: undefined for anything else. */
export function readMark(v: unknown): MarkDraft | undefined {
  const o = typeof v === "object" && v !== null ? (v as Record<string, unknown>) : null;
  if (!o || !text(o.finding) || o.finding === "" || !text(o.reason) || typeof o.wholeFolder !== "boolean") return undefined;
  return { finding: o.finding, reason: o.reason, wholeFolder: o.wholeFolder };
}

const bool = (v: unknown): boolean | undefined => (typeof v === "boolean" ? v : undefined);
const kept = keptState();

/** The findings marked safe listed too. */
export const keptShowSafe = kept.field("findings.showSafe", false, bool);
/** "Show more" of the notes no scanner took. */
export const keptAllNotes = kept.field("notes.all", false, bool);
/** A scanner's notes folded or unfolded by the person, by `<row>:<scanner>`. */
export const keptNotes = kept.map("notes.open", bool, { max: 100 });
/** The Mark safe dialog left open: a draft, gone once marked or cancelled. */
export const keptMark = kept.field<MarkDraft | null>("mark.draft", null, readMark, { typed: true });
