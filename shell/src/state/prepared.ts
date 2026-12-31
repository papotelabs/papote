// What the shell still knows of a prepared conversation's prompt (wiki: Prepared conversations ›
// Template language): its size limit and the facts of a place as the wire carries them. The
// template itself is rendered by the Rust core (`prepared.render`), never by the shell.

/** The most characters of a template (`MAX_PROMPT_CHARS` of `crates/papote-core/src/plugin/prepared.rs`). */
export const MAX_PROMPT_CHARS = 10_000;

/** A place's facts: its `context`, as the menu or the wand gives it. */
export type Facts = Readonly<Record<string, unknown>>;

/** A fact as the wire carries it; undefined when it is absent (null counts as absent). */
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

/** The facts the core gets (`prepared.render`'s `facts`): each present one as text, from `facts`' own keys only. */
export function wireFacts(facts: Facts): Record<string, string> {
  // `fromEntries`, not an assignment: a fact named `__proto__` becomes an own property, not the prototype.
  const entries: [string, string][] = [];
  for (const key of Object.keys(facts)) {
    const text = factText(facts[key]);
    if (text !== undefined) entries.push([key, text]);
  }
  return Object.fromEntries(entries);
}
