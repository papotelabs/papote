// The plugins the saved sources offer (wiki: Updates and distribution › Priority, shadowing and the
// card; "As built: the remote listing"): read with `plugin.remoteList`, read again on each
// `plugin.sourcesChanged` (a check ended, a source changed), each `plugin.installedChanged` (an
// install, an Undo, an uninstall) and after a reconnect. Views read this store; none sees the
// socket. Also their logos, through `plugin.remoteLogo`, kept as `data:` URLs like `plugin.asset`'s.

import type { RemotePlugin } from "@bindings/RemotePlugin";
import { createResource, type Accessor } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { connection, messageOf } from "./client";
import { noteDisabled, onFlagsChanged, remoteOn } from "./experimental";
import { sourcesState } from "./pluginSources";
import { isOnThisComputer } from "./sourceRows";
import { imageDataUrl } from "./storePage";

export type RemoteLoad = { status: "loading" } | { status: "ready" } | { status: "error"; message: string };

export interface RemoteState {
  load: RemoteLoad;
  /** Every plugin listed, by id, as the server merged them. */
  plugins: RemotePlugin[];
}

const [state, setState] = createStore<RemoteState>({ load: { status: "loading" }, plugins: [] });
export { state as remoteState };

/** A list was read once: a later failure keeps it, stale until the next read, and says so. */
let shown = false;
/** Bumped by each read, so an older answer never replaces a newer one. */
let ticket = 0;

/** The server refuses the listing (flag turned off under us): nothing listed. */
function clearRemote(): void {
  setState({ plugins: [], load: { status: "ready" } });
  shown = false;
}

/** Reads the listing again; with Remote marketplace off the server lists offline exports only. */
export async function loadRemote(): Promise<void> {
  ticket += 1;
  const mine = ticket;
  if (!shown) setState("load", { status: "loading" });
  try {
    const result = await connection.request("plugin.remoteList", {});
    if (mine !== ticket) return;
    setState("plugins", reconcile(result.plugins, { key: "id" }));
    setState("load", { status: "ready" });
    shown = true;
  } catch (error: unknown) {
    if (noteDisabled(error)) {
      if (mine === ticket) clearRemote();
      return;
    }
    if (mine === ticket) setState("load", { status: "error", message: messageOf(error) });
  }
}

let watchers = 0;
let unwatch: (() => void) | null = null;

/**
 * Keeps the listing current while a view shows it: reads now, and again on each change the
 * server announces and after a reconnect. Returns the view's cleanup.
 */
export function watchRemote(): () => void {
  watchers += 1;
  if (watchers === 1) {
    const offSources = connection.onPluginSourcesChanged(() => void loadRemote());
    const offInstalled = connection.onPluginInstalledChanged(() => void loadRemote());
    const offReady = connection.onReady(() => void loadRemote());
    const offFlags = onFlagsChanged((_, changed) => { if (changed.includes("remoteMarketplace")) void loadRemote(); });
    unwatch = () => { offSources(); offInstalled(); offReady(); offFlags(); };
  }
  void loadRemote();
  return () => {
    watchers -= 1;
    if (watchers === 0) {
      unwatch?.();
      unwatch = null;
    }
  };
}

/** The listed plugin of `id`, if a source offers it. */
export function remoteOf(id: string): RemotePlugin | null {
  return state.plugins.find((p) => p.id === id) ?? null;
}

/** Logos kept, newest last; the oldest goes past this many. */
const MAX_LOGOS = 64;
/** Data URLs by source, plugin and version (a version's logo never changes: packages are immutable). */
const logos = new Map<string, Promise<string | null>>();

function loadLogo(source: string, plugin: string, version: string): Promise<string | null> {
  // Off, only an offline export's logo is asked for: the server refuses a network source's.
  if (!remoteOn() && !isOnThisComputer(sourcesState.sources.find((s) => s.id === source)?.kind)) return Promise.resolve(null);
  const key = `${source}\n${plugin}\n${version}`;
  const cached = logos.get(key);
  if (cached) {
    logos.delete(key);
    logos.set(key, cached);
    return cached;
  }
  const loading = connection
    .request("plugin.remoteLogo", { source, plugin, version })
    .then((r) => (r === null ? null : imageDataUrl(r)));
  // A failure or none is asked again next time: the source may be reachable then.
  loading.then((url) => { if (url === null) logos.delete(key); }, () => { logos.delete(key); });
  logos.set(key, loading);
  while (logos.size > MAX_LOGOS) {
    const oldest = logos.keys().next();
    if (oldest.done) break;
    logos.delete(oldest.value);
  }
  return loading;
}

/** What a listed version's logo is: none to ask for, being read, or its `data:` URL (null: the letter). */
export type RemoteLogo = { status: "none" } | { status: "loading" } | { status: "ready"; url: string | null };

/** The logo of the version a source lists, when it has one (`hasLogo`). */
export function useRemoteLogo(
  of: Accessor<{ source: string; plugin: string; version: string; hasLogo: boolean } | null>,
): Accessor<RemoteLogo> {
  const key = () => {
    const o = of();
    return o !== null && o.hasLogo ? { source: o.source, plugin: o.plugin, version: o.version } : false;
  };
  const [logo] = createResource(key, async (k): Promise<string | null> => {
    try {
      return await loadLogo(k.source, k.plugin, k.version);
    } catch {
      return null;
    }
  });
  return () => {
    if (key() === false) return { status: "none" };
    if (logo.loading) return { status: "loading" };
    return { status: "ready", url: logo() ?? null };
  };
}
