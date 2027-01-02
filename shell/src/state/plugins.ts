// The workspace's plugins (`workspace/<slug>/plugins`), what they lend the shell, and the calls
// their views make. Views read these; none of them sees the socket.

import type { AddPlan } from "@bindings/AddPlan";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginReloadResult } from "@bindings/PluginReloadResult";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { SettingsPage } from "@bindings/SettingsPage";
import { isFreshToastId } from "@papote/plugin";
import { createMemo, type Accessor } from "solid-js";
import type { TopicState } from "../api/topics";
import { pluginRemoved } from "./pluginRemoval";
import { openFile } from "../plugins/contributions";
import { stopFrames } from "./frames";
import { HostCalls } from "../plugins/hostCalls";
import { ViewEvents, type FeedSink, type ViewEventTarget } from "../plugins/viewEvents";
import { NO_FACTS, type ShellFacts } from "../plugins/when";
import type { RuntimeDeps, WorkerLike } from "../plugins/runtime";
import type { PageDeps, WindowError } from "../plugins/pageRuntime";
import { reasonOf } from "../plugins/runtimeErrors";
import { isRecord } from "../api/patch";
import { nativeAttachShadow } from "../api/guard";
import { preludeUrl, withPrelude } from "../plugins/workerPrelude";
import { backgroundTracker } from "./backgroundTrack";
import { connection, useTopic } from "./client";
import { bmt } from "./browserModeStrings";
import { pageCodeAllowed } from "./pageCode";
import { notePluginCodeRan } from "./pageViews";
import { serverIsRemote } from "./remoteServer";
import { forgetAssets } from "./pluginDetails";
import { createPromiseCache } from "./promiseCache";
import { bumpReload } from "./reloadCount";
import { route } from "./router";
import { toasts } from "./toasts";
import { viewAskDeps, viewAutomationDeps, viewStateDeps } from "./viewAsks";

export { fenceOwners, type FenceOwner } from "../plugins/fences";
export { cardViewOf, pluginList, pluginTabs, statusItems, tabAt, tabWentAway, pluginGoneFrom, type PluginStatus, type PluginTab, type StatusPlace } from "../plugins/slots";
export {
  commandList,
  linkOwners,
  menuBlocks,
  openPane,
  pickViewer,
  rightPanes,
  searchProviders,
  tabPanes,
  viewersFor,
  type MenuBlock,
  type MenuItem,
  type PluginCommand,
  type PluginPane,
  type SearchProvider,
  type ViewerChoice,
} from "../plugins/contributions";

/**
 * What `when` is evaluated against where the address stands: the open file is the sub-path of
 * the shown tab when Files (the owner of `file:` links) lends it (plugins/contributions.ts).
 * Reads the route: call it in a tracking scope. With `workspace` (the workspace `snapshot` is
 * of, when it may not be the one on screen): no facts while the address stands in another.
 */
export function workFacts(snapshot: PluginsSnapshot | undefined, workspace?: string): ShellFacts {
  const r = route();
  if (r.name !== "workspace" || r.tab === null || (workspace !== undefined && r.slug !== workspace)) return NO_FACTS;
  return { file: openFile(snapshot, r.tab.toLowerCase(), r.path) };
}

/** `workFacts` as a memo that changes only when a fact does, so what depends on it is not redrawn at each move of the address. */
export function useWorkFacts(snapshot: Accessor<PluginsSnapshot | undefined>): Accessor<ShellFacts> {
  return createMemo(() => workFacts(snapshot()), NO_FACTS, { equals: (a, b) => a.file === b.file });
}

/** Calls `handler` on `plugin`'s backend in `workspace` (`plugin.call`), answering its value. */
export async function callPlugin(workspace: string, plugin: string, handler: string, args: Record<string, unknown>): Promise<unknown> {
  return (await connection.request("plugin.call", { workspace, plugin, handler, args })).value;
}

export function usePlugins(slug: Accessor<string | null>): Accessor<TopicState<PluginsSnapshot>> {
  return useTopic<PluginsSnapshot>(() => {
    const s = slug();
    return s === null ? null : `workspace/${s}/plugins`;
  });
}

/** The running views, so each `plugin.event` reaches its plugin's views in its workspace. */
const viewEvents = new ViewEvents();
connection.onPluginEvent((event) => { viewEvents.deliver(event); });

