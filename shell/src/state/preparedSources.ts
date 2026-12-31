// Where the words of a rendered message come from, as far as the core's answer lets the Start
// dialog say (wiki: Prepared conversations › Screens › 2): the core answers the text and the names
// it used, so a value is marked where the shell knows it (an input, a one-off env value, a fact or
// a `papote.*` value the core named) and found in the text. A value of the machine's own
// environment is never sent to the shell: it stays unmarked. Pure.

import type { PresetInput } from "@bindings/PresetInput";
import { listFromText, type InputValues } from "./preparedInputs";

/** Whose value it is: the machine's environment, Papote or the place, the person's input. */
export type SourceKind = "env" | "papote" | "input";

/** A value to find in the text, and whose it is. */
export interface Mark {
  value: string;
  kind: SourceKind;
}

/** A stretch of the text: unmarked (`kind` null) or one value. */
export interface Segment {
  text: string;
  kind: SourceKind | null;
}

/** The shortest value worth marking: a single character would colour every one of its letters. */
const MIN_MARKED = 2;

/** `text` cut into segments, each value of `marks` found in it marked, the longest first, never overlapping. */
export function markSources(text: string, marks: readonly Mark[]): Segment[] {
  const usable = marks.filter((m) => m.value.length >= MIN_MARKED).sort((a, b) => b.value.length - a.value.length);
  const segments: Segment[] = [];
  let plain = "";
  const flush = () => {
    if (plain !== "") segments.push({ text: plain, kind: null });
    plain = "";
  };
  let at = 0;
  while (at < text.length) {
    const hit = usable.find((m) => text.startsWith(m.value, at));
    if (hit === undefined) {
      plain += text.charAt(at);
      at += 1;
      continue;
    }
    flush();
    segments.push({ text: hit.value, kind: hit.kind });
    at += hit.value.length;
  }
  flush();
  return segments;
}

/** The marks the dialog knows: the inputs' values, the one-off env values, the place's facts and the `papote.*` values the core named. */
export function marksOf(args: {
  inputs: readonly PresetInput[];
  values: InputValues;
  oneOff: Readonly<Record<string, string>>;
  facts: Readonly<Record<string, string>>;
  papote: Readonly<Record<string, string>>;
}): Mark[] {
  const marks: Mark[] = [];
  for (const input of args.inputs) {
    const value = args.values[input.name];
    if (typeof value !== "string") continue;
    if (input.type === "list") for (const item of listFromText(value)) marks.push({ value: item, kind: "input" });
    else marks.push({ value: value.trim(), kind: "input" });
  }
  for (const value of Object.values(args.oneOff)) marks.push({ value, kind: "env" });
  for (const value of Object.values(args.facts)) marks.push({ value, kind: "papote" });
  for (const value of Object.values(args.papote)) marks.push({ value, kind: "papote" });
  return marks;
}

/** One env name of the dialog: set on the machine, given for this start only, or missing. */
export interface EnvRow {
  name: string;
  state: "set" | "oneoff" | "missing";
}

/** The rows of the names seen so far: `machine` says which the last render found set. */
export function envRows(known: readonly string[], machine: ReadonlyMap<string, boolean>, oneOff: Readonly<Record<string, string>>): EnvRow[] {
  return known.map((name) => {
    if (machine.get(name) === true) return { name, state: "set" };
    return { name, state: (oneOff[name] ?? "") !== "" ? "oneoff" : "missing" };
  });
}
