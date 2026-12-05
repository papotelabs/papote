// The installed plugins' updates (wiki: Updates and distribution › Updates and the policy; As
// built, step 9): `plugin.updates` read at start, again on each `plugin.updatesChanged` and after a
// reconnect, from boot on, for the Marketplace's strip and cards, the Settings list's count and the
// update notice. Views read this store; none sees the socket.
//
// Also what an update's plan found when it was made (state/updateRun.ts): an offer whose plan adds
// a permission is never part of Update all and its card says Review update (D10's "added
// permissions always ask"), until the offer changes.

import type { UpdateOffer } from "@bindings/UpdateOffer";
import type { WithdrawnVersion } from "@bindings/WithdrawnVersion";
import { createSignal } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { connection, messageOf } from "./client";
import { noteDisabled, onFlagsChanged, pluginUpdatesOn } from "./experimental";

export type UpdatesLoad = { status: "loading" } | { status: "ready" } | { status: "error"; message: string };

export interface PluginUpdatesState {
  load: UpdatesLoad;
  offers: UpdateOffer[];
  withdrawn: WithdrawnVersion[];
  /** When a source was last checked; null before any check. */
  checkedAt: number | null;
  /** `<plugin>@<offered>` of the offers whose plan adds a permission. */
  review: Record<string, true | undefined>;
  /**
   * The check at start has ended, or none will run (`PluginUpdatesResult.settled`, D21): what is
   * listed is all of the boot's news. False until then, and for a server that says nothing.
   */
  settled: boolean;
}

const [state, setState] = createStore<PluginUpdatesState>({ load: { status: "loading" }, offers: [], withdrawn: [], checkedAt: null, review: {}, settled: false });
export { state as pluginUpdates };

/**
 * How long the boot digest waits for `settled` before it speaks anyway, for a server that never
 * says it (older than D21), or whose start check hangs: its own timeouts are shorter.
 */
export const SETTLE_WAIT_MS = 45_000;

const [waitedOut, setWaitedOut] = createSignal(false);
let waitStarted = false;

/** Starts the bounded wait, once, the first time the offers are read unsettled. */
function waitForSettled(): void {
  if (waitStarted) return;
  waitStarted = true;
  setTimeout(() => { setWaitedOut(true); }, SETTLE_WAIT_MS);
}

/** The boot's news may be told: the server settled, or the wait ran out. Reactive. */
export function newsMayBeTold(): boolean {
  return state.settled || waitedOut();
}


/** The key an offer's plan findings are kept under: a newer offer starts afresh. */
export const offerKey = (o: { plugin: string; offered: string }): string => `${o.plugin}@${o.offered}`;

/** Bumped by each read, so an older answer never replaces a newer one. */
let ticket = 0;

/** With plugin updates off (Settings › Experimental: they need Updates and Remote marketplace): none. */
function clearUpdates(): void {
  setState({ offers: [], withdrawn: [], checkedAt: null, review: {}, settled: true, load: { status: "ready" } });
}

/** Reads the offers again; nothing is asked while plugin updates are off. A failure keeps what was shown, and says so. */
export async function loadUpdates(): Promise<void> {
  ticket += 1;
  const mine = ticket;
  if (!pluginUpdatesOn()) {
    clearUpdates();
    return;
  }
  try {
    const result = await connection.request("plugin.updates", {});
    if (mine !== ticket) return;
    setState("offers", reconcile(result.offers, { key: "plugin" }));
    setState("withdrawn", reconcile(result.withdrawn, { key: "plugin" }));
    setState("checkedAt", result.checkedAt);
    // An older server answers no `settled`: false, then the bounded wait.
    const settled = (result as { settled?: boolean }).settled === true;
    setState("settled", settled);
    if (!settled) waitForSettled();
    setState("review", (review) => reconcile(keptReview(review, result.offers))(review));
    setState("load", { status: "ready" });
  } catch (error: unknown) {
    if (noteDisabled(error)) {
      if (mine === ticket) clearUpdates();
      return;
    }
    if (mine === ticket) setState("load", { status: "error", message: messageOf(error) });
  }
}

/** The review marks of the offers still there. Pure. */
export function keptReview(review: Readonly<Record<string, true | undefined>>, offers: readonly UpdateOffer[]): Record<string, true | undefined> {
  const out: Record<string, true | undefined> = {};
  for (const o of offers) if (review[offerKey(o)] === true) out[offerKey(o)] = true;
  return out;
}

/** An offer's plan adds a permission (or a conflict): it is reviewed alone. */
export function markReview(offer: { plugin: string; offered: string }): void {
  setState("review", offerKey(offer), true);
}

/** Whether `offer` is known to need a review. */
export function needsReview(offer: { plugin: string; offered: string }): boolean {
  return state.review[offerKey(offer)] === true;
}

/** The offer for `plugin`, if its own source has one. */
export function offerFor(plugin: string): UpdateOffer | null {
  return state.offers.find((o) => o.plugin === plugin) ?? null;
}

/** The withdrawn active version of `plugin` with nothing newer, if any. */
export function withdrawnFor(plugin: string): WithdrawnVersion | null {
  return state.withdrawn.find((w) => w.plugin === plugin) ?? null;
}

let started = false;

/** Keeps the offers current from now on (main.tsx, once). */
export function startPluginUpdates(): void {
  if (started) return;
  started = true;
  connection.onPluginUpdatesChanged(() => void loadUpdates());
  // `checkedAt` moves with each source's check, which `plugin.updatesChanged` does not announce
  // when the offers stay the same: Advanced's "Last checked" line reads it.
  connection.onPluginSourcesChanged(() => void loadUpdates());
  // Offers change with no notice of their own when the connection was away.
  connection.onReady(() => void loadUpdates());
  // Plugin updates need both flags: either one turned on or off reads them again.
  onFlagsChanged(() => void loadUpdates());
}