/** Lists a running view for its plugin's events; call what it returns when the view goes. */
export function listenToViewEvents(workspace: string, plugin: string, view: ViewEventTarget): () => void {
  return viewEvents.add(workspace, plugin, view);
}

/** Routes a plugin's view event `name` in `workspace` to the log store (a `ui-log`'s `feed`), not to its views. */
export function routeFeed(workspace: string, plugin: string, name: string, sink: FeedSink): void {
  viewEvents.setFeed(workspace, plugin, name, sink);
}

/**
 * Tells a plugin's own running views in `workspace` something the shell saw: an `event` command
 * run (wiki: Plugin manifest, "global and event commands"). The same route as a backend's
 * `plugin.event`, so a view hears both alike; no other plugin's view hears it.
 */
export function deliverViewEvent(workspace: string, plugin: string, name: string, data: unknown): void {
  viewEvents.deliver({ workspace, plugin, name, data });
}

export { reloadsOf } from "./reloadCount";

/**
 * A plugin was read again, from this window or another: its cached view sources and images go in
 * every workspace, then its open views (tabs, panes, hosted slots, viewers, cards) load again.
 */
export function pluginReloaded(plugin: string): void {
  forgetViewsEverywhere(plugin);
  forgetAssets(plugin);
  bumpReload(plugin);
}
connection.onPluginReloaded(({ plugin }) => { pluginReloaded(plugin); });

// Actions.

/**
 * Reads the plugin's `plugin.json` again and restarts it everywhere it is added (Reload of a
 * source). `key` is an id or a refused folder's `folder:<name>`. The views reload on the
 * `plugin.reloaded` that follows; the answer says what is new beyond each workspace's grant.
 */
export function reloadPlugin(key: string): Promise<PluginReloadResult> {
  return connection.request("plugin.reload", { plugin: key });
}

/**
 * Grants in `workspace` exactly `permissions`, as `reloadPlugin` answered and the person confirmed,
 * but for the new items they left unticked (`declined`): those are not granted.
 */
export async function grantNewPermissions(workspace: string, plugin: string, permissions: PluginPermissions, declined: readonly string[] = []): Promise<void> {
  await connection.request("plugin.grantNew", { workspace, plugin, permissions, ...(declined.length > 0 ? { declined: [...declined] } : {}) });
}

/** Kills the plugin's process if any and starts it again: Reload on a failed plugin. */
export async function restartPlugin(workspace: string, plugin: string): Promise<void> {
  forgetViews(workspace, plugin);
  await connection.request("plugin.restart", { workspace, plugin });
}

/** What adding `plugin` to `workspace` would add and grant, requirements first; changes nothing. */
export async function planAdd(workspace: string, plugin: string): Promise<AddPlan> {
  return (await connection.request("plugin.addPlan", { workspace, plugin })).plan;
}

/**
 * Adds `plugin` and its missing requirements to `workspace`, granting all they ask for, as
 * `plan` (the one `planAdd` answered and the person confirmed) shows; answers the ids added. The
 * topic gets `set ["plugins", id]` for each. Refused `-32002` `changed` when the plan is stale.
 */
export async function addPlugin(workspace: string, plugin: string, plan: AddPlan): Promise<string[]> {
  const result = await connection.request("plugin.add", { workspace, plugin, plan });
  for (const id of result.added) forgetViews(workspace, id);
  return result.added;
}

/** Removes `plugin` from `workspace` and stops it there; its views are forgotten, so a later Add loads them afresh. */
export async function removePlugin(workspace: string, plugin: string): Promise<void> {
  await connection.request("plugin.remove", { workspace, plugin });
  forgetViews(workspace, plugin);
  pluginRemoved(workspace, plugin);
  viewEvents.dropFeeds(workspace, plugin);
}

/**
 * View sources, fetched once per workspace, plugin and path; Reload fetches again, and so does a
 * reconnection: the server may have restarted with a plugin changed on disk, and no
 * `plugin.reloaded` says so.
 */
const sources = createPromiseCache<string>({ forgetOn: (clear) => { connection.onReady(clear); } });

function sourceKey(workspace: string, plugin: string, path: string): string {
  return `${workspace}\n${plugin}\n${path}`;
}

function loadView(workspace: string, plugin: string, path: string): Promise<string> {
  return sources.get(sourceKey(workspace, plugin, path), () =>
    connection.request("plugin.view", { workspace, plugin, path }).then((r) => r.source));
}

