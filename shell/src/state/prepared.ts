// A prepared conversation's prompt, expanded from the facts of the place it was started at
// (wiki: Prepared conversations › Placeholders). Pure: no store, no socket.
//
// The grammar is the Rust reader's (`crates/papote-core/src/plugin/prepared.rs`): `{name}` with a
// name of lowercase letters, digits, `-` and `_`; `{{` and `}}` write a literal brace. The template
// is expanded once, left to right: a fact holding braces is printed as is.

import { prt } from "./preparedStrings";

/** A fact other than the selection is cut past this many characters, with `…`. */
export const MAX_FACT_CHARS = 2_000;
/** The `selection` fact is cut past this many, with a final line saying how much was left out. */
export const MAX_SELECTION_CHARS = 4_000;
/** The whole expanded prompt, the line saying it was cut included. */
export const MAX_PROMPT_CHARS = 10_000;

/** A place's facts: its `context`, plus `workspace` and `plugin`, which the shell always adds. */
export type Facts = Readonly<Record<string, unknown>>;

/** One piece of a template: text as written (braces unescaped), or a placeholder's name. */
type Part = { text: string } | { fact: string };

const NAME = /^[a-z0-9_-]+$/;

/** The template's parts, or null when a brace is malformed (the reader refuses those). */
function parse(template: string): Part[] | null {
  const parts: Part[] = [];
  let text = "";
  let i = 0;
  while (i < template.length) {
    const c = template.charAt(i);
    if (c !== "{" && c !== "}") {
      text += c;
      i += 1;
      continue;
    }
    if (template.charAt(i + 1) === c) {
      text += c;
      i += 2;
      continue;
    }
    if (c === "}") return null;
    const end = template.indexOf("}", i + 1);
    const name = end < 0 ? "" : template.slice(i + 1, end);
    if (!NAME.test(name)) return null;
    if (text !== "") parts.push({ text });
    text = "";
    parts.push({ fact: name });
    i = end + 1;
  }
  if (text !== "") parts.push({ text });
  return parts;
}

/** The names the template uses, each once, in order of first use; null when it is malformed. */
export function placeholdersOf(template: string): string[] | null {
  const parts = parse(template);
  if (parts === null) return null;
  const names: string[] = [];
  for (const part of parts) if ("fact" in part && !names.includes(part.fact)) names.push(part.fact);
  return names;
}

/** A fact as the prompt prints it; undefined when it is absent (null counts as absent). */
export function factText(value: unknown): string | undefined {
  switch (typeof value) {
    case "string":
      return value;
    case "number":
    case "boolean":
    case "bigint":
      return String(value);
    case "undefined":
      return undefined;
    default:
      return value === null ? undefined : JSON.stringify(value);
  }
}

/** The fact `name`, from `facts`' own keys only: `{__proto__}` or `{constructor}` is absent, not Object's. */
function factOf(facts: Facts, name: string): unknown {
  return Object.hasOwn(facts, name) ? facts[name] : undefined;
}

/** The names the template uses that `facts` lacks: the menu greys the item with "needs `name`". */
export function missingFacts(template: string, facts: Facts): string[] {
  return (placeholdersOf(template) ?? []).filter((name) => factText(factOf(facts, name)) === undefined);
}

/** Counted in code points, as the Rust side counts `chars`, so a cut never splits a pair. */
function codePoints(text: string): string[] {
  return Array.from(text);
}

/** The line closing a cut text: how many characters were left out. */
export function cutLine(more: number): string {
  return prt("cut", { count: more });
}

/** A fact's text within its limit: the selection with a final cut line, any other with `…`. */
export function cutFact(name: string, text: string): string {
  const points = codePoints(text);
  if (name === "selection") {
    if (points.length <= MAX_SELECTION_CHARS) return text;
    return `${points.slice(0, MAX_SELECTION_CHARS).join("")}\n${cutLine(points.length - MAX_SELECTION_CHARS)}`;
  }
  if (points.length <= MAX_FACT_CHARS) return text;
  return `${points.slice(0, MAX_FACT_CHARS).join("")}…`;
}

/** The prompt within MAX_PROMPT_CHARS; past it, cut with a final line that fits inside the limit. */
export function cutPrompt(prompt: string): { prompt: string; cut: boolean } {
  const points = codePoints(prompt);
  if (points.length <= MAX_PROMPT_CHARS) return { prompt, cut: false };
  // The line's own length depends on the count it prints: size it for the largest count first.
  const room = MAX_PROMPT_CHARS - `\n\n${cutLine(points.length)}`.length;
  return { prompt: `${points.slice(0, room).join("")}\n\n${cutLine(points.length - room)}`, cut: true };
}

export type Expansion =
  | { ok: true; prompt: string; cut: boolean }
  /** `missing`: the facts the template names that the place did not give. */
  | { ok: false; reason: "missing"; missing: string[] }
  /** A brace the reader should have refused: nothing is started. */
  | { ok: false; reason: "malformed" };

/**
 * The template with each `{name}` replaced by its fact, cut to the limits. A missing fact stops
 * it whole: a partial prompt is never started.
 */
export function expandPrompt(template: string, facts: Facts): Expansion {
  const parts = parse(template);
  if (parts === null) return { ok: false, reason: "malformed" };
  const missing = missingFacts(template, facts);
  if (missing.length > 0) return { ok: false, reason: "missing", missing };
  const text = parts
    .map((part) => ("fact" in part ? cutFact(part.fact, factText(factOf(facts, part.fact)) ?? "") : part.text))
    .join("");
  return { ok: true, ...cutPrompt(text) };
}
