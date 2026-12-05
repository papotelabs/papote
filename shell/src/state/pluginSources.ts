// The plugin sources and the plugin update settings (wiki: Updates and distribution › Sources and
// the remote catalogue): read with `plugin.sources`, read again on each `plugin.sourcesChanged`
// and after a reconnect, changed through the `plugin.source*` and `plugin.updateSettings` calls.
// Views read this store; none sees the socket.
//
// Nothing is written into the list on a change: the server's `plugin.sourcesChanged` brings the
// list back as it is, so two windows never disagree. A row's own failure stays on that row.

import type { PluginUpdateSettings } from "@bindings/PluginUpdateSettings";
import type { PluginUpdateSettingsParams } from "@bindings/PluginUpdateSettingsParams";
import type { PluginSourceReloadResult } from "@bindings/PluginSourceReloadResult";
import type { SourceChannel } from "@bindings/SourceChannel";
import type { SourceRefusal } from "@bindings/SourceRefusal";
import type { SourceView } from "@bindings/SourceView";
import { createStore, reconcile } from "solid-js/store";
import { sourceRefusalOf } from "../api/sourcesWire";
import { connection, messageOf } from "./client";
import { noteDisabled, onFlagsChanged, remoteOn } from "./experimental";
import { sx, sxCount } from "./sourceStrings";
import { isOnThisComputer, listText, moveTarget } from "./sourceRows";
import { type Placed, type SourceEdit, placeRefusal } from "./sourceEdit";

export type SourcesLoad = { status: "loading" } | { status: "ready" } | { status: "error"; message: string };

/** What the last removal left: its line, and what could not be cleaned up yet. */
export interface RemovedNote {
  text: string;
  warnings: string[];
}

export interface SourcesState {
  load: SourcesLoad;
  sources: SourceView[];
  updates: PluginUpdateSettings | null;
  /** The sources with a call under way, by id. */
  busy: Record<string, boolean | undefined>;
  /** A row's last failure, by source id. */
  errors: Record<string, string | undefined>;
  removed: RemovedNote | null;
  /** A `plugin.updateSettings` or Check now under way, and its failure. */
  settingsBusy: boolean;
  settingsError: string | null;
  checkStarted: boolean;
}

const initial = (): SourcesState => ({
  load: { status: "loading" },
  sources: [],
  updates: null,
  busy: {},
  errors: {},
  removed: null,
  settingsBusy: false,
  settingsError: null,
  checkStarted: false,
});

/** The sources as the Advanced section shows them. */
const [state, setState] = createStore<SourcesState>(initial());
export { state as sourcesState };

/** A list was read once: a later failure leaves it shown, stale until the next read. */
let shown = false;

/** Bumped by each read, so an older answer never replaces a newer one. */
let ticket = 0;

/** The server refused the read: no source and no update settings. */
function clearSources(): void {
  setState({ sources: [], updates: null, busy: {}, errors: {}, removed: null, load: { status: "ready" } });
  shown = false;
}

/** The sources kept in the list: with Remote marketplace off the server lists the sources on this computer (local folders, offline exports) only; this drops any other. Pure. */
export function visibleSources(sources: readonly SourceView[], remote: boolean): SourceView[] {
  return remote ? [...sources] : sources.filter((s) => isOnThisComputer(s.kind));
}

/** Reads the sources and the update settings again; with Remote marketplace off the server answers the sources on this computer only. */
export async function loadSources(): Promise<void> {
  ticket += 1;
  const mine = ticket;
  if (!shown) setState("load", { status: "loading" });
  try {
    const result = await connection.request("plugin.sources", {});
    if (mine !== ticket) return;
    setState("sources", reconcile(visibleSources(result.sources, remoteOn()), { key: "id" }));
    setState("updates", remoteOn() ? result.updates : null);
    setState("load", { status: "ready" });
    shown = true;
  } catch (error: unknown) {
    if (noteDisabled(error)) {
      if (mine === ticket) clearSources();
      return;
    }
    // A list already shown stays: it is only stale until the next read.
    if (mine === ticket && !shown) setState("load", { status: "error", message: messageOf(error) });
  }
}

let watchers = 0;
let unwatch: (() => void) | null = null;

/**
 * Keeps the store current while a view shows it: reads now, again on each
 * `plugin.sourcesChanged` and after a reconnect. Returns the view's cleanup.
 */
export function watchSources(): () => void {
  watchers += 1;
  if (watchers === 1) {
    const offChanged = connection.onPluginSourcesChanged(() => void loadSources());
    const offReady = connection.onReady(() => void loadSources());
    const offFlags = onFlagsChanged((_, changed) => { if (changed.includes("remoteMarketplace")) void loadSources(); });
    unwatch = () => { offChanged(); offReady(); offFlags(); };
  }
  void loadSources();
  return () => {
    watchers -= 1;
    if (watchers === 0) {
      unwatch?.();
      unwatch = null;
    }
  };
}

