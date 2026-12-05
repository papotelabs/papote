// `when` (wiki: Plugin manifest, "when: a small structured object"): known facts, all ANDed,
// evaluated by the shell. `file` against the open file, `workspaceHas` from the core's answer in
// the plugin's view, `setting` against the plugin's `settings.values` in its view (JSON equality; a
// key without a value is false), `context` against the facts of the item a menu opened on: a
// string is a glob, a boolean must be equal.

import type { PluginView } from "@bindings/PluginView";
import type { When } from "@bindings/When";
import { isRecord } from "../api/patch";
import { globMatch } from "./glob";

/** What the shell knows when it asks: the open file, and for a menu the item's facts. */
export interface ShellFacts {
  /** The open file's path in the workspace (`server/src/main.rs`), or null when none is open. */
  file: string | null;
  /** The facts of the item a menu opened on; absent outside a menu. */
  context?: Readonly<Record<string, unknown>> | null;
}

export const NO_FACTS: ShellFacts = { file: null };

/** Whether `when` holds for `plugin`'s entry; no `when` always holds. */
export function whenHolds(
  when: When | undefined,
  plugin: Pick<PluginView, "workspaceHas" | "settings">,
  facts: ShellFacts,
): boolean {
  if (!when) return true;
  if (when.file !== undefined && (facts.file === null || !globMatch(when.file, facts.file))) return false;
  if (when.workspaceHas !== undefined && !workspaceHolds(when.workspaceHas, plugin.workspaceHas)) return false;
  if (when.setting !== undefined && !settingsHold(when.setting, plugin.settings?.values)) return false;
  return when.context === undefined || contextHolds(when.context, facts.context);
}

/** Every path is known to be in the workspace. Own keys only: a path named `__proto__` is not there. */
function workspaceHolds(paths: readonly string[], known: Readonly<Record<string, boolean>>): boolean {
  // A manifest is untrusted: a list that is no list, or facts that are none, hold for nothing.
  const listed: unknown = paths;
  if (!Array.isArray(listed) || !isRecord(known)) return false;
  return paths.every((path) => Object.hasOwn(known, path) && known[path] === true);
}

/** Every setting has a value equal to the wanted one. */
function settingsHold(wanted: Readonly<Record<string, unknown>>, values: Readonly<Record<string, unknown>> | undefined): boolean {
  if (!isRecord(wanted)) return false;
  if (!values) return Object.keys(wanted).length === 0;
  return Object.entries(wanted).every(([key, want]) => Object.hasOwn(values, key) && jsonEqual(values[key], want));
}

/** Every fact of the item matches: a boolean by equality, a string by glob. */
function contextHolds(wanted: Readonly<Record<string, string | boolean>>, context: Readonly<Record<string, unknown>> | null | undefined): boolean {
  if (!context || !isRecord(wanted)) return false;
  return Object.entries(wanted).every(([name, fact]) => {
    const value = Object.hasOwn(context, name) ? context[name] : undefined;
    if (typeof fact === "boolean") return value === fact;
    return typeof value === "string" && globMatch(fact, value);
  });
}

/** Values nested deeper than this are never equal: the comparison is recursive, and a hostile value could be as deep as the stack. */
const MAX_COMPARE_DEPTH = 500;

/** Equality of two JSON values: by value for arrays and objects, key order aside. */
export function jsonEqual(a: unknown, b: unknown): boolean {
  return equalAt(a, b, 0);
}

function equalAt(a: unknown, b: unknown, depth: number): boolean {
  if (a === b) return true;
  if (depth >= MAX_COMPARE_DEPTH) return false;
  if (Array.isArray(a)) {
    return Array.isArray(b) && a.length === b.length && a.every((item, i) => equalAt(item, b[i], depth + 1));
  }
  if (isRecord(a) && isRecord(b)) {
    const keys = Object.keys(a);
    if (keys.length !== Object.keys(b).length) return false;
    return keys.every((key) => Object.hasOwn(b, key) && equalAt(a[key], b[key], depth + 1));
  }
  return false;
}
