// What a finished tool call's row shows (ui/dock/ToolStep.tsx): its input and result as text, each
// cut to a readable length with the rest one press away, a failure's reason in one line, whether
// the card it raised was declined, and a `papote.confirm` the approval level let through without a
// card. Pure, so the rules are tested without a page.

import type { Card } from "@bindings/Card";
import type { ToolResult } from "./command";
import { toolName } from "./format";

/** Most characters, and lines, an input or a result shows before "Show all". */
export const CAP_CHARS = 2000;
export const CAP_LINES = 40;
/** Most characters of a failure's reason on the row. */
export const REASON_CHARS = 120;

/** A text cut for showing: its head, and whether anything was left out. */
export interface Capped {
  head: string;
  cut: boolean;
  /** The whole text's length, in characters. */
  total: number;
}

/** `text` cut at `chars` characters or its `lines`th line break, whichever comes first, never inside a surrogate pair. */
export function capText(text: string, chars = CAP_CHARS, lines = CAP_LINES): Capped {
  let end = Math.min(text.length, chars);
  let breaks = 0;
  for (let i = 0; i < end; i++) {
    if (text.charCodeAt(i) === 10 && ++breaks === lines) {
      end = i;
      break;
    }
  }
  const last = text.charCodeAt(end - 1);
  if (end < text.length && last >= 0xd800 && last <= 0xdbff) end--;
  return { head: text.slice(0, end), cut: end < text.length, total: text.length };
}

/**
 * A call's input as text: a string as it is, anything else as indented JSON; nothing (or `{}`) as "",
 * and so is a value JSON cannot write (none comes off the wire, which is JSON).
 */
export function inputText(input: unknown): string {
  if (input === undefined || input === null) return "";
  if (typeof input === "string") return input;
  if (typeof input === "object" && !Array.isArray(input) && Object.keys(input).length === 0) return "";
  try {
    const text: unknown = JSON.stringify(input, null, 2);
    return typeof text === "string" ? text : "";
  } catch {
    return "";
  }
}

/** A failed call's reason in one line: its result's first line that holds words, cut; null on a success or a blank failure. */
export function failureReason(result: ToolResult | undefined): string | null {
  if (result?.isError !== true) return null;
  const line = result.content.split("\n").map((l) => l.trim()).find((l) => l !== "");
  if (line === undefined) return null;
  return line.length > REASON_CHARS ? `${line.slice(0, REASON_CHARS - 1).trimEnd()}…` : line;
}

/**
 * The action of a `papote.confirm` the conversation's approval level let through without asking
 * (its result "Confirmed. (Not asked: …)"), from the call's input; null for any other call.
 */
export function wentAheadAction(tool: string, input: unknown, result: ToolResult | undefined): string | null {
  if (toolName(tool) !== "papote.confirm" || result === undefined || result.isError) return null;
  if (!result.content.startsWith("Confirmed. (Not asked")) return null;
  const action: unknown = typeof input === "object" && input !== null && "action" in input ? input.action : undefined;
  return typeof action === "string" && action.trim() !== "" ? action.trim() : null;
}

/** Whether a card's outcome says it was declined (`decision: "declined"`). */
function declinedOutcome(outcome: Card["outcome"]): boolean {
  if (typeof outcome !== "object" || outcome === null || !("decision" in outcome)) return false;
  const decision: unknown = outcome.decision;
  return decision === "declined";
}

/**
 * The tool calls whose card the person declined: one neutral state for every kind of card that
 * asks, neither done nor failed. A notification card is left out: it asks nothing, and the one of
 * `papote.call_agent` turns `declined` when the conversation it prepared is rejected later.
 */
export function declinedCalls(cards: Iterable<Card | null | undefined>): Set<string> {
  const out = new Set<string>();
  for (const c of cards) {
    if (c === null || c === undefined || c.toolCallId === null || c.kind === "notification") continue;
    if (c.status === "declined" || declinedOutcome(c.outcome)) out.add(c.toolCallId);
  }
  return out;
}
