// What Fix asks of an agent, as pure functions: which agent a finding goes to, the conversation's
// title and its task, which holds the whole finding. No drawing, no calls.

import { ASK_TITLE_MAX, PROPOSE_TASK_MAX, type StartConversation } from "@papote/plugin/view";
import type { Finding } from "../shared/types.ts";

export const ASSISTANT = "assistant";
export const RUST_AGENT = "rust.debugger";
export const TYPESCRIPT_AGENT = "typescript.debugger";

const TITLE_PREFIX = "Fix: ";
const RUST = new Set(["rs"]);
const TYPESCRIPT = new Set(["ts", "tsx", "js", "mjs", "cjs"]);
/** The longest log text a task holds before it is cut to fit. */
const LOG_MAX = 4000;
const SEPARATORS = /[\s"'`()<>[\]{},;=|]+/;
const CODE_FILE = /^[\w.@\\/:-]*\.(?:rs|tsx?|js|mjs|cjs)$/i;
/** A token longer than this is no path. */
const TOKEN_MAX = 300;

const isDigit = (c: string): boolean => c >= "0" && c <= "9";

/**
 * `token` without the `:line:col` it ends with, then without its last full stops and colons: what
 * `.replace(/(?::\d+)+$/, "").replace(/[.:]+$/, "")` gives, read from the end in linear time.
 */
export function withoutPosition(token: string): string {
  let end = token.length;
  for (;;) {
    let start = end;
    while (start > 0 && isDigit(token.charAt(start - 1))) start--;
    if (start === end || start === 0 || token.charAt(start - 1) !== ":") break;
    end = start - 1;
  }
  while (end > 0 && (token.charAt(end - 1) === "." || token.charAt(end - 1) === ":")) end--;
  return token.slice(0, end);
}

/** The paths of source files in `text`: its tokens that end in a code extension, once a `:line:col` or a full stop is cut off. */
function codePaths(text: string): string[] {
  const found = new Set<string>();
  for (const token of text.split(SEPARATORS)) {
    if (token.length > TOKEN_MAX) continue;
    const path = withoutPosition(token);
    if (CODE_FILE.test(path)) found.add(path);
  }
  return [...found];
}

const extensionOf = (path: string): string => {
  const name = path.split(/[\\/]/).pop() ?? "";
  const dot = name.lastIndexOf(".");
  return dot < 0 ? "" : name.slice(dot + 1).toLowerCase();
};

/** The text of a finding's actual, steps and evidence, where paths of source files may be named. */
function proseOf(f: Finding): string {
  return [f.actual, ...f.steps, ...f.evidence.flatMap((e) => [e.caption ?? "", e.text ?? ""])].join("\n");
}

/** The source files a finding names: its `files`, else the paths of code found in its text. */
export function filesOf(f: Finding): string[] {
  if (f.files && f.files.length > 0) return f.files;
  return codePaths(proseOf(f));
}

/**
 * The agent a finding goes to: a bug in only `.rs` files to `rust.debugger`, in only
 * `.ts/.tsx/.js/.mjs/.cjs` files to `typescript.debugger`; every other finding, and a bug whose files
 * are none or mixed, to the Assistant.
 */
export function fixAgent(f: Finding): string {
  if (f.kind !== "bug") return ASSISTANT;
  const extensions = filesOf(f).map(extensionOf);
  if (extensions.length === 0) return ASSISTANT;
  if (extensions.every((e) => RUST.has(e))) return RUST_AGENT;
  if (extensions.every((e) => TYPESCRIPT.has(e))) return TYPESCRIPT_AGENT;
  return ASSISTANT;
}

/** "Fix: <title>", one line, within the toolkit's title limit. */
export function fixTitle(f: Finding): string {
  const oneLine = f.title.replace(/\s+/g, " ").trim();
  const room = ASK_TITLE_MAX - TITLE_PREFIX.length;
  return `${TITLE_PREFIX}${oneLine.length > room ? `${oneLine.slice(0, room - 1).trimEnd()}…` : oneLine}`;
}

const KIND_ASK: Record<Finding["kind"], string> = {
  bug: "This is a bug: find its cause in the code and fix it.",
  spec: "This is a difference from the spec: decide whether the code or the spec is wrong, and fix that one.",
  ui: "This is a problem with how a screen looks or feels: for the design part, call the mockups.designer agent, and any ux agent this workspace has, then fix the screen.",
};

function section(title: string, lines: readonly string[]): string[] {
  return lines.length === 0 ? [] : ["", `${title}:`, ...lines];
}

function build(f: Finding, logMax: number): string {
  const evidence = f.evidence.flatMap((e) => {
    const head = `- ${e.kind}${e.caption ? ` (${e.caption})` : ""}${e.path ? `: ${e.path}` : ""}`;
    const text = e.kind === "log" && e.text && logMax > 0 ? e.text.slice(0, logMax) : "";
    return text === "" ? [head] : [head, ...text.split("\n").map((line) => `    ${line}`)];
  });
  const files = filesOf(f);
  return [
    `Fix this QA finding (${f.id}).`,
    KIND_ASK[f.kind],
    "",
    `Title: ${f.title}`,
    `Kind: ${f.kind}`,
    `Severity: ${f.severity}`,
    `Expected: ${f.expected}`,
    `Actual: ${f.actual}`,
    ...(f.specPage ? [`Spec page: ${f.specPage}`] : []),
    ...section("Steps to reproduce", f.steps.map((step, i) => `${i + 1}. ${step}`)),
    ...section("Files", files.map((file) => `- ${file}`)),
    ...section("Evidence (paths relative to .papote/qa/)", evidence),
    "",
    "Make the smallest fix that solves it, with a test that fails before the fix and passes after it. Then report briefly what you changed and how you checked it. Do not commit unless you are asked to.",
    `Finding id: ${f.id}`,
  ].join("\n");
}

/** The task of a fix conversation: the whole finding and what is asked of the agent, at most the toolkit's task limit. */
export function fixTask(f: Finding): string {
  for (const logMax of [LOG_MAX, 1000, 0]) {
    const task = build(f, logMax);
    if (task.length <= PROPOSE_TASK_MAX) return task;
  }
  return build(f, 0).slice(0, PROPOSE_TASK_MAX);
}

/** The conversation Fix starts for a finding. */
export function fixRequest(f: Finding, agent = fixAgent(f)): StartConversation {
  return { agent, task: fixTask(f), title: fixTitle(f) };
}