/** The words for a refusal, or for any other failure. */
export function sourceErrorText(error: unknown, name: string): string {
  const refusal: SourceRefusal | null = sourceRefusalOf(error);
  if (refusal === null) return sx("err.other", { name, message: messageOf(error) });
  switch (refusal.reason) {
    case "unknown-source":
    case "built-in":
      return sx(`err.${refusal.reason}`);
    case "name-reserved":
      return sx("err.name-reserved", { name: refusal.name });
    case "bad-name":
      return sx("err.bad-name", { message: refusal.message });
    case "badge-needs-confirmation":
    case "badge-not-allowed":
      return sx(`err.${refusal.reason}`, { badge: refusal.badge });
    case "bad-address":
    case "source-unreachable":
    case "not-a-repository":
      return sx(`err.${refusal.reason}`, { message: refusal.message });
    case "root-changed":
      return sx("err.root-changed", { fingerprint: refusal.fingerprint });
    case "duplicate":
      return sx("err.duplicate");
  }
}

async function onSource(view: SourceView, call: () => Promise<unknown>): Promise<boolean> {
  const id = view.id;
  setState("busy", id, true);
  setState("errors", id, undefined);
  try {
    await call();
    return true;
  } catch (error: unknown) {
    setState("errors", id, sourceErrorText(error, view.name));
    if (sourceRefusalOf(error)?.reason === "unknown-source") void loadSources();
    return false;
  } finally {
    setState("busy", id, undefined);
  }
}

/** Turns a source on or off. */
export function setSourceEnabled(view: SourceView, enabled: boolean): Promise<boolean> {
  return onSource(view, () => connection.request("plugin.sourceUpdate", { id: view.id, enabled }));
}

/** Follows a source on another channel. */
export function setSourceChannel(view: SourceView, channel: SourceChannel): Promise<boolean> {
  return onSource(view, () => connection.request("plugin.sourceUpdate", { id: view.id, channel }));
}

/** What `plugin.sourceUpdate` answered an edit: saved, refused, or failed otherwise. */
export type EditOutcome =
  | { kind: "saved" }
  | { kind: "refused"; placed: Placed }
  | { kind: "failed"; message: string };

/**
 * Saves the name and badge of the Edit… dialog. Its refusals are not written on the row: the
 * dialog shows them where placeRefusal puts them, the confirmation of a new badge among them.
 */
export async function editSource(view: SourceView, change: SourceEdit, confirmBadge: boolean): Promise<EditOutcome> {
  const id = view.id;
  setState("busy", id, true);
  setState("errors", id, undefined);
  try {
    await connection.request("plugin.sourceUpdate", { id, ...change, ...(confirmBadge ? { confirmBadge } : {}) });
    return { kind: "saved" };
  } catch (error: unknown) {
    const refusal = sourceRefusalOf(error);
    if (refusal?.reason === "unknown-source") void loadSources();
    if (refusal === null) return { kind: "failed", message: messageOf(error) };
    return { kind: "refused", placed: placeRefusal(refusal, change, sourceErrorText(error, view.name)) };
  } finally {
    setState("busy", id, undefined);
  }
}

/** Moves a source one place up or down; nothing when it cannot go that way. */
export function moveSource(view: SourceView, direction: "up" | "down"): Promise<boolean> {
  const before = moveTarget(state.sources, view.id, direction);
  if (before === undefined) return Promise.resolve(false);
  return onSource(view, () => connection.request("plugin.sourceMove", { id: view.id, before }));
}

/**
 * Removes a source. `names` gives a plugin's name from its id, for the line that says which
 * plugins stay installed.
 */
export function removeSource(view: SourceView, names: (id: string) => string): Promise<boolean> {
  setState("removed", null);
  return onSource(view, async () => {
    const result = await connection.request("plugin.sourceRemove", { id: view.id });
    const kept = result.installedFrom.map(names);
    const text = kept.length === 0
      ? sx("rm.done", { name: view.name })
      : sxCount("rm.doneKept", kept.length, { name: view.name, plugins: listText(kept) });
    setState("removed", { text, warnings: result.warnings.slice(0, 10) });
  });
}

/** Forgets the removal's line. */
export function dismissRemoved(): void {
  setState("removed", null);
}

/**
 * Reload on a local folder's row: the server reads the folder again, adds what is new and rereads
 * what was there. Rejects with the server's refusal (`unknown-source` when it is off or gone,
 * `-32602` when the source is not a local folder). What is new beyond the grants comes back for
 * `plugin.grantNew`.
 */
export function reloadSourceFolder(id: string): Promise<PluginSourceReloadResult> {
  return connection.request("plugin.sourceReload", { id });
}

/** Saves part of the update settings. */
export async function saveUpdateSettings(change: PluginUpdateSettingsParams): Promise<void> {
  setState({ settingsBusy: true, settingsError: null });
  try {
    const updates = await connection.request("plugin.updateSettings", change);
    setState("updates", updates);
  } catch (error: unknown) {
    setState("settingsError", sx("pol.failed", { message: messageOf(error) }));
  } finally {
    setState("settingsBusy", false);
  }
}

/** Check now: reads every enabled source again; each row changes when its check ends. */
export async function checkSourcesNow(): Promise<void> {
  setState({ settingsBusy: true, settingsError: null, checkStarted: false });
  try {
    await connection.request("plugin.sourceCheck", {});
    setState("checkStarted", true);
  } catch (error: unknown) {
    setState("settingsError", sx("err.other", { name: sx("src.title"), message: messageOf(error) }));
  } finally {
    setState("settingsBusy", false);
  }
}
