// Which power plugins change Papote's own interface now, and how (wiki: Plugin sandbox › Changing the interface): the
// plugins added to the current workspace whose grant records `power`, that have not failed and
// whose `ui` reached the shell, in plugin id order; none outside a workspace and none in safe
// mode. For one target the first plugin wins, and the others are listed as conflicts for the
// console. Pure, so the rules are tested without a page; state/takeover.ts follows it live.

import type { HookAccess } from "@bindings/HookAccess";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { UiHook } from "@bindings/UiHook";
import type { UiMode } from "@bindings/UiMode";
import type { UiPlace } from "@bindings/UiPlace";
import type { UiReplace } from "@bindings/UiReplace";
import { pluginList } from "./slots";

/**
 * The shell's views a power plugin may replace or wrap, each with the words the add card says.
 * The same ids, in the same order, as the core's `UI_VIEW_IDS`
 * (crates/papote-core/src/plugin/power_ui.rs); shell/test/takeover.test.ts checks it.
 */
export const REPLACEABLE_VIEWS = [
  { id: "shell.topbar", label: "the top bar" },
  { id: "shell.statusBar", label: "the status bar" },
  { id: "shell.home", label: "Home" },
  { id: "shell.settings", label: "Settings" },
  { id: "workspace.view", label: "the workspace page" },
  { id: "workspace.dock", label: "the conversations panel" },
  { id: "conversation.transcript", label: "a conversation's messages" },
  { id: "conversation.composer", label: "the message box" },
] as const;

/** A view id of REPLACEABLE_VIEWS. */
export type ReplaceableId = (typeof REPLACEABLE_VIEWS)[number]["id"];

/** The places a power plugin may put its views, with the words the add card says. */
export const INJECT_PLACES: Record<UiPlace, string> = {
  "header.start": "the start of the top bar",
  "header.end": "the end of the top bar",
  "statusBar.left": "the left end of the status bar",
  "statusBar.right": "the right end of the status bar",
  "sidebar.top": "the top of the conversations panel",
  "sidebar.bottom": "the bottom of the conversations panel",
  overlay: "a layer over the whole window",
};

/** Who changes the interface: the plugin and its name, which signs a failure. */
interface ByPlugin {
  plugin: string;
  pluginName: string;
}

/** A view of the shell, or a component, drawn by a plugin's page view. */
export interface ActiveReplace extends ByPlugin {
  target: string;
  view: string;
  mode: UiMode;
  shadow: boolean;
}

/** A plugin's page view placed in the shell. */
export interface ActiveInject extends ByPlugin {
  id: string;
  place: UiPlace;
  view: string;
  shadow: boolean;
}

/** A plugin's style sheet or `ui.module`: a file of it. */
export interface ActiveFile extends ByPlugin {
  path: string;
}

/** A plugin whose page code may follow or drive parts of the shell. */
export interface ActiveHooks extends ByPlugin {
  hooks: Partial<Record<UiHook, HookAccess>>;
}

/** A target two plugins claim: the first (by id) draws it, the other is left out. */
export interface TakeoverConflict {
  target: string;
  winner: string;
  loser: string;
}

/** What changes the interface now. */
export interface Takeover {
  /** The workspace whose plugins these are; null: none. */
  workspace: string | null;
  /** By target, one each. */
  replaces: ActiveReplace[];
  /** In plugin id, then manifest order. */
  injects: ActiveInject[];
  styles: ActiveFile[];
  modules: ActiveFile[];
  /** Only plugins that declared any hook. */
  hooks: ActiveHooks[];
  conflicts: TakeoverConflict[];
}

/** Nothing changes the interface. */
export const NO_TAKEOVER: Takeover = { workspace: null, replaces: [], injects: [], styles: [], modules: [], hooks: [], conflicts: [] };

/** Adds a plugin's replacements to `out`; one whose target an earlier plugin took is a conflict instead. */
function addReplaces(out: Takeover, taken: Map<string, string>, by: { plugin: string; pluginName: string }, plugin: string, replaces: readonly UiReplace[]): void {
  for (const r of replaces) {
    const winner = taken.get(r.target);
    if (winner !== undefined) {
      out.conflicts.push({ target: r.target, winner, loser: plugin });
      continue;
    }
    taken.set(r.target, plugin);
    out.replaces.push({ ...by, target: r.target, view: r.view, mode: r.mode, shadow: r.shadow !== false });
  }
}

/**
 * What the plugins of `workspace` change in the interface, from its plugins snapshot: only a
 * plugin added with a grant that records `power`, whose state is not `failed` and whose `ui` is
 * there. Nothing in safe mode, outside a workspace, or before the snapshot is read.
 */
export function computeTakeover(workspace: string | null, snapshot: PluginsSnapshot | undefined, safe: boolean): Takeover {
  if (safe || workspace === null || !snapshot) return NO_TAKEOVER;
  const out: Takeover = { workspace, replaces: [], injects: [], styles: [], modules: [], hooks: [], conflicts: [] };
  const taken = new Map<string, string>();
  for (const view of pluginList(snapshot)) {
    const ui = view.ui;
    if (ui === null || view.added?.power !== true || view.state === "failed") continue;
    const by = { plugin: view.id, pluginName: view.name };
    addReplaces(out, taken, by, view.id, ui.replace);
    for (const i of ui.inject) out.injects.push({ ...by, id: i.id, place: i.place, view: i.view, shadow: i.shadow !== false });
    for (const path of ui.styles) out.styles.push({ ...by, path });
    if (ui.module !== undefined) out.modules.push({ ...by, path: ui.module });
    if (Object.keys(ui.hooks).length > 0) out.hooks.push({ ...by, hooks: { ...ui.hooks } });
  }
  return out;
}

/** The replacement of `target`, if a plugin draws it. */
export function replacementOf(takeover: Takeover, target: string): ActiveReplace | null {
  return takeover.replaces.find((r) => r.target === target) ?? null;
}

/** The views placed at `place`, in plugin id then manifest order. */
export function injectsAt(takeover: Takeover, place: UiPlace): ActiveInject[] {
  return takeover.injects.filter((i) => i.place === place);
}

/** The hooks `plugin` declared, if it is active and declared any. */
export function hooksOf(takeover: Takeover, plugin: string): ActiveHooks | null {
  return takeover.hooks.find((h) => h.plugin === plugin) ?? null;
}

/** Whether any plugin replaces, places, styles or runs anything in the shell now. */
export function anyTakeover(takeover: Takeover): boolean {
  return takeover.replaces.length > 0 || takeover.injects.length > 0 || takeover.styles.length > 0 || takeover.modules.length > 0;
}

/** The console line for targets a later plugin also claims. */
export function conflictLine(conflicts: readonly TakeoverConflict[]): string {
  const lines = conflicts.map((c) => `${c.target} (${c.winner} draws it, ${c.loser} is left out)`);
  return `Papote: two plugins change the same part of the interface; the first by id draws it: ${lines.join(", ")}.`;
}

/** Same takeover: a new snapshot that changes nothing of it keeps every view running. */
export function sameTakeover(a: Takeover, b: Takeover): boolean {
  return a === b || JSON.stringify(a) === JSON.stringify(b);
}
