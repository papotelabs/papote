// A command's scope in words, for Settings › Keyboard shortcuts (wiki: Plugin manifest, "Keys and
// focus scopes"): Papote's scopes by name, a plugin's (`<plugin>.<name>`) as its plugin's name and
// the scope's name in words. The scope itself stays the data the keymap matches on.

import { catalogue } from "../state/catalog";
import { TAB_STRIP_SCOPE } from "../state/tabStripKeys";
import type { KeyCommandDef } from "./keymap";

/** Papote's own scopes, each in words: every `data-key-scope` the shell sets and every scope of its commands. */
const CORE = {
  global: "Everywhere",
  palette: "Command palette",
  editor: "Text editors",
  list: "Lists",
  [TAB_STRIP_SCOPE]: "Workspace tabs",
} as const;

const EN = { ...CORE, plugin: "{plugin}: {name}" } as const;

const st = catalogue(EN).t;

const isCore = (scope: string): scope is keyof typeof CORE => Object.hasOwn(CORE, scope);

/** A scope in words: `files.explorer` is "Files: explorer", the plugin named as `defs` name its owner. */
export function scopeName(scope: string, defs: readonly Pick<KeyCommandDef, "owner" | "ownerName">[]): string {
  if (isCore(scope)) return st(scope);
  const dot = scope.indexOf(".");
  if (dot <= 0 || dot === scope.length - 1) return scope;
  const owner = scope.slice(0, dot);
  const name = scope.slice(dot + 1).replaceAll(/[-_.]+/g, " ").trim();
  return st("plugin", { plugin: defs.find((d) => d.owner === owner)?.ownerName ?? owner, name: name === "" ? scope.slice(dot + 1) : name });
}
