// A command result of `papote.run_trimmed` as the conversation shows it (wiki: Core tools and
// cards › As built: `papote.run_trimmed`): the command line, its real exit code, whether the text
// the model got was compacted (the result's first line says so), and paging through the full
// output with `conversation.output`. Pure, so the rules are tested without a page.

import type { Block } from "@bindings/Block";
import type { OutputPage } from "@bindings/OutputPage";

export type ToolResult = Extract<Block, { type: "toolResult" }>;

/** Most lines `conversation.output` gives at once. */
export const OUTPUT_PAGE_LINES = 5000;

/** What the first line of the result says about the text the model got. */
export interface Compaction {
  kind: "compacted" | "not-compacted" | "timed-out" | "unknown";
  /** The line without its brackets, for a tooltip; empty when the result has no such line. */
  detail: string;
}

const MARKS: readonly [string, Compaction["kind"]][] = [
  ["[compacted:", "compacted"],
  ["[not compacted:", "not-compacted"],
  ["[timed out", "timed-out"],
];

/** Reads the result's first line: `[compacted: …]`, `[not compacted: …]` or `[timed out …]`. */
export function compactionOf(content: string): Compaction {
  const first = content.split("\n", 1)[0]?.trim() ?? "";
  for (const [mark, kind] of MARKS) {
    if (first.startsWith(mark) && first.endsWith("]")) return { kind, detail: first.slice(1, -1) };
  }
  return { kind: "unknown", detail: "" };
}

/** The words of the compaction chip. */
export const COMPACTION_WORDS: Record<Compaction["kind"], string> = {
  compacted: "compacted",
  "not-compacted": "not compacted",
  "timed-out": "timed out",
  unknown: "",
};

/** One argument as a shell would need it to read the same: quoted when empty or holding a space or a quote. */
function quoted(arg: string): string {
  if (arg !== "" && !/[\s"'\\]/.test(arg)) return arg;
  const escaped = arg.replaceAll(/["\\]/g, String.raw`\$&`);
  return `"${escaped}"`;
}

/** The program and its arguments as one line, for reading (they were passed verbatim, never through a shell). */
export function commandLine(argv: readonly string[]): string {
  return argv.map(quoted).join(" ");
}

/** The exit code in words and its tone: 0 passes, anything else fails, none is a timeout. */
export function exitOf(exitCode: number | null): { text: string; tone: "ok" | "bad" | "none" } {
  if (exitCode === null) return { text: "no exit code", tone: "none" };
  return { text: `exit ${exitCode}`, tone: exitCode === 0 ? "ok" : "bad" };
}

/** A range of lines to ask for, 1-based and inclusive. */
export interface LineRange {
  from: number;
  to: number;
}

/** The pages before and after the one shown, or null at either end. */
export function neighbours(page: Pick<OutputPage, "from" | "to" | "totalLines">): { prev: LineRange | null; next: LineRange | null } {
  const prev = page.from > 1 ? { from: Math.max(1, page.from - OUTPUT_PAGE_LINES), to: page.from - 1 } : null;
  const next = page.to < page.totalLines ? { from: page.to + 1, to: Math.min(page.totalLines, page.to + OUTPUT_PAGE_LINES) } : null;
  return { prev, next };
}

/** "Lines 1–5,000 of 12,345", or "No output". */
export function pageWords(page: Pick<OutputPage, "from" | "to" | "totalLines">): string {
  if (page.totalLines === 0 || page.to < page.from) return "No output";
  const n = new Intl.NumberFormat();
  return `Lines ${n.format(page.from)}–${n.format(page.to)} of ${n.format(page.totalLines)}`;
}

/** The results of a conversation's tool messages, by the call they answer. */
export function resultsByCall(messages: Iterable<{ role: string; blocks: readonly Block[] }>): Map<string, ToolResult> {
  const out = new Map<string, ToolResult>();
  for (const m of messages) {
    if (m.role !== "tool") continue;
    for (const b of m.blocks) if (b.type === "toolResult") out.set(b.toolCallId, b);
  }
  return out;
}
