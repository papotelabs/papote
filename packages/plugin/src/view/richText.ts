// A translated sentence that holds elements (a link, a command, a badge): the sentence stays one
// string with named placeholders, `"Run {command} in a terminal, then press Detect in {providers}."`,
// so a translator can move the placeholders, and `richText` cuts it into `el` children.

import type { Child } from "./viewTypes.js";

/** What a placeholder becomes: text, a node, or a function making one (called at each use). */
export type RichPart = Child | (() => Child);

const PLACEHOLDER = /\{(\w+)\}/g;

/** Marks the node placeholder `name` as placed; a second use throws, a node has one place in the tree. */
function claimNode(used: Set<string>, name: string): void {
  if (used.has(name)) throw new TypeError(`richText: {${name}} is used twice and its node can be placed once; pass a function that makes one`);
  used.add(name);
}

/**
 * Cuts `text` at its `{name}` placeholders and answers `el` children in order: each placeholder
 * is `parts[name]`. A string or number part joins the text around it (so `richText` can fill
 * values and nodes in one pass, and a value that holds `{…}` is never read again); a function is
 * called at each use, so one placeholder may appear twice; a node may be used once only (a node
 * has one place in the tree): a second use throws a `TypeError`, give a function instead. A
 * placeholder missing from `parts` stays as written, `{name}`, as a catalogue's `t()` leaves it.
 * Empty text is dropped.
 *
 *   el("ui-text", {}, richText("Run {command}, then press Detect.", {
 *     command: el("ui-code", {}, ["claude auth login"]),
 *   }))
 */
export function richText(text: string, parts: Readonly<Record<string, RichPart>>): Child[] {
  const out: Child[] = [];
  const used = new Set<string>();
  let pending = "";
  let at = 0;
  for (const match of text.matchAll(PLACEHOLDER)) {
    const [whole, name = ""] = match;
    pending += text.slice(at, match.index);
    at = match.index + whole.length;
    const part = Object.hasOwn(parts, name) ? parts[name] : undefined;
    if (part === undefined) {
      pending += whole;
      continue;
    }
    const child = typeof part === "function" ? part() : part;
    if (typeof child === "string" || typeof child === "number") {
      pending += String(child);
      continue;
    }
    if (typeof part !== "function") claimNode(used, name);
    if (pending) out.push(pending);
    pending = "";
    out.push(child);
  }
  pending += text.slice(at);
  if (pending) out.push(pending);
  return out;
}
