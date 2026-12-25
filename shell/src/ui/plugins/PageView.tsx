// A power plugin's page view in one slot (`"runtime": "page"`, wiki: Plugin sandbox › The page runtime): its
// module mounted into a `<papote-view>` host in Papote's own window, told of its context, size,
// theme, locale and visibility as a worker view is, and its failure shown in place with Reload,
// the same line as a worker view's. RemoteView draws one only for a plugin whose grant records
// `power`, and never in safe mode.

import { Match, Show, Switch, createEffect, createMemo, createSignal, onCleanup, onMount, untrack } from "solid-js";
import type { PageFrameOptions } from "@papote/plugin/page";
import { cx } from "../lib/native";
import { frameGrantOf, planFrame } from "../../plugins/frameOrigin";
import { PageRuntime } from "../../plugins/pageRuntime";
import type { NavigateMessage } from "../../plugins/protocol";
import type { ViewEnvironment } from "../../plugins/runtime";
import { viewWorkspaceOf } from "../../plugins/viewWorkspace";
import { workspaces } from "../../state/client";
import { currentLocale } from "../../state/locale";
import { viewWorktree } from "../../state/router";
import { pageViewMounted } from "../../state/pageViews";
import { pluginHost } from "../../state/pluginHosts";
import { forgetViews, listenToViewEvents, pageDeps, reloadsOf, usePlugins } from "../../state/plugins";
import { themeMode } from "../../state/theme";
import { viewOpened } from "../../state/viewsOpen";
import type { SizeClass } from "../../styles/breakpoints";
import { LOADING_LINE } from "../look";
import { framesAvailable } from "../../state/frames";
import { pageCodeAllowed } from "../../state/pageCode";
import { BrowserUnavailable } from "./BrowserUnavailable";
import { frameElement } from "./frameElement";
import { watchFrame } from "./frameWatch";
import type { RemoteViewProps } from "./RemoteView";
import { themeTokens } from "./themeTokens";
import { ViewFailed } from "./ViewFailed";
import { observeShown } from "./viewShown";
import { observeSizeClass, sizeTargetOf } from "./viewSize";

/** The host fills its slot: a box, never `display: contents`. */
const HOST = "flex min-block-0 min-inline-0 flex-[1_1_auto] flex-col";

export interface PageViewProps extends Omit<RemoteViewProps, "onConfig" | "closeOnNavigate"> {
  /** Its own shadow root (the default), or the host itself (`"shadow": false`). */
  shadow: boolean;
  /** A `wrap` replacement's element holding the shell's own view (`ctx.original`, in the host's light DOM). */
  original?: HTMLElement;
  /** A component replacement's way to its node's events (`ctx.emit`). */
  emit?: (name: string, payload: unknown) => void;
  /** Told when the view fails, with why: a replacement then shows the shell's own view in its place. */
  onFailed?: (reason: string) => void;
}

/** The core slots whose views count as open for the idle stop, and a plugin's own view slots, as RemoteView. */
const keepsPluginUp = (slot: string) =>
  ["shell.tab", "shell.pane", "shell.viewer", "shell.widget"].includes(slot) || !(slot.startsWith("shell.") || slot.startsWith("conversation."));

/** The view, or in a browser tab (no app, a server policy with no frame) a short "not available" line and nothing mounted. */
export function PageView(props: PageViewProps) {
  return (
    <Show when={framesAvailable() && pageCodeAllowed()} fallback={<BrowserUnavailable what="view" pluginName={props.pluginName} onUnavailable={(reason) => props.onFailed?.(reason)} />}>
      <RunningPageView {...props} />
    </Show>
  );
}

