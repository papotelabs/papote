// Fixtures for the New workspace dialog's starter plugins (state/starters.ts, state/starterAdd.ts):
// a plugin's details as `plugin.details` answers them, and the plan `plugin.addPlan` answers for it.

import type { AddPlan } from "@bindings/AddPlan";
import type { PluginDetails } from "@bindings/PluginDetails";
import type { PlannedPlugin } from "@bindings/PlannedPlugin";
import type { RequestView } from "@bindings/RequestView";

const REQUESTS: Record<string, RequestView[]> = {
  files: [
    { item: "files.write:${workspace}", words: "Writes in the workspace", size: "medium", glob: false },
    { item: "program:rg", words: "Runs `rg` as you", size: "large", glob: false, optional: true },
  ],
  git: [
    { item: "files.read:${workspace}", words: "Reads in the workspace", size: "small", glob: false },
    { item: "program:git", words: "Runs `git` as you", size: "large", glob: false },
  ],
  terminal: [{ item: "capability:terminal", words: "Opens terminals as you", size: "large", glob: false }],
};

const NAMES: Record<string, string> = { files: "Files", git: "Git", terminal: "Terminal" };

/** What `plugin.details` answers for `id`, as the three starters ask. */
export function details(id: string, over: Partial<PluginDetails> = {}): PluginDetails {
  const files = id === "files" ? { read: [], write: ["${workspace}"], cache: [] } : id === "git" ? { read: ["${workspace}"], write: [], cache: [] } : { read: [], write: [], cache: [] };
  return {
    id,
    name: NAMES[id] ?? id,
    version: "1.0.0",
    api: 1,
    description: "",
    aboutImages: [],
    screenshots: [],
    keywords: [],
    requires: [],
    requiredBy: [],
    ordering: [],
    permissions: {
      files,
      programs: { always: id === "git" ? ["git"] : [], detect: id === "files" ? ["rg"] : [] },
      network: [],
      embed: [],
      secrets: [],
      host: id === "terminal" ? ["terminal"] : [],
    },
    unusableHere: [],
    programFlags: [],
    hostFlags: [],
    backend: "wasm",
    programChecks: [],
    requests: REQUESTS[id] ?? [],
    tools: [],
    adds: {} as PluginDetails["adds"],
    power: false,
    warnings: [],
    ...over,
  };
}

/** The planned entry adding `d` would answer, unchanged. */
export function planned(d: PluginDetails, over: Partial<PlannedPlugin> = {}): PlannedPlugin {
  return {
    id: d.id,
    name: d.name,
    version: d.version,
    description: d.description,
    permissions: d.permissions,
    unusableHere: [],
    programFlags: d.programFlags,
    hostFlags: d.hostFlags,
    backend: d.backend,
    programChecks: [],
    requests: d.requests ?? [],
    tools: d.tools ?? [],
    power: d.power,
    ...over,
  };
}

export function planOf(...plugins: PlannedPlugin[]): AddPlan {
  return { plugins };
}
