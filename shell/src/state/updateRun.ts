// Updating installed plugins from their own source (wiki: Updates and distribution › Updates and
// the policy): an update is `plugin.sourcePlan { source, plugin, version: offered }`, confirmed
// with `plugin.install { planId }`, undone with `plugin.undoInstall`, as an install from a source
// is (step 8). Views read this; none sees the socket.
//
// **Update** on a card or a store page plans one offer and shows the shared confirmation with its
// permission change (InstallFlow). **Update all** on the strip plans each offer, one after another,
// then one confirmation lists those whose plan adds no permission. An offer whose plan adds one is
// listed apart with what it adds, and joins only once the person allows it there, item by item:
// added permissions always ask, and Allow is that asking, as the card's Review update is (the same
// plan installed with `plugin.install`, then what is new asked where the plugin is added, askFor).
// An offer whose plan names a conflict or cannot be made is left out, with why. The installs then
// run one after another, each its own plan: one that fails leaves the others installed (D10:
// nothing is resolved all or none across plugins).
//
// Papote's own update, when the store has one (state/papoteUpdateStep.ts), is listed first and
// runs last: after every plugin install, failed or not, and after their toast, it is downloaded and
// installed, which restarts Papote. Undo covers the plugins only.

import type { InstallPlan } from "@bindings/InstallPlan";
import type { PluginInstallResult } from "@bindings/PluginInstallResult";
import type { PluginSourcePlanResult } from "@bindings/PluginSourcePlanResult";
import type { UpdateOffer } from "@bindings/UpdateOffer";
import { createStore } from "solid-js/store";
import { installRefusalOf } from "../api/installErrorData";
import { connection, messageOf, workspaces } from "./client";
import { askFor, rememberName } from "./installFlow";
import { heldBackOfMany, problemText, refusalText, withSentence } from "./installStrings";
import { installPlan, undoInstall } from "./pluginInstall";
import type { PapoteOutcome, PapoteUpdate } from "./papoteUpdateItem";
import { openGeneral, runPapoteUpdate } from "./papoteUpdateStep";
import { markReview, needsReview } from "./pluginUpdates";
import { permissionRows } from "./storePage";
import { toasts } from "./toasts";
import { ux, uxCount } from "./pluginUpdateStrings";

/**
 * Whether an update's plan must be reviewed alone: it adds a permission or names a conflict. An
 * added item (`addedItems`, the requested items as written) counts even when the drawn block
 * (`added`) cannot say it, as a new network glob.
 */
export function addsPermission(plan: InstallPlan): boolean {
  return grantsMore(plan) || plan.conflicts.length > 0;
}

