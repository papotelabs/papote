// What the shell does to a prepared conversation's text itself (wiki: Prepared conversations): the
// facts of the place it was started at, as text cut to their limits before they go to the core,
// which renders the template (the shell expands nothing); the rendered prompt cut at its limit
// for the composer; which facts a preset's template names that a place lacks (from its `uses`).
// Pure: no store, no socket.

import type { Conversation } from "@bindings/Conversation";
import { prt } from "./preparedStrings";

/** A fact other than the selection is cut past this many characters, with `…`. */
export const MAX_FACT_CHARS = 2_000;
/** The `selection` fact is cut past this many, with a final line saying how much was left out. */
export const MAX_SELECTION_CHARS = 4_000;
/** The whole prompt put in the composer, the line saying it was cut included. */
export const MAX_PROMPT_CHARS = 10_000;

/** A place's facts: its `context`. */
export type Facts = Readonly<Record<string, unknown>>;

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

/** The fact `name`, from `facts`' own keys only: `__proto__` or `constructor` is absent, not Object's. */
function factOf(facts: Facts, name: string): unknown {
  return Object.hasOwn(facts, name) ? facts[name] : undefined;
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

/**
 * The facts a start sends the core (`prepared.render`'s `facts`): each own key of `context` the
 * prompt can print, as text, cut to its limit; `workspace` and `plugin` are the core's to add.
 */
export function factsToSend(context: Facts): Record<string, string> {
  const out: Record<string, string> = {};
  for (const name of Object.keys(context)) {
    const text = factText(context[name]);
    // Defined, not assigned: a fact named `__proto__` is a fact, not the object's prototype.
    if (text !== undefined) Object.defineProperty(out, name, { value: cutFact(name, text), enumerable: true, writable: true, configurable: true });
  }
  return out;
}

/** The facts `uses` names that `context` lacks; `workspace` and `plugin` are always given. */
export function factsLacking(uses: readonly string[], context: Facts): string[] {
  return uses.filter((name) => name !== "workspace" && name !== "plugin" && factText(factOf(context, name)) === undefined);
}

/** The title of the preset a conversation was started from, as it was then; undefined for any other. */
export function presetTitleOf(conversation: Pick<Conversation, "presetTitle">): string | undefined {
  const title = conversation.presetTitle;
  return title === undefined || title.trim() === "" ? undefined : title;
}