/**
 * A file of a power plugin's `ui` (a style sheet, its `module`) from `plugin.view`, through the
 * views' source cache: Reload and a reconnection fetch it again, as they do a view.
 */
export function loadUiFile(workspace: string, plugin: string, path: string): Promise<string> {
  // A style sheet is plugin-supplied CSS in the shell's document: not fetched where page code is off.
  if (!pageCodeAllowed()) return Promise.reject(new Error(bmt("code.refused")));
  return loadView(workspace, plugin, path);
}

/** Forgets a plugin's cached view sources, so the next view loads them again. */
export function forgetViews(workspace: string, plugin: string): void {
  sources.forget((key) => key.startsWith(`${workspace}\n${plugin}\n`));
  stopFrames(plugin, workspace);
}

/** Forgets a plugin's cached view sources in every workspace: it was read again (`plugin.reloaded`). */
export function forgetViewsEverywhere(plugin: string): void {
  sources.forget((key) => key.split("\n")[1] === plugin);
  stopFrames(plugin);
}

/**
 * Runs a module's source in a Web Worker from a Blob URL, freed when the worker stops. Its first
 * line imports the prelude, which runs before the view: the view loses the network and the storage
 * it would share with every other view (plugins/workerPrelude.ts).
 */
function spawnWorker(source: string, name: string): WorkerLike {
  const url = URL.createObjectURL(new Blob([withPrelude(source, preludeUrl(location.href, import.meta.env.BASE_URL))], { type: "text/javascript" }));
  const worker = new Worker(url, { type: "module", name });
  const like: WorkerLike = {
    postMessage: (message) => { worker.postMessage(message); },
    terminate: () => {
      worker.terminate();
      URL.revokeObjectURL(url);
    },
    onmessage: null,
    onerror: null,
  };
  worker.onmessage = (event: MessageEvent<unknown>) => like.onmessage?.({ data: event.data });
  worker.onerror = (event) => {
    event.preventDefault();
    like.onerror?.({ message: event.message });
  };
  // A message the page cannot clone is the view's fault too.
  worker.onmessageerror = () => like.onerror?.({ message: "a message could not be read" });
  return like;
}

/**
 * What a view's runtime needs, bound to one plugin's view in one workspace; `pluginName` signs its toasts.
 * `view` (`"<slot>:<id>"`) comes from the shell's props only and rides each `plugin.call`: the core gives the
 * person's browser page to a view the manifest marks `actsForPerson`. A worker message never sets it.
 */
export function viewDeps(workspace: string, plugin: string, path: string, view: string, pluginName: string = plugin): RuntimeDeps {
  /** The view's toasts are told apart from other views' by this. */
  const owner = {};
  /** What a toast's id is shared in: the plugin's views in this workspace (as JSON, so no two pairs make the same text). */
  const toastScope = JSON.stringify([workspace, plugin]);
  /** The calls to Papote itself (`papote:watch`, `papote:reveal`, `papote:background.*`), apart from the plugin's handlers. */
  const host = new HostCalls(
    {
      watch: (params) => connection.request("fs.watch", params),
      unwatch: (params) => connection.request("fs.unwatch", params),
      reveal: (params) => connection.request("plugin.reveal", params),
      phone: (method, params) => connection.request(method, params),
      remote: serverIsRemote,
    },
    workspace,
    plugin,
    backgroundTracker,
  );
  return {
    load: () => loadView(workspace, plugin, path),
    spawn: (source) => spawnWorker(source, `${plugin}:${path}`),
    // With `onProgress` (the view's `call` asked for it): `progress: true`, its reports routed to it by request id.
    call: async (handler, args, onProgress) => {
      if (HostCalls.handles(handler)) return host.call(handler, args);
      const params = { workspace, plugin, view, handler, args };
      return (await (onProgress ? connection.request("plugin.call", { ...params, progress: true }, { onProgress }) : connection.request("plugin.call", params))).value;
    },
    // An id the author gave replaces the toast any view of the plugin shows under it (a tab and its pane failing on
    // one read: one toast); one the toolkit made (`toast-1`, counted in each view) stays this view's.
    toast: (toast, act) => {
      const key = toast.id ?? null;
      toasts.pushView(owner, key, pluginName, toast, act, key === null || isFreshToastId(key) ? {} : { scope: toastScope });
    },
    endToasts: () => { toasts.endOwner(owner); host.end(); },
    workspace,
    asks: viewAskDeps(workspace, plugin, pluginName),
    viewState: viewStateDeps(workspace, plugin),
    automation: viewAutomationDeps(workspace, plugin),
  };
}

