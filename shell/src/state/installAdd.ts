// "Install and add to <workspace>" (wiki: Updates and distribution › Installing from a source, step
// 4; row 203 D6, and D14 for a file): once `plugin.install` answered, `plugin.addPlan`; when that
// plan asks for nothing the person did not just see in the confirmation (only this plugin, the
// same permissions, nothing it cannot use there), `plugin.add` with it at once; otherwise the Add
// dialog opens, which shows the plan and asks.

import type { AddPlan } from "@bindings/AddPlan";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import { isRecord } from "../api/patch";
import { messageOf } from "./client";
import { permissionKeys } from "./installStrings";
import { declinedOfPlan, planDeclining } from "./requests";
import { addPlugin, planAdd } from "./plugins";
import { permissionRows } from "./storePage";

/** The tool folders each program is given (`programs.homes`), as `homes\n<program>\n<home>` keys. */
function homeKeys(p: PluginPermissions): string[] {
  const homes: unknown = p.programs.homes;
  if (!isRecord(homes)) return [];
  return Object.entries(homes).flatMap(([program, list]) =>
    Array.isArray(list) ? (list as unknown[]).flatMap((home) => (typeof home === "string" ? [`homes\n${program}\n${home}`] : [])) : [],
  );
}

/** The permissions as a set of `<row>\n<value>` keys, for comparing what two plans ask. */
function keysOf(p: PluginPermissions): Set<string> {
  return new Set([...permissionKeys(permissionRows(p)), ...homeKeys(p)]);
}

/** Whether `a` and `b` ask for the same permissions, the tool folders of each program included, whatever their order. */
export function samePermissions(a: PluginPermissions, b: PluginPermissions): boolean {
  const asked = keysOf(a);
  const seen = keysOf(b);
  return asked.size === seen.size && [...asked].every((k) => seen.has(k));
}

/**
 * Whether `plan` adds only `plugin` and asks for exactly `shown` (the permissions the confirmation
 * listed), with nothing flagged there: no root it cannot use, no program or host flag. Anything
 * else is asked in the Add dialog.
 */
export function addAsksNothingNew(plan: AddPlan, plugin: string, shown: PluginPermissions): boolean {
  if (plan.plugins.length !== 1) return false;
  const only = plan.plugins[0];
  if (only?.id !== plugin) return false;
  if (only.unusableHere.length > 0 || only.programFlags.length > 0 || only.hostFlags.length > 0) return false;
  return samePermissions(only.permissions, shown);
}

export type AddOutcome =
  /** Added at once, with the plan the confirmation showed. */
  | { kind: "added" }
  /** The Add dialog must ask: the plan asks for more, or it could not be read or applied. */
  | { kind: "ask" }
  /** Adding failed after the plan was confirmed: the message, for the toast. */
  | { kind: "failed"; message: string };

/**
 * The plan for adding `plugin`, just installed, to `workspace`, when it asks nothing beyond
 * `shown`; `ask` when it asks more, or could not be read (the Add dialog reads it again and
 * says why, with Retry). Install and add, and an add-plugin card's Add, both start here.
 */
export async function planAfterInstall(
  workspace: string,
  plugin: string,
  shown: PluginPermissions,
): Promise<{ kind: "same"; plan: AddPlan } | { kind: "ask" }> {
  let plan: AddPlan;
  try {
    plan = await planAdd(workspace, plugin);
  } catch {
    return { kind: "ask" };
  }
  return addAsksNothingNew(plan, plugin, shown) ? { kind: "same", plan } : { kind: "ask" };
}

/** Adds `plugin`, just installed, to `workspace` when it asks nothing beyond `shown`. */
export async function addAfterInstall(workspace: string, plugin: string, shown: PluginPermissions): Promise<AddOutcome> {
  const planned = await planAfterInstall(workspace, plugin, shown);
  if (planned.kind === "ask") return planned;
  try {
    // Nothing was asked of the person here: the optional requests stay unticked, as on any add card.
    await addPlugin(workspace, plugin, planDeclining(planned.plan, declinedOfPlan(planned.plan)));
    return { kind: "added" };
  } catch (error: unknown) {
    return { kind: "failed", message: messageOf(error) };
  }
}
