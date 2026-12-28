// Settings › Experimental's flags (wiki: Settings › Experimental): `experimental.get` read at start,
// again on each `experimental.changed` (sent to every connection, the sender included) and after a
// reconnect, in the pattern of pluginUpdates.ts; `experimental.set` turns one on or off. Views read
// this store and the gates below; none sees the socket.
//
// Each flag is off until it has been read: a feature never flashes in before the server says it is
// on. The stores of a gated feature (pluginSources.ts, remotePlugins.ts, pluginUpdates.ts, Papote's
// own updates) ask the gates before calling, and read again when a flag changes (`onFlagsChanged`).
// A gated call that still meets `-32008` turns its flag off here (`noteDisabled`): it is "off", not
// an error, and the server's `experimental.changed` brings the truth anyway.

import type { ExperimentalFlag } from "@bindings/ExperimentalFlag";
import type { ExperimentalFlags } from "@bindings/ExperimentalFlags";
import { untrack } from "solid-js";
import { createStore } from "solid-js/store";
import { EXPERIMENTAL_FLAGS, featureDisabledOf } from "../api/experimentalWire";
import { connection, messageOf } from "./client";
import { latestAnswer } from "./latest";
import type { PageGates } from "./settingsCategories";

export type FlagsLoad = { status: "loading" } | { status: "ready" } | { status: "error"; message: string };

export interface ExperimentalState {
  load: FlagsLoad;
  flags: ExperimentalFlags;
  /** The flags with an `experimental.set` under way. */
  saving: Partial<Record<ExperimentalFlag, boolean>>;
  /** A flag's last failed set, in words; its toggle stays as it was. */
  errors: Partial<Record<ExperimentalFlag, string>>;
}

/** Both off: every feature stays hidden until the server says otherwise. */
export const FLAGS_OFF: ExperimentalFlags = { remoteMarketplace: false, updates: false };

const [state, setState] = createStore<ExperimentalState>({ load: { status: "loading" }, flags: { ...FLAGS_OFF }, saving: {}, errors: {} });
export { state as experimental };

/** Remote sources, their listing, installing from one and the source notices. */
export const remoteOn = (): boolean => state.flags.remoteMarketplace;
/** Papote's own updates: the General card and Advanced, the toast, the gear's dot. */
export const updatesOn = (): boolean => state.flags.updates;
/** Plugins whose manifest says `experimental`: listed, marked, in the Marketplace. */
export const experimentalPluginsOn = (): boolean => state.flags.experimentalPlugins === true;
/** The links to outside MCP servers: Experimental › MCP servers in the Settings list. Off, the saved servers stay but none is connected. */
export const mcpServersOn = (): boolean => state.flags.mcpServers === true;
/** The accounts at Google, Microsoft and Meta: Security › Connected accounts in the Settings list. Off, the saved accounts stay. */
export const connectedAccountsOn = (): boolean => state.flags.connectedAccounts === true;
/** The Remote backend section of Settings › General (desktop app). Off, a saved remote stays saved. */
export const remoteBackendOn = (): boolean => state.flags.remoteBackend === true;
/** What decides which Settings pages the list shows, as the flags say now. */
export const pageGates = (): PageGates => ({ mcpServers: mcpServersOn(), connectedAccounts: connectedAccountsOn() });
/** Plugin updates need only Updates: their sources are checked whatever Remote marketplace says. */
export const pluginUpdatesOn = (): boolean => pluginUpdatesAllowed(state.flags);

/** Whether plugin updates are on under `flags`. Pure. */
export function pluginUpdatesAllowed(flags: ExperimentalFlags): boolean {
  return flags.updates;
}

/** The flags whose value differs between `before` and `now`. Pure. */
export function changedFlags(before: ExperimentalFlags, now: ExperimentalFlags): ExperimentalFlag[] {
  // A flag an older server does not send reads as off, so absent and false are the same.
  return EXPERIMENTAL_FLAGS.filter((f) => (before[f] ?? false) !== (now[f] ?? false));
}

type FlagsHandler = (now: ExperimentalFlags, changed: readonly ExperimentalFlag[]) => void;
const handlers = new Set<FlagsHandler>();

/** Calls `handler` after each change of a flag, with the flags now and which changed. Returns the stop. */
export function onFlagsChanged(handler: FlagsHandler): () => void {
  handlers.add(handler);
  return () => handlers.delete(handler);
}

/** Keeps `flags` as the flags now, and tells the handlers when one changed. */
export function takeFlags(flags: ExperimentalFlags): void {
  const changed = changedFlags(state.flags, flags);
  setState({ flags: { ...flags }, load: { status: "ready" } });
  if (changed.length === 0) return;
  const now = { ...flags };
  for (const handler of [...handlers]) handler(now, changed);
}

/**
 * Whether `error` is a `-32008` refusal: then its flag is taken as off, and the caller treats the
 * call as answered empty rather than failed.
 */
export function noteDisabled(error: unknown): boolean {
  const flag = featureDisabledOf(error);
  if (flag === null) return false;
  if (state.flags[flag]) takeFlags({ ...state.flags, [flag]: false });
  return true;
}

/** Each read and set, and each notice: an older answer never replaces a newer one. */
const flagsAnswer = latestAnswer();

/** Reads the flags again. A failure keeps the flags held (off until first read) and says so. */
export async function loadFlags(): Promise<void> {
  await flagsAnswer.run(() => connection.request("experimental.get", {}), takeFlags, (error) => {
    if (untrack(() => state.load.status) !== "ready") setState("load", { status: "error", message: messageOf(error) });
  });
}

/** Turns `flag` on or off. A refusal leaves the flag as it was, with its words on that row. */
export async function setFlag(flag: ExperimentalFlag, enabled: boolean): Promise<void> {
  if (state.saving[flag] === true) return;
  const mine = flagsAnswer.take();
  setState("saving", flag, true);
  setState("errors", flag, undefined);
  try {
    const flags = await connection.request("experimental.set", { flag, enabled });
    if (flagsAnswer.holds(mine)) takeFlags(flags);
  } catch (error: unknown) {
    setState("errors", flag, messageOf(error));
  } finally {
    setState("saving", flag, false);
  }
}

let started = false;

/** Keeps the flags current from now on (main.tsx, once, before the gated stores start). */
export function startExperimental(): void {
  if (started) return;
  started = true;
  connection.onExperimentalChanged(takeNotice);
  connection.onReady(readAgain);
}

/** `experimental.changed`: newer than any answer still on its way. */
function takeNotice(flags: ExperimentalFlags): void {
  flagsAnswer.supersede();
  takeFlags(flags);
}

function readAgain(): void {
  void loadFlags();
}