/** Whether the plan asks for a permission the version it replaces did not (conflicts aside). */
export function grantsMore(plan: InstallPlan): boolean {
  const p = plan.permissions;
  return permissionRows(p.added).length > 0 || p.addedItems.length > 0;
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

/**
 * review: its plan adds a permission; it joins once allowed (`allowed`), or was not planned (no
 * `plan`) and is reviewed on its card. conflict: its plan names a
 * conflict, left out with `message`.
 */
export type BatchStatus = "waiting" | "planning" | "ready" | "review" | "conflict" | "refused" | "installing" | "installed" | "failed";

export interface BatchItem {
  offer: UpdateOffer;
  name: string;
  status: BatchStatus;
  planId: string | null;
  /** The plan made, for a review item's permission change; null until planned. */
  plan: InstallPlan | null;
  /** A review item the person allowed: it is installed with the others. */
  allowed: boolean;
  message: string | null;
}

export interface Batch {
  /**
   * idle; preparing: plans being made; confirm: the list asks; installing: one after another;
   * papote: the plugins done, Papote's own update downloads and installs.
   */
  phase: "idle" | "preparing" | "confirm" | "installing" | "papote";
  items: BatchItem[];
  /** Papote's own update, run after the plugins; null when it is not part of this run. */
  papote: PapoteUpdate | null;
}

const [batch, setBatch] = createStore<Batch>({ phase: "idle", items: [], papote: null });
export { batch as updateBatch };

/** Bumped by each Update all and each Cancel, so a cancelled run's late answers change nothing. */
let run = 0;

/**
 * The offers Update all plans, in order, every one of them: those not known to need a review
 * first (`take`), then those known to (`planReview`), planned to show what they add. `review`:
 * every offer known to need one. No cap: the server keeps every plan until it is taken or expires.
 */
export function batchOffers(offers: readonly UpdateOffer[], review: (o: UpdateOffer) => boolean): { take: UpdateOffer[]; review: UpdateOffer[]; planReview: UpdateOffer[] } {
  const reviewed = offers.filter(review);
  return { take: offers.filter((o) => !review(o)), review: reviewed, planReview: reviewed };
}

/** The items Update all installs: those ready, and the review items allowed. */
export function batchTaken(items: readonly BatchItem[]): BatchItem[] {
  return items.filter((i) => i.status === "ready" || i.status === "installing" || i.status === "installed" || i.status === "failed" || isAllowed(i));
}

/** The review items that can be allowed: planned, their permission change known. */
export function batchAllowable(items: readonly BatchItem[]): BatchItem[] {
  return items.filter((i) => i.status === "review" && i.plan !== null && i.planId !== null);
}

/** Left out, with why: a conflict, a refusal, or a review not planned (its card asks). */
export function batchLeft(items: readonly BatchItem[]): BatchItem[] {
  return items.filter((i) => i.status === "conflict" || i.status === "refused" || (i.status === "review" && i.plan === null));
}

const isAllowed = (i: BatchItem): boolean => i.status === "review" && i.allowed && i.planId !== null && i.plan !== null;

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

/**
 * Update all: plans every offer not known to need a review, then the confirmation asks. `papote`:
 * Papote's own update, listed too and run last.
 */
export async function startUpdateAll(offers: readonly UpdateOffer[], nameOf: (plugin: string) => string, papote: PapoteUpdate | null = null): Promise<void> {
  if (batch.phase !== "idle") return;
  run += 1;
  const mine = run;
  const { take, review, planReview } = batchOffers(offers, needsReview);
  const planned = [...take, ...planReview];
  const item = (offer: UpdateOffer, status: BatchStatus): BatchItem => ({ offer: { ...offer }, name: nameOf(offer.plugin), status, planId: null, plan: null, allowed: false, message: null });
  const unplanned = review.filter((o) => !planReview.includes(o));
  const own = papote === null ? null : { from: papote.from, to: papote.to };
  setBatch({ phase: "preparing", items: [...planned.map((o) => item(o, "waiting")), ...unplanned.map((o) => item(o, "review"))], papote: own });
  for (const offer of planned) {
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
    else if (result.plan.conflicts.length > 0) setItem(offer.plugin, { status: "conflict", message: conflictText(result.plan) });
    else if (grantsMore(result.plan)) setItem(offer.plugin, { status: "review", planId: result.planId, plan: result.plan });
    else setItem(offer.plugin, { status: "ready", planId: result.planId, plan: result.plan });
  } catch (error: unknown) {
    if (mine !== run) return;
    setItem(offer.plugin, { status: "refused", message: failureText(error, nameOf(offer.plugin)) });
  }
}

/** The conflict's reason, the plugins named. */
function conflictText(plan: InstallPlan): string {
  return ux("all.conflict", { plugins: plan.conflicts.map((c) => c.name).join(", ") });
}

/** Allow (or not) one review item of the confirmation: allowed, it is installed with the others. */
export function allowUpdate(plugin: string, allowed: boolean): void {
  if (batch.phase !== "confirm") return;
  setBatch("items", (i) => i.offer.plugin === plugin && i.status === "review" && i.plan !== null, "allowed", allowed);
}

/** Allow all: every review item that can be allowed, or none. */
export function allowAllUpdates(allowed: boolean): void {
  if (batch.phase !== "confirm") return;
  setBatch("items", (i) => i.status === "review" && i.plan !== null && i.planId !== null, "allowed", allowed);
}

/** Cancel: nothing is installed; the plans made expire on the server. */
export function cancelUpdateAll(): void {
  run += 1;
  setBatch({ phase: "idle", items: [], papote: null });
}

/**
 * Confirmed: installs each ready plan, one after another, then one toast with Undo for them all;
 * then Papote's own update, if listed, whatever the plugins did.
 */
export async function confirmUpdateAll(): Promise<void> {
  if (batch.phase !== "confirm") return;
  run += 1;
  const mine = run;
  // An allowed review item is confirmed as the card's Review update confirms it: its plan joins the others.
  setBatch("items", (i) => isAllowed(i), "status", "ready");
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
  const papote = batch.papote;
  if (mine === run) setBatch({ phase: papote === null ? "idle" : "papote", items: [], papote: null });
  // The plugins' toast first, failures named, so it is read before Papote restarts.
  if (ready.length > 0) announceBatch(done, failed);
  if (papote === null) return;
  // After a wait, the install can still fail: its failure is told the same way, later.
  const outcome = await runPapoteUpdate((later) => { announcePapote(later, papote); });
  if (mine === run) setBatch("phase", "idle");
  announcePapote(outcome, papote);
}

/** Papote's step, when it did not restart Papote: its failure, or its install waiting for turns. */
function announcePapote(outcome: PapoteOutcome, papote: PapoteUpdate): void {
  if (outcome.kind === "dropped") return;
  const view = { label: ux("toast.view") };
  toasts.pushView(
    OWNER,
    "update-all-papote",
    ux("strip.label"),
    outcome.kind === "failed"
      ? { text: ux("toast.papoteFailed", { message: outcome.message }), tone: "danger", action: view }
      : { text: ux("toast.papoteWaits", { version: papote.to }), tone: "primary", action: view },
    openGeneral,
  );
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

/** A workspace's name for the held-back sentence; its slug while the list does not hold it. */
const workspaceName = (slug: string): string => workspaces.list.find((w) => w.slug === slug)?.name ?? slug;

/** Where the plugins installed or put back do not run now (`heldBack`), by name. */
const heldBackOf = (done: readonly { name: string; result: { heldBack?: unknown } }[]): string =>
  heldBackOfMany(done.map((d) => ({ name: d.name, heldBack: d.result.heldBack })), workspaceName);

function announceBatch(done: readonly { plugin: string; name: string; result: PluginInstallResult }[], failed: readonly Failure[]): void {
  const text = withSentence(batchText(done.length, failed), heldBackOf(done));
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
  const undone: { name: string; result: PluginInstallResult }[] = [];
  for (const d of [...done].reverse()) {
    try {
      const result = await undoInstall(d.plugin);
      askFor(result);
      undone.push({ name: d.name, result });
    } catch (error: unknown) {
      toasts.pushView(OWNER, "update-all", ux("strip.label"), { text: ux("toast.undoFailed", { name: d.name, message: failureText(error, d.name) }), tone: "danger", cause: failureText(error, d.name) }, null);
      return;
    }
  }
  toasts.pushView(OWNER, "update-all", ux("strip.label"), { text: withSentence(uxCount("toast.undone", undone.length), heldBackOf(undone)), tone: "success" }, null);
}