function RunningPageView(props: PageViewProps) {
  const [generation, setGeneration] = createSignal(0);
  const pluginId = createMemo(() => props.plugin);
  const workspaceId = createMemo(() => props.workspace);
  const [measured, setMeasured] = createSignal<SizeClass>("regular");
  const size = (): SizeClass => (props.compact && !props.sizeFrom ? "compact" : measured());
  let frame: HTMLDivElement | undefined;
  onMount(() => {
    if (!frame) return;
    const target = sizeTargetOf(frame, props.compact === true, props.sizeFrom);
    if (target) onCleanup(observeSizeClass(target, setMeasured));
  });
  const [shown, setShown] = createSignal(true);
  onMount(() => {
    if (frame) onCleanup(observeShown(frame, setShown));
  });
  const environment = (): ViewEnvironment => ({
    size: size(),
    theme: { mode: themeMode(), tokens: themeTokens(themeMode()) },
    locale: currentLocale(),
    worktree: viewWorktree(props.workspace),
  });
  createEffect(() => {
    if (!keepsPluginUp(props.slot)) return;
    onCleanup(viewOpened(workspaceId(), pluginId()));
  });
  // The plugin's grant, read when the view makes a frame (`ctx.frame`).
  const plugins = usePlugins(workspaceId);
  // The watches of the frames still loading (frameWatch.ts), ended with the runtime that made them.
  const frameWatches = new Set<() => void>();
  const makeFrame = (options: PageFrameOptions): HTMLElement => {
    const snapshot = untrack(plugins).data;
    const id = untrack(pluginId);
    const plugin = snapshot && Object.hasOwn(snapshot.plugins, id) ? (snapshot.plugins[id] ?? undefined) : undefined;
    // Plugin code may pass anything: each field is checked as a node's prop is.
    const o = options as Partial<PageFrameOptions> | null | undefined;
    const plan = planFrame({ src: o?.src, title: o?.title, height: o?.height, allow: o?.allow, sandbox: o?.sandbox }, frameGrantOf(plugin), location.origin);
    if (!plan.ok) console.warn(`Papote refused a frame of ${props.pluginName}'s view: bad-frame: ${plan.message}`);
    const el = frameElement(plan);
    if (plan.ok && el instanceof HTMLIFrameElement) {
      const stop = watchFrame(el, plan.origin, { onSettled: () => { frameWatches.delete(stop); } });
      frameWatches.add(stop);
    }
    return el;
  };
  // The plugin's host API (`ctx.papote`), while its interface changes are on and it declared hooks:
  // the view starts again when it comes or goes, so it never holds an ended one.
  const papote = createMemo(() => pluginHost(workspaceId(), pluginId()));
  // One runtime per generation, only built here; the plugin read again starts a new one too.
  const runtime = createMemo(() => {
    generation();
    reloadsOf(pluginId());
    const host = papote();
    return untrack(() => {
      const emit = props.emit;
      const deps = {
        ...pageDeps(props.workspace, props.plugin, props.path, `${props.slot}:${props.viewId}`, props.pluginName),
        navigate: (m: NavigateMessage) => props.onNavigate?.(m),
        frame: makeFrame,
        ...(host ? { papote: host } : {}),
        ...(props.original ? { original: props.original } : {}),
        ...(emit ? { emit } : {}),
      };
      const workspace = viewWorkspaceOf(props.workspace, workspaces.list);
      return new PageRuntime(deps, { slot: props.slot, context: props.context, shadow: props.shadow, path: props.path, hostClass: HOST, ...environment(), plugin: props.plugin, ...(workspace ? { workspace } : {}) });
    });
  });
  // The module is imported and mounted here, and disposed when a reload replaces the runtime or the slot goes.
  createEffect(() => {
    const rt = runtime();
    const unlisten = untrack(() => {
      const stop = listenToViewEvents(props.workspace, props.plugin, rt);
      void rt.start();
      return stop;
    });
    onCleanup(() => {
      unlisten();
      rt.dispose();
      for (const stop of frameWatches) stop();
      frameWatches.clear();
    });
  });
  // Counted as mounted while it runs (state/pageViews.ts).
  createEffect(() => {
    if (runtime().state().kind === "running") onCleanup(pageViewMounted());
  });
  createEffect(() => { runtime().setEnvironment(environment()); });
  createEffect(() => { runtime().setVisible(shown()); });
  createEffect(() => { runtime().setContext(props.context); });
  createEffect(() => {
    const s = runtime().state();
    if (s.kind === "failed") untrack(() => props.onFailed?.(s.reason));
  });
  const reload = () => {
    forgetViews(props.workspace, props.plugin);
    setGeneration(generation() + 1);
  };
  const state = () => runtime().state();
  const drawn = () => {
    const s = state();
    return s.kind === "running" && s.drawn;
  };

  return (
    <section
      ref={frame}
      class="remote-view page-view flex min-block-0 flex-col"
      classList={{ compact: props.compact === true }}
      data-plugin={props.plugin}
      data-view={props.path}
      data-view-runtime="page"
      data-view-state={drawn() ? "drawn" : state().kind}
      data-size={size()}
      aria-label={props.label}
    >
      <Switch>
        <Match when={(() => { const s = state(); return s.kind === "failed" ? s : null; })()}>
          {(s) => <ViewFailed pluginName={props.pluginName} plugin={props.plugin} view={`${props.slot}:${props.viewId}`} reason={s().reason} compact={props.compact} onReload={reload} failed={props.failed} />}
        </Match>
        <Match when={!drawn()}>
          <Show when={props.pending} fallback={<output class={cx(LOADING_LINE, "block")}>Loading {props.pluginName}'s view…</output>}>
            {props.pending}
          </Show>
        </Match>
      </Switch>
      {/* There while it mounts, so the module draws into a host in the page; gone once it failed. */}
      <Show when={state().kind !== "failed"}>{runtime().host}</Show>
    </section>
  );
}
