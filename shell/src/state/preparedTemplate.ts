// What the editor knows about a template without rendering it (wiki: Prepared conversations ›
// Template language, Screens › 3): the names it spells out (to list the env variables used and
// count the variables of a row), the secret-looking env names that ask for a confirmation, what the
// Insert menu offers, and the line of an error the core reports. The core renders and checks the
// template; this only reads names, for display.

import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PlaceOption } from "./preparedSettings";

/** The `papote.*` variables (the core's `papote_value`). */
export const PAPOTE_VARIABLES: readonly string[] = ["workspace", "folder", "branch", "date", "time", "selection", "file"];

/** The facts every place gives. */
export const ALWAYS_FACTS: readonly string[] = ["workspace", "plugin"];

/** Each `ns.NAME` of a template, once, in order of first use. */
function namesIn(prompt: string, ns: string): string[] {
  const names: string[] = [];
  for (const m of prompt.matchAll(new RegExp(String.raw`(?<![A-Za-z0-9_.])${ns}\.([A-Za-z_][A-Za-z0-9_]*)`, "g"))) {
    const name = m[1];
    if (name !== undefined && !names.includes(name)) names.push(name);
  }
  return names;
}

/** The env names a template spells out (`env.NAME`). */
export function envNamesOf(prompt: string): string[] {
  return namesIn(prompt, "env");
}

/** The `papote.*` names a template spells out. */
export function papoteNamesOf(prompt: string): string[] {
  return namesIn(prompt, "papote");
}

/** The `fact.*` names a template spells out. */
export function factNamesOf(prompt: string): string[] {
  return namesIn(prompt, "fact");
}

/** What the core said of a template: its line when it knows it, and its message. */
export interface TemplateFault {
  line: number | null;
  message: string;
}

/** What a row of the list counts of a preset: its env names, its `papote.*` names and its inputs. */
export interface VariableCounts {
  env: number;
  papote: number;
  inputs: number;
}

/** The variables of `preset`; a template still in the old `{fact}` syntax names none (it cannot say `env`). */
export function variablesOf(preset: Pick<PreparedPreset, "prompt" | "syntax" | "inputs">): VariableCounts {
  const jinja = preset.syntax === "jinja";
  return {
    env: jinja ? envNamesOf(preset.prompt).length : 0,
    papote: jinja ? papoteNamesOf(preset.prompt).length : 0,
    inputs: preset.inputs.length,
  };
}

/** Whether an env name looks like a secret: it holds TOKEN, KEY, SECRET or PASSWORD, in any case. */
export function isSecretName(name: string): boolean {
  return /TOKEN|KEY|SECRET|PASSWORD/i.test(name);
}

/** The env names of `prompt` that look like secrets and were not there before (`before`): saving asks about them. */
export function newSecretNames(prompt: string, before: string): string[] {
  const had = new Set(envNamesOf(before));
  return envNamesOf(prompt).filter((n) => isSecretName(n) && !had.has(n));
}

/** The line a template error names ("line 2: …" in a message of the core), when it does. */
export function errorLineOf(message: string): number | null {
  const m = /\bline (\d+)\b/i.exec(message);
  return m?.[1] === undefined ? null : Number(m[1]);
}

/** One entry of the Insert menu: what it says and the text it puts in. */
export interface Snippet {
  /** Its key and its words in the strings catalogue. */
  key: string;
  text: string;
  /** Marks a fact some of the chosen places lack. */
  partial?: boolean;
}

/** The Blocks of the Insert menu, as written (the cursor goes after the text). */
export const BLOCKS: readonly Snippet[] = [
  { key: "if", text: "{% if input.name %}\n\n{% endif %}" },
  { key: "ifelse", text: "{% if input.name %}\n\n{% else %}\n\n{% endif %}" },
  { key: "for", text: "{% for item in input.items %}- {{ item }}\n{% endfor %}" },
  { key: "raw", text: "{% raw %}{{ }}{% endraw %}" },
];

/** The common filters; each is put after the cursor. */
export const FILTERS: readonly Snippet[] = [
  { key: "default", text: ' | default("")' },
  { key: "upper", text: " | upper" },
  { key: "lower", text: " | lower" },
  { key: "trim", text: " | trim" },
  { key: "join", text: ' | join(", ")' },
  { key: "length", text: " | length" },
];

/** The Papote variables as snippets. */
export function papoteSnippets(): Snippet[] {
  return PAPOTE_VARIABLES.map((name) => ({ key: name, text: `{{ papote.${name} }}` }));
}

/**
 * The facts of the chosen places as snippets: those every place with known facts gives first,
 * then the others, marked `partial`. A place whose facts Papote cannot list is left out of the count.
 */
export function factSnippets(places: readonly PlaceOption[]): Snippet[] {
  const known = places.filter((p) => p.facts !== null);
  const all = new Set<string>(ALWAYS_FACTS);
  for (const p of known) for (const f of p.facts ?? []) all.add(f);
  return [...all].map((name) => ({
    key: name,
    text: `{{ fact.${name} }}`,
    partial: !ALWAYS_FACTS.includes(name) && known.some((p) => !(p.facts ?? []).includes(name)),
  })).sort((a, b) => Number(a.partial) - Number(b.partial));
}
