// The plugins the saved sources offer (wiki: Updates and distribution › Priority, shadowing and the
// card; "As built: the remote listing"): read with `plugin.remoteList`, read again on each
// `plugin.sourcesChanged` (a check ended, a source changed), each `plugin.installedChanged` (an
// install, an Undo, an uninstall) and after a reconnect. Views read this store; none sees the
// socket. Also their logos, through `plugin.remoteLogo`, kept as `data:` URLs like `plugin.asset`'s.

import type { RemotePlugin } from "@bindings/RemotePlugin";
import { createResource, type Accessor } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { connection } from "./client";
import { onFlagsChanged, remoteOn } from "./experimental";
import { createListLoad, type ListLoad } from "./pluginListLoad";
import { sourcesState } from "./pluginSources";
import { createPromiseCache } from "./promiseCache";
import { isOnThisComputer } from "./sourceRows";
import { imageDataUrl } from "../plugins/imageData";

export type RemoteLoad = ListLoad;

export interface RemoteState {
  load: RemoteLoad;
  /** Every plugin listed, by id, as the server merged them. */
  plugins: RemotePlugin[];
}

const [state, setState] = createStore<RemoteState>({ load: { status: "loading" }, plugins: [] });
export { state as remoteState };

// A later failure keeps the list, stale until the next read, and says so.
const listing = createListLoad({
  request: () => connection.request("plugin.remoteList", {}),
  take: (result) => { setState("plugins", reconcile(result.plugins, { key: "id" })); },
  // The server refuses the listing (flag turned off under us): nothing listed.
  clear: () => { setState({ plugins: [], load: { status: "ready" } }); },
  setLoad: (load) => { setState("load", load); },
  failureWhenShown: "say",
  listen: (reload) => {
    const offs = [
      connection.onPluginSourcesChanged(reload),
      connection.onPluginInstalledChanged(reload),
      connection.onReady(reload),
      onFlagsChanged((_, changed) => { if (changed.includes("remoteMarketplace")) reload(); }),
    ];
    return () => { for (const off of offs) off(); };
  },
});

/** Reads the listing again; with Remote marketplace off the server lists offline exports only. */
export const loadRemote = listing.load;

/**
 * Keeps the listing current while a view shows it: reads now, and again on each change the
 * server announces and after a reconnect. Returns the view's cleanup.
 */
export const watchRemote = listing.watch;

/** The listed plugin of `id`, if a source offers it. */
export function remoteOf(id: string): RemotePlugin | null {
  return state.plugins.find((p) => p.id === id) ?? null;
}

/** Whether the listing says Papote's team reviewed `id` as `source` offers it (never from another source). */
export function reviewedOf(id: string, source: string): boolean {
  const r = remoteOf(id);
  return r !== null && r.source === source && r.reviewed === true;
}

/** Logos kept, newest last; the oldest goes past this many. */
const MAX_LOGOS = 64;
/** Data URLs by source, plugin and version (a version's logo never changes: packages are immutable). */
// A failure or none is asked again next time: the source may be reachable then.
const logos = createPromiseCache<string | null>({ max: MAX_LOGOS, keep: (url) => url !== null });

function loadLogo(source: string, plugin: string, version: string): Promise<string | null> {
  // Off, only an offline export's logo is asked for: the server refuses a network source's.
  if (!remoteOn() && !isOnThisComputer(sourcesState.sources.find((s) => s.id === source)?.kind)) return Promise.resolve(null);
  return logos.get(`${source}\n${plugin}\n${version}`, () => connection
    .request("plugin.remoteLogo", { source, plugin, version })
    .then((r) => (r === null ? null : imageDataUrl(r))));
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
