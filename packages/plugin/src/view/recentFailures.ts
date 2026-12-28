// The backend calls that just failed in this view, so a failure toast told without a `cause`
// (`fail(text)`, `toast(text, { tone: "danger" })`) still carries the backend's words, and the shell
// offers Investigate, with no change in the plugin. Only what plainly goes with the toast: a recent
// call whose message the toast's text holds, else the latest one within a second. Never one the
// person declined or a view closed, and never an old, unrelated one.

import { isDeclined } from "../viewAsks.js";

/** Failed calls kept at most, newest last. */
export const RECENT_FAILURES_MAX = 5;
/** A failure this recent goes with the next failure toast, whatever its text. */
export const RECENT_FAILURE_MS = 1000;
/** A failure whose message the toast's text holds goes with it for this long. */
export const QUOTED_FAILURE_MS = 30_000;
/** A message shorter than this is too common a word to be recognised in a toast's text. */
const QUOTED_MIN = 8;

/** Codes of a call the person or the view ended, not a failure: `declined` (a card's Cancel), `disposed` (the view closed), `cancelled`. */
const NOT_FAILURES = new Set(["disposed", "cancelled"]);

export interface RecentFailures {
  /** A backend call rejected with `error`: kept, unless it is a decline or a cancel, or says nothing. */
  note(error: unknown): void;
  /** The cause for a failure toast reading `text`: the message of the call it tells of; undefined when none plainly goes with it. */
  causeFor(text: string): string | undefined;
}

interface Failure {
  message: string;
  at: number;
}

export function createRecentFailures(now: () => number = () => Date.now()): RecentFailures {
  const kept: Failure[] = [];
  return {
    note(error) {
      if (isDeclined(error) || NOT_FAILURES.has(codeOf(error))) return;
      const message = messageOf(error);
      if (message === "") return;
      kept.push({ message, at: now() });
      if (kept.length > RECENT_FAILURES_MAX) kept.shift();
    },
    causeFor(text) {
      const t = now();
      for (let i = kept.length - 1; i >= 0; i--) {
        const f = kept[i];
        if (f !== undefined && f.message.length >= QUOTED_MIN && t - f.at <= QUOTED_FAILURE_MS && text.includes(f.message)) return f.message;
      }
      const latest = kept.at(-1);
      return latest !== undefined && t - latest.at <= RECENT_FAILURE_MS ? latest.message : undefined;
    },
  };
}

function codeOf(error: unknown): string {
  const code = typeof error === "object" && error !== null ? (error as { code?: unknown }).code : undefined;
  return typeof code === "string" ? code : "";
}

function messageOf(error: unknown): string {
  const message = error instanceof Error ? error.message : typeof error === "object" && error !== null ? (error as { message?: unknown }).message : error;
  return typeof message === "string" ? message.trim() : "";
}
