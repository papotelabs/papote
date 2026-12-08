// Updating installed plugins from their own source (wiki: Updates and distribution › Updates and
// the policy): an update is `plugin.sourcePlan { source, plugin, version: offered }`, confirmed
// with `plugin.install { planId }`, undone with `plugin.undoInstall`, as an install from a source
// is (step 8). Views read this; none sees the socket.
//
// **Update** on a card or a store page plans one offer and shows the shared confirmation with its
// permission change (InstallFlow). **Update all** on the strip plans each offer, one after another,
// then one confirmation lists those whose plan adds no permission; an offer whose plan adds one,
// or names a conflict, is left out and its card says Review update: added permissions always ask,
// and never in a bulk action. The installs then run one after another, each its own plan: one that
// fails leaves the others installed (D10: nothing is resolved all or none across plugins).

import type { InstallPlan } from "@bindings/InstallPlan";
import type { PluginInstallResult } from "@bindings/PluginInstallResult";
import type { PluginSourcePlanResult } from "@bindings/PluginSourcePlanResult";
import type { UpdateOffer } from "@bindings/UpdateOffer";
import { createStore } from "solid-js/store";
import { installRefusalOf } from "../api/installErrorData";
import { connection, messageOf } from "./client";
import { askFor, rememberName } from "./installFlow";
import { problemText, refusalText } from "./installStrings";
import { installPlan, undoInstall } from "./pluginInstall";
import { markReview, needsReview } from "./pluginUpdates";
import { permissionRows } from "./storePage";
import { toasts } from "./toasts";
import { ux, uxCount } from "./pluginUpdateStrings";

/** Plans the server keeps at once (`plugin.install`'s store, 8): Update all takes at most these. */
export const MAX_BATCH = 8;

/**
 * Whether an update's plan must be reviewed alone: it adds a permission or names a conflict. An
 * added item (`addedItems`, the requested items as written) counts even when the drawn block
 * (`added`) cannot say it, as a new network glob.
 */
export function addsPermission(plan: InstallPlan): boolean {
  const p = plan.permissions;
  return permissionRows(p.added).length > 0 || p.addedItems.length > 0 || plan.conflicts.length > 0;
}

/** Downloads and plans `offer`'s version; marks the offer for review when its plan adds a permission. */
export async function planUpdate(offer: UpdateOffer): Promise<PluginSourcePlanResult> {
  const result = await connection.request("plugin.sourcePlan", { source: offer.source, plugin: offer.plugin, version: offer.offered });
  if (addsPermission(result.plan)) markReview(offer);
  return result;
}

/** A plan's refusal or failure in words, for a toast or the confirmation's list. */
export function failureText(error: unknown, name: string): string {
  const refusal = installRefusalOf(error);
  return refusal ? refusalText(refusal, { picked: null, nameOf: () => name, workspaceName: (s) => s }) : messageOf(error);
}

export type BatchStatus = "waiting" | "planning" | "ready" | "review" | "refused" | "installing" | "installed" | "failed";

export interface BatchItem {
  offer: UpdateOffer;
  name: string;
  status: BatchStatus;
  planId: string | null;
  message: string | null;
}

export interface Batch {
  /** idle; preparing: plans being made; confirm: the list asks; installing: one after another. */
  phase: "idle" | "preparing" | "confirm" | "installing";
  items: BatchItem[];
}

const [batch, setBatch] = createStore<Batch>({ phase: "idle", items: [] });
export { batch as updateBatch };

/** Bumped by each Update all and each Cancel, so a cancelled run's late answers change nothing. */
let run = 0;

/** The offers Update all takes, in order: those not known to need a review, at most MAX_BATCH. */
export function batchOffers(offers: readonly UpdateOffer[], review: (o: UpdateOffer) => boolean): { take: UpdateOffer[]; review: UpdateOffer[] } {
  const reviewed = offers.filter(review);
  const take = offers.filter((o) => !review(o)).slice(0, MAX_BATCH);
  return { take, review: reviewed };
}

/** How many of the batch are done for the strip's progress line. */
export function batchProgress(items: readonly BatchItem[], phase: Batch["phase"]): { done: number; count: number } {
  if (phase === "installing") {
    const going = items.filter((i) => i.status === "installing" || i.status === "installed" || i.status === "failed" || i.status === "ready");
    return { done: going.filter((i) => i.status === "installed" || i.status === "failed").length, count: going.length };
  }
  return { done: items.filter((i) => i.status !== "waiting" && i.status !== "planning").length, count: items.length };
}

const setItem = (plugin: string, change: Partial<BatchItem>) => {
  setBatch("items", (i) => i.offer.plugin === plugin, change);
};

