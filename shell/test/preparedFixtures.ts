// The one builder of `PreparedPreset` fixtures for the shell's tests: every field the wire sends,
// with values that make a plain preset (one place, no inputs, opens in the composer), so a test
// names only what it is about. `id` is `<plugin>.<entry>` (`files.explain`, `own.1`).

import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PresetInput } from "@bindings/PresetInput";
import type { TemplateUses } from "@bindings/TemplateUses";

/** A preset as `prepared.list` answers it. */
export type PresetFixture = PreparedPreset;

/** What a template spells out: none, unless given. */
export function usesFixture(over: Partial<TemplateUses> = {}): TemplateUses {
  return { env: [], papote: [], fact: [], input: [], ...over };
}

/**
 * A preset `id` with the fields of `over`. `place` and `places` follow each other: one given sets
 * the other (`place` is the first of `places`); neither: `files.tree-row`. `title` is the id's
 * entry; the prompt names `fact.path`, as `uses` says, unless `over` sets them.
 */
export function presetFixture(id: string, over: Partial<PresetFixture> = {}): PresetFixture {
  const dot = id.indexOf(".");
  const plugin = dot < 0 ? "own" : id.slice(0, dot);
  const entry = dot < 0 ? id : id.slice(dot + 1);
  const places = over.places ?? [over.place ?? "files.tree-row"];
  const inputs: PresetInput[] = over.inputs ?? [];
  return {
    id,
    plugin,
    title: entry,
    prompt: "Look at {{ fact.path }}",
    syntax: "jinja",
    needsDialog: inputs.length > 0,
    needs: [],
    priority: 0,
    hidden: false,
    edited: false,
    missing: [],
    ...over,
    uses: over.uses ?? usesFixture({ fact: ["path"], input: inputs.map((i) => i.name) }),
    inputs,
    places,
    place: over.place ?? places[0] ?? "files.tree-row",
  };
}
