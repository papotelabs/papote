// Installing a plugin from a saved source (wiki: Updates and distribution › Installing from a
// source; As built, step 7): the plan the install view shows, made by `plugin.sourcePlan`, which
// downloads the package and checks it against the source's signed metadata before reading it.
// Views read this; none sees the socket.
//
// As for a file (pluginInstall.ts), the plan id is never in a URL: the view's address names the
// source and the plugin, and opening it asks for a plan. One plan at a time: asking again (another
// plugin, Try again) replaces it, and a late answer to an older ask is dropped.

import type { InstallRefusalData } from "@bindings/InstallRefusalData";
import type { PluginSourcePlanResult } from "@bindings/PluginSourcePlanResult";
import { createSignal, type Accessor } from "solid-js";
import { installRefusalOf } from "../api/installErrorData";
import { sourceRefusalOf } from "../api/sourcesWire";
import { connection, messageOf } from "./client";
import type { SourcePlugin } from "./routes";

export type SourceInstallState =
  | { status: "idle" }
  /** `plugin.sourcePlan` runs: the package is downloaded and checked (no progress is sent). */
  | { status: "downloading"; from: SourcePlugin }
  | { status: "ready"; from: SourcePlugin; result: PluginSourcePlanResult }
  /**
   * `refusal`: the server's reason when it gave one in full; `unknownSource` when the source is
   * not saved (any more); else `message` says what failed.
   */
  | { status: "refused"; from: SourcePlugin; refusal: InstallRefusalData | null; unknownSource: boolean; message: string };

/** What a `plugin.sourcePlan` failure becomes. Pure, so tested without a socket. */
export function refusedState(from: SourcePlugin, error: unknown): SourceInstallState {
  const source = sourceRefusalOf(error);
  return {
    status: "refused",
    from,
    refusal: installRefusalOf(error),
    unknownSource: source?.reason === "unknown-source",
    message: messageOf(error),
  };
}

/** Whether a state is about `from`: the view of another plugin ignores it. */
export function isFor(state: SourceInstallState, from: SourcePlugin): boolean {
  return state.status !== "idle" && state.from.source === from.source && state.from.plugin === from.plugin;
}

/** Whether a refusal is the source's own problem (its row in Advanced › Sources says more). */
export function isSourceProblem(refusal: InstallRefusalData | null): boolean {
  switch (refusal?.reason) {
    case "source-off":
    case "source-not-configured":
    case "source-unreachable":
    case "source-expired":
    case "source-untrusted":
      return true;
    default:
      return false;
  }
}

/** One plan's state and what changes it: the install view's, or an add-plugin card's own. */
export interface SourceInstall {
  state: Accessor<SourceInstallState>;
  /** Downloads `from`'s package (its offered version) and keeps the plan, or why it was refused. */
  prepare: (from: SourcePlugin) => Promise<void>;
  /** The plan shown has expired (its time passed, or the server said `plan-expired`). */
  expire: () => void;
  /** The plan is done with (installed, or the view left). */
  forget: () => void;
}

/**
 * A plan's state of its own: the install view keeps one for the whole shell (below), each
 * add-plugin card of a plugin not installed yet keeps its own, so neither drops the other's.
 */
export function createSourceInstall(): SourceInstall {
  const [state, setState] = createSignal<SourceInstallState>({ status: "idle" });
  /** Bumped by each ask, so an older plan's late answer never replaces a newer one. */
  let ticket = 0;
  const prepare = async (from: SourcePlugin): Promise<void> => {
    ticket += 1;
    const mine = ticket;
    setState({ status: "downloading", from });
    try {
      const result = await connection.request("plugin.sourcePlan", { source: from.source, plugin: from.plugin });
      if (mine === ticket) setState({ status: "ready", from, result });
    } catch (error: unknown) {
      if (mine === ticket) setState(refusedState(from, error));
    }
  };
  const expire = () => {
    const s = state();
    if (s.status !== "ready") return;
    ticket += 1;
    setState({ status: "refused", from: s.from, refusal: { reason: "plan-expired" }, unknownSource: false, message: "" });
  };
  const forget = () => {
    ticket += 1;
    setState({ status: "idle" });
  };
  return { state, prepare, expire, forget };
}

const shared = createSourceInstall();

/** The plan the source's install view shows. */
export const sourceInstallState = shared.state;
/** Downloads `from`'s package for the install view. */
export const prepareSourceInstall = shared.prepare;
/** The install view's plan has expired. */
export const expireSourceInstall = shared.expire;
/** The install view's plan is done with. */
export const forgetSourceInstall = shared.forget;

/**
 * Whether the view asks for the plan again by itself: it shows a refusal for the source’s problem
 * and the source has just become healthy (a check in the background). Only on a change, so a
 * refusal while the row still says healthy never asks in a loop. Try again needs no check first:
 * `plugin.sourcePlan` re-checks a source recorded with a problem itself (D19).
 */
export function shouldAskAgain(refusedForSource: boolean, becameHealthy: boolean): boolean {
  return refusedForSource && becameHealthy;
}