/** Update all: plans every offer not known to need a review, then the confirmation asks. */
export async function startUpdateAll(offers: readonly UpdateOffer[], nameOf: (plugin: string) => string): Promise<void> {
  if (batch.phase !== "idle") return;
  run += 1;
  const mine = run;
  const { take, review } = batchOffers(offers, needsReview);
  const item = (offer: UpdateOffer, status: BatchStatus): BatchItem => ({ offer: { ...offer }, name: nameOf(offer.plugin), status, planId: null, message: null });
  setBatch({ phase: "preparing", items: [...take.map((o) => item(o, "waiting")), ...review.map((o) => item(o, "review"))] });
  for (const offer of take) {
    if (mine !== run) return;
    await planOne(offer, nameOf, mine);
  }
  if (mine === run) setBatch("phase", "confirm");
}

/** Plans one offer and files the outcome on its row, unless Update all was cancelled or restarted meanwhile. */
async function planOne(offer: UpdateOffer, nameOf: (plugin: string) => string, mine: number): Promise<void> {
  setItem(offer.plugin, { status: "planning" });
  try {
    const result = await planUpdate(offer);
    if (mine !== run) return;
    const [problem] = result.plan.problems;
    if (problem !== undefined) setItem(offer.plugin, { status: "refused", message: problemText(problem) });
    else if (addsPermission(result.plan)) setItem(offer.plugin, { status: "review" });
    else setItem(offer.plugin, { status: "ready", planId: result.planId });
  } catch (error: unknown) {
    if (mine !== run) return;
    setItem(offer.plugin, { status: "refused", message: failureText(error, nameOf(offer.plugin)) });
  }
}

/** Cancel: nothing is installed; the plans made expire on the server. */
export function cancelUpdateAll(): void {
  run += 1;
  setBatch({ phase: "idle", items: [] });
}

/** Confirmed: installs each ready plan, one after another, then one toast with Undo for them all. */
export async function confirmUpdateAll(): Promise<void> {
  if (batch.phase !== "confirm") return;
  run += 1;
  const mine = run;
  setBatch("phase", "installing");
  const ready = batch.items.filter((i) => i.status === "ready" && i.planId !== null).map((i) => ({ plugin: i.offer.plugin, name: i.name, planId: i.planId ?? "" }));
  const done: { plugin: string; name: string; result: PluginInstallResult }[] = [];
  const failed: Failure[] = [];
  for (const r of ready) {
    setItem(r.plugin, { status: "installing" });
    try {
      const result = await installPlan(r.planId);
      rememberName(r.plugin, r.name);
      askFor(result);
      done.push({ plugin: r.plugin, name: r.name, result });
      setItem(r.plugin, { status: "installed" });
    } catch (error: unknown) {
      const message = failureText(error, r.name);
      failed.push({ name: r.name, message });
      setItem(r.plugin, { status: "failed", message });
    }
  }
  if (mine === run) setBatch({ phase: "idle", items: [] });
  announceBatch(done, failed);
}

/** The owner of Update all's toasts. */
const OWNER = {};

/** An install of Update all that failed, named in the toast (its row is gone with the batch). */
interface Failure {
  name: string;
  message: string;
}

/** The toast's words: the count updated, and every failure by name with its reason. */
export function batchText(done: number, failed: readonly Failure[]): string {
  const [only] = failed;
  if (only === undefined) return uxCount("toast.updatedAll", done);
  if (failed.length === 1) return ux("toast.updatedSome", { done, name: only.name, message: only.message });
  const failures = failed.map((f) => ux("toast.failure", { name: f.name, message: f.message })).join(ux("toast.failureSeparator"));
  return ux("toast.updatedSomeMany", { done, count: failed.length, failures });
}

function announceBatch(done: readonly { plugin: string; name: string }[], failed: readonly Failure[]): void {
  const text = batchText(done.length, failed);
  const undo = done.length > 0 ? () => { void undoAll(done); } : null;
  toasts.pushView(
    OWNER,
    "update-all",
    ux("strip.label"),
    undo ? { text, tone: failed.length === 0 ? "success" : "danger", action: { label: ux("toast.undoAll") } } : { text, tone: "danger" },
    undo,
  );
}

/** Undo of Update all: each version replaced back, the last updated first. */
export async function undoAll(done: readonly { plugin: string; name: string }[]): Promise<void> {
  let undone = 0;
  for (const d of [...done].reverse()) {
    try {
      const result = await undoInstall(d.plugin);
      askFor(result);
      undone += 1;
    } catch (error: unknown) {
      toasts.pushView(OWNER, "update-all", ux("strip.label"), { text: ux("toast.undoFailed", { name: d.name, message: failureText(error, d.name) }), tone: "danger" }, null);
      return;
    }
  }
  toasts.pushView(OWNER, "update-all", ux("strip.label"), { text: uxCount("toast.undone", undone), tone: "success" }, null);
}