/**
 * Imports a page view's module from a Blob URL: `script-src 'self' blob:` lets the window run it.
 * Vite must leave the import as it is: the URL exists only at run time.
 */
function importPageModule(url: string): Promise<unknown> {
  // The one place plugin code is imported into the window: refused where page code is off (a remote
  // server, a browser tab), whoever asks.
  if (!pageCodeAllowed()) return Promise.reject(new Error(bmt("code.refused")));
  // Marked before the module's first line runs: from here on, the consent layer and the
  // trusted-press rule hold (state/pageViews.ts), for a page view and a `ui` module alike.
  notePluginCodeRan();
  return import(/* @vite-ignore */ url) as Promise<unknown>;
}

/** A Blob URL for a page module's source; none where page code is off. Throws then. */
function pageModuleUrl(source: string): string {
  if (!pageCodeAllowed()) throw new Error(bmt("code.refused"));
  return URL.createObjectURL(new Blob([source], { type: "text/javascript" }));
}

/** The window's errors and unhandled rejections, as the page runtime reads them; answers what stops listening. */
function listenWindowErrors(fn: (error: WindowError) => void): () => void {
  const onError = (event: ErrorEvent) => {
    const stack: unknown = isRecord(event.error) ? event.error.stack : undefined;
    fn({ message: event.message, filename: event.filename, ...(typeof stack === "string" ? { stack } : {}) });
  };
  const onRejection = (event: PromiseRejectionEvent) => {
    const reason: unknown = event.reason;
    const stack: unknown = isRecord(reason) ? reason.stack : undefined;
    fn({ message: reasonOf(reason), ...(typeof stack === "string" ? { stack } : {}) });
  };
  window.addEventListener("error", onError);
  window.addEventListener("unhandledrejection", onRejection);
  return () => {
    window.removeEventListener("error", onError);
    window.removeEventListener("unhandledrejection", onRejection);
  };
}

/**
 * What a page view's runtime needs, bound to one plugin's view in one workspace: the same source
 * cache, calls, toasts and asks as a worker view's (`viewDeps`), its module imported from a Blob URL, its
 * shadow root attached with the function taken at boot (api/guard.ts).
 */
export function pageDeps(workspace: string, plugin: string, path: string, view: string, pluginName: string = plugin): PageDeps {
  const worker = viewDeps(workspace, plugin, path, view, pluginName);
  return {
    load: worker.load,
    call: worker.call,
    ...(worker.toast ? { toast: worker.toast } : {}),
    ...(worker.endToasts ? { endToasts: worker.endToasts } : {}),
    ...(worker.asks ? { asks: worker.asks } : {}),
    workspace,
    plugin,
    moduleUrl: pageModuleUrl,
    revokeUrl: (url) => { URL.revokeObjectURL(url); },
    importModule: importPageModule,
    listenErrors: listenWindowErrors,
    attachShadow: (host) => nativeAttachShadow(host, { mode: "open" }),
  };
}

/** A plugin's settings page in `workspace`: its schema and its settings now (`plugin.settings`). */
export function loadPluginSettings(workspace: string, plugin: string): Promise<SettingsPage> {
  return connection.request("plugin.settings", { workspace, plugin });
}

/**
 * Saves one setting from the form; refused `-32602` with the schema's complaint. `grant`: the person
 * accepted the item a `needs-grant` refusal named (a machine folder setting). Answers the page.
 */
export function savePluginSetting(workspace: string, plugin: string, key: string, value: unknown, grant = false): Promise<SettingsPage> {
  return connection.request("plugin.settings.set", { workspace, plugin, key, value, ...(grant ? { grant: true } : {}) });
}

/** One setting back to its default (Reset to default). Answers the page. */
export function resetPluginSetting(workspace: string, plugin: string, key: string): Promise<SettingsPage> {
  return connection.request("plugin.settings.reset", { workspace, plugin, key });
}

/** Approves a `sensitive` value the settings file holds, as the page showed it. Answers the page. */
export function approvePluginSetting(workspace: string, plugin: string, key: string, value: unknown): Promise<SettingsPage> {
  return connection.request("plugin.settings.approve", { workspace, plugin, key, value });
}
