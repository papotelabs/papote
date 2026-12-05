// The store page's calls: `plugin.details` for a plugin, `plugin.asset` for its images. Views read
// these through resources; none of them sees the socket.

import type { PluginDetails } from "@bindings/PluginDetails";
import { createResource, type Accessor } from "solid-js";
import { RpcFailure } from "../api/rpc";
import { connection, messageOf } from "./client";
import { installsOf, reloadsOf } from "./reloadCount";
import { failureOf, imageDataUrl, type DetailsFailure } from "./storePage";

export type DetailsState =
  | { status: "loading" }
  | { status: "ready"; details: PluginDetails }
  | { status: "error"; failure: DetailsFailure; message: string };

/**
 * A plugin's details while the calling component lives; asked again when the id or the workspace
 * changes, when the plugin is read again (`plugin.reloaded`) or its installed version changes (`plugin.installedChanged`), or by `retry`. With a workspace, `programChecks` says how its programs stood there.
 */
export function usePluginDetails(plugin: Accessor<string>, workspace: Accessor<string | null> = () => null): { state: Accessor<DetailsState>; retry: () => void } {
  const source = () => ({ id: plugin(), workspace: workspace(), reloads: reloadsOf(plugin()) + installsOf(plugin()) });
  const [details, { refetch }] = createResource(source, async ({ id, workspace: ws }): Promise<DetailsState> => {
    try {
      const result = await connection.request("plugin.details", ws === null ? { plugin: id } : { plugin: id, workspace: ws });
      return { status: "ready", details: result.details };
    } catch (error: unknown) {
      const code = error instanceof RpcFailure ? error.code : null;
      return { status: "error", failure: failureOf(code), message: messageOf(error) };
    }
  });
  return {
    // While a reload reads it again, the page keeps showing what it had of the same plugin.
    state: () => {
      const shown = details.latest;
      if (!details.loading) return shown ?? { status: "loading" };
      return shown?.status === "ready" && shown.details.id === plugin() ? shown : { status: "loading" };
    },
    retry: () => { void refetch(); },
  };
}

/** Images kept, newest last; the oldest goes past this many. */
const MAX_CACHED = 48;
/** Data URLs by plugin and path, shared by the cards and the store page. A failure is not kept. */
const assets = new Map<string, Promise<string | null>>();

function loadAsset(plugin: string, path: string): Promise<string | null> {
  const key = `${plugin}\n${path}`;
  const cached = assets.get(key);
  if (cached) {
    // Most recently used goes last.
    assets.delete(key);
    assets.set(key, cached);
    return cached;
  }
  const loading = connection.request("plugin.asset", { plugin, path }).then((r) => imageDataUrl(r));
  loading.then((url) => { if (url === null) assets.delete(key); }, () => { assets.delete(key); });
  assets.set(key, loading);
  while (assets.size > MAX_CACHED) {
    const oldest = assets.keys().next();
    if (oldest.done) break;
    assets.delete(oldest.value);
  }
  return loading;
}

/** Forgets a plugin's images: it was read again, and its logo may have changed. */
export function forgetAssets(plugin: string): void {
  for (const key of assets.keys()) {
    if (key.startsWith(`${plugin}\n`)) assets.delete(key);
  }
}

export type AssetState = { status: "none" } | { status: "loading" } | { status: "ready"; url: string } | { status: "failed" };

/**
 * One declared image of a plugin as a `data:` URL for `<img>`; `none` when there is no path. The
 * page never puts an SVG inline: an `<img>` runs none of its scripts.
 */
export function usePluginAsset(plugin: Accessor<string>, path: Accessor<string | null | undefined>): Accessor<AssetState> {
  const source = () => {
    const p = path();
    // A reload forgets the plugin's images (forgetAssets): asked again, for the file may have changed.
    return p ? { plugin: plugin(), path: p, reloads: reloadsOf(plugin()) + installsOf(plugin()) } : false;
  };
  const [asset] = createResource(source, async (s): Promise<AssetState> => {
    try {
      const url = await loadAsset(s.plugin, s.path);
      return url === null ? { status: "failed" } : { status: "ready", url };
    } catch {
      return { status: "failed" };
    }
  });
  return () => {
    if (!path()) return { status: "none" };
    if (asset.loading) return { status: "loading" };
    return asset() ?? { status: "loading" };
  };
}
