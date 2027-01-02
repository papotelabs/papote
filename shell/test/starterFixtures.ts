// Fixtures for the New workspace dialog's starter plugins (state/starters.ts, state/starterAdd.ts):
// a plugin's details as `plugin.details` answers them, and the plan `plugin.addPlan` answers for it.

import type { AddPlan } from "@bindings/AddPlan";
import type { PluginDetails } from "@bindings/PluginDetails";
import type { PlannedPlugin } from "@bindings/PlannedPlugin";
import type { RequestView } from "@bindings/RequestView";

const REQUESTS: Record<string, RequestView[]> = {
  dashboard: [
    { item: "files.write:${workspace}/.papote/dashboard", words: "Writes in the workspace's .papote/dashboard", size: "medium", glob: false },
    { item: "capability:automation", words: "Runs agents on their own, on a schedule, paid from your providers", size: "large", glob: false },
    { item: "capability:conversations.read", words: "Sees this workspace's conversations, never what is said in them", size: "small", glob: false },
  ],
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

const NAMES: Record<string, string> = { dashboard: "Dashboard", files: "Files", git: "Git", terminal: "Terminal" };

/** Each starter's file roots, as its manifest asks. */
const ROOTS: Record<string, PluginDetails["permissions"]["files"]> = {
  dashboard: { read: [], write: ["${workspace}/.papote/dashboard"], cache: [] },
  files: { read: [], write: ["${workspace}"], cache: [] },
  git: { read: ["${workspace}"], write: [], cache: [] },
};

/** Each starter's host capabilities, as its manifest asks. */
const HOST: Record<string, PluginDetails["permissions"]["host"]> = { dashboard: ["automation", "conversations.read"], terminal: ["terminal"] };

/** The starters, in the order the dialog shows them. */
export const STARTER_IDS = ["dashboard", "files", "git", "terminal"];

/** What `plugin.details` answers for `id`, as the four starters ask. */
export function details(id: string, over: Partial<PluginDetails> = {}): PluginDetails {
  const files = ROOTS[id] ?? { read: [], write: [], cache: [] };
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
      host: HOST[id] ?? [],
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
