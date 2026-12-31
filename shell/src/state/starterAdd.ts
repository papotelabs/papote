// Adding the starter plugins the person confirmed in the New workspace dialog, once the workspace
// exists: one after the other (the gateway refuses concurrent changes as busy), each by
// `plugin.addPlan` in the new workspace, then `plugin.add` only when that plan is what the dialog
// showed from `plugin.details` (the same single plugin, version, requested items with their sizes,
// scopes and optional marks, permissions, backend, nothing it cannot use there). A plan that
// differs is not added: it comes back to be shown and confirmed again. Nothing is granted that was
// not shown. The calls are injected, as submitCreate's are, so the rules are tested without a page.

import type { AddPlan } from "@bindings/AddPlan";
import type { PlannedPlugin } from "@bindings/PlannedPlugin";
import type { RequestView } from "@bindings/RequestView";
import type { UnusableRoot } from "@bindings/UnusableRoot";
import { compareText } from "./compare";
import { samePermissions } from "./installAdd";
import { planDeclining } from "./requests";
import { stt } from "./starterStrings";
import { needsFolder } from "./unusable";

/** What the dialog shows of one plugin, as `plugin.details` and a plan's entry both carry it. */
export type Asked = Pick<
  PlannedPlugin,
  "id" | "name" | "version" | "permissions" | "unusableHere" | "programFlags" | "hostFlags" | "backend" | "requests" | "tools" | "power" | "ui"
>;

/** Only the fields shown, from a plugin's details or a plan's entry. */
export function askedOf(p: Asked): Asked {
  const out: Asked = {
    id: p.id,
    name: p.name,
    version: p.version,
    permissions: p.permissions,
    unusableHere: p.unusableHere,
    programFlags: p.programFlags,
    hostFlags: p.hostFlags,
    backend: p.backend,
    requests: p.requests ?? [],
    tools: p.tools ?? [],
    power: p.power,
  };
  if (p.ui !== undefined) out.ui = p.ui;
  return out;
}

/** One requested item as compared: its item, size, scopes and optional mark. */
function requestKey(r: RequestView): string {
  return JSON.stringify([r.item, r.size, [...(r.scopes ?? [])].sort(compareText), r.optional === true]);
}

function sameRequests(a: readonly RequestView[] | undefined, b: readonly RequestView[] | undefined): boolean {
  const left = (a ?? []).map(requestKey).sort(compareText);
  const right = (b ?? []).map(requestKey).sort(compareText);
  return left.length === right.length && left.every((k, i) => k === right[i]);
}

/** Whether `plan` adds exactly what `shown` showed: anything else must be shown again. */
export function planIsShown(plan: AddPlan, shown: Asked): boolean {
  if (plan.plugins.length !== 1) return false;
  const only = plan.plugins[0];
  if (only?.id !== shown.id) return false;
  return (
    only.version === shown.version &&
    only.backend === shown.backend &&
    only.power === shown.power &&
    only.unusableHere.length === 0 &&
    JSON.stringify(only.ui ?? null) === JSON.stringify(shown.ui ?? null) &&
    sameRequests(only.requests, shown.requests) &&
    samePermissions(only.permissions, shown.permissions)
  );
}

export type StarterOutcome =
  | { kind: "added" }
  /** The plan asks for something else than was shown: `asked` is the new ask, to confirm. */
  | { kind: "changed"; asked: Asked }
  | { kind: "failed"; message: string };

export interface StarterDeps {
  planAdd: (workspace: string, plugin: string) => Promise<AddPlan>;
  addPlugin: (workspace: string, plugin: string, plan: AddPlan) => Promise<unknown>;
  /** A failed call in words (changeErrorText). */
  explain: (error: unknown, plugin: Asked, action: "plan" | "add") => string;
}

/** Why a plan the core judged unusable here is not added. */
function cantStartText(name: string, roots: readonly UnusableRoot[]): string {
  return stt(needsFolder(roots) ? "result.noFolder" : "result.cantStart", { plugin: name });
}

/** What a plan that is not the one shown says: a new ask to confirm, or why it cannot be added here. */
function notShown(plan: AddPlan, shown: Asked): StarterOutcome {
  const only = plan.plugins.length === 1 ? plan.plugins[0] : undefined;
  if (only?.id !== shown.id) return { kind: "failed", message: stt("result.needsOthers", { plugin: shown.name }) };
  if (only.unusableHere.length > 0) return { kind: "failed", message: cantStartText(only.name, only.unusableHere) };
  return { kind: "changed", asked: askedOf(only) };
}

/** Adds one confirmed plugin to `workspace`, leaving `declined` ungranted, when its plan is the one shown. */
export async function addStarter(workspace: string, shown: Asked, declined: readonly string[], deps: StarterDeps): Promise<StarterOutcome> {
  let plan: AddPlan;
  try {
    plan = await deps.planAdd(workspace, shown.id);
  } catch (error: unknown) {
    return { kind: "failed", message: deps.explain(error, shown, "plan") };
  }
  if (!planIsShown(plan, shown)) return notShown(plan, shown);
  try {
    await deps.addPlugin(workspace, shown.id, planDeclining(plan, { [shown.id]: [...declined] }));
    return { kind: "added" };
  } catch (error: unknown) {
    return { kind: "failed", message: deps.explain(error, shown, "add") };
  }
}

export interface StarterChoice {
  asked: Asked;
  declined: readonly string[];
}

/**
 * Adds each choice in turn, never two at once; one that fails does not stop the others. `onStart`
 * says which is being added. Answers each outcome by plugin id.
 */
export async function addStarters(
  workspace: string,
  choices: readonly StarterChoice[],
  deps: StarterDeps,
  onStart: (plugin: Asked) => void = () => undefined,
): Promise<Record<string, StarterOutcome>> {
  const out: Record<string, StarterOutcome> = {};
  for (const choice of choices) {
    onStart(choice.asked);
    out[choice.asked.id] = await addStarter(workspace, choice.asked, choice.declined, deps);
  }
  return out;
}
