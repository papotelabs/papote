// A plugin's view in one slot: runs it in a worker while the slot is shown, draws its tree, and
// shows what went wrong in place, keeping the slot's size, with Reload (wiki: Remote rendering,
// "Watchdog"; Frontend performance principles 3 and 11). Disposed when the slot goes away.
// A power plugin's `"runtime": "page"` entry is drawn by PageView instead, outside safe mode.

import { cx } from "../lib/native";
import { ErrorBoundary, Match, Show, Switch, createEffect, createMemo, createSignal, on, onCleanup, onMount, untrack, type JSX } from "solid-js";
import type { NavigateMessage } from "../../plugins/protocol";
import { ConfigRefusal, NOT_HOSTED, ViewRuntime, type ViewEnvironment } from "../../plugins/runtime";
import { reasonOf } from "../../plugins/runtimeErrors";
import { viewHeadingOffset } from "../../plugins/slotHeading";
import { viewWorkspaceOf } from "../../plugins/viewWorkspace";
import { workspaces } from "../../state/client";
import { closeOverlays } from "../../plugins/overlays";
import { currentLocale } from "../../state/locale";
import { currentAddress, viewWorktree } from "../../state/router";
import { forgetViews, listenToViewEvents, reloadsOf, usePlugins, viewDeps } from "../../state/plugins";
import { sameRunner, viewRunnerOf, type ViewRunner } from "../../plugins/pageEntry";
import { safeMode } from "../../state/safeMode";
import { appInFront } from "../../state/appFront";
import { PageView } from "./PageView";
import { ViewFailed } from "./ViewFailed";
import { createAutoRetry } from "./barFailure";
import { themeMode } from "../../state/theme";
import { themeTokens } from "./themeTokens";
import { viewOpened } from "../../state/viewsOpen";
import type { SizeClass } from "../../styles/breakpoints";
import { LinkScopeProvider } from "../links/LinkScope";
import { GridCellEditContext } from "../lib/GridEditParts";
import { FenceWorkspaceContext } from "../lib/diagrams/fenceWorkspace";
import { RemoteChildren } from "./RemoteNodes";
import { WandHostContext } from "./wandSlots";
import { pluginOf } from "./viewHelpers";
import { FramedContext, createCtx } from "./remoteCtx";
import { observeShown } from "./viewShown";
import { observeSizeClass, sizeTargetOf } from "./viewSize";
import { LOADING_LINE } from "../look";

export interface RemoteViewProps {
  workspace: string;
  plugin: string;
  /** The plugin's name, for the failure line. */
  pluginName: string;
  /** The `view` path as the manifest declares it. */
  path: string;
  /** The manifest entry's id in its slot (tab, pane, viewer, status item, card kind): sent as `<slot>:<id>` with each call. */
  viewId: string;
  /** A core slot, or a view slot a plugin owns (`dashboard.panel`), hosted by its `ui-slot`. */
  slot: "shell.tab" | "shell.status" | "conversation.card" | "shell.pane" | "shell.viewer" | "shell.widget" | `${string}.${string}`;
  /** The slot's context: in the first `init`, then sent as `context` each time it changes. */
  context: Record<string, unknown>;
  /** The view asked to change the address (checked already); absent: its `navigate` is ignored. */
  onNavigate?: (message: NavigateMessage) => void;
  /**
   * What the region is called for a screen reader; absent, the view is no region of its own, for
   * the element around it names it already (a pane's section, a labelled `ui-panel`).
   */
  label?: string;
  /** Shown while the view loads (a card's fallback text); a loading line if absent. */
  pending?: JSX.Element;
  /** Shown under the failure line (a card's fallback text). */
  failed?: JSX.Element;
  /**
   * Draws the failure on one line, for a status item; the view's size class is then `compact`
   * unless `sizeFrom` gives an element to measure.
   */
  compact?: boolean;
  /**
   * The element whose width gives the view its size class, in place of the slot's own (a top-bar
   * item: the bar's, so it hears `compact` at phone width only); the slot's own when it finds none.
   */
  sizeFrom?: (frame: HTMLElement) => Element | null;
  /**
   * Drawn in the top bar (a status item with `area` header or workspace): a failure there is
   * retried once by itself, then shown as a warning icon with a menu, once per plugin view (barFailure.ts).
   */
  inBar?: boolean;
  /** The view's open popovers and menus close (`close`, reason `navigate`) when the address moves: a status item's. */
  closeOnNavigate?: boolean;
  /** A hosted view wrote its settings back (`config`); absent: refused, `no-host`. */
  onConfig?: (config: Record<string, unknown>) => Promise<void>;
  /**
   * Added to the view's heading levels (its `ui-heading`s, cards, Markdown, empty and error
   * states): what the `ui-slot` hosting it says (plugins/slotHeading.ts). Absent: 2 in a
   * conversation card, 0 elsewhere. Never the view's own to say.
   */
  headingOffset?: number;
}

/** The core slots whose views count as open for the idle stop: not a status item or a card, always there. */
const KEEPS_PLUGIN_UP: ReadonlySet<string> = new Set(["shell.tab", "shell.pane", "shell.viewer", "shell.widget"]);
/** A view slot a plugin owns (a Dashboard panel) is shown as a tab is: it keeps its plugin up too. */
const keepsPluginUp = (slot: string) => KEEPS_PLUGIN_UP.has(slot) || !(slot.startsWith("shell.") || slot.startsWith("conversation."));

/** A page view's place in safe mode: a quiet note, not a failure. */
const SAFE_MODE_OFF = "block rounded-sm border border-border p-3 text-sm text-muted";
const SAFE_MODE_OFF_COMPACT = "block px-[0.3rem] text-muted";

/**
 * A plugin's view: in a worker, or, for a page-runtime entry of a plugin whose grant records
 * `power`, in the page (PageView); in safe mode such an entry runs nothing and says so in its
 * place. Nothing runs until the workspace's plugins are known, so a page entry never starts as a
 * worker view first.
 */
export function RemoteView(props: RemoteViewProps) {
  const plugins = usePlugins(() => props.workspace);
  const runner = createMemo<ViewRunner | null>(() => {
    const topic = plugins();
    if (topic.data === undefined && topic.status === "loading") return null;
    return viewRunnerOf(topic.data, props.plugin, props.slot, props.viewId, safeMode());
  }, null, { equals: sameRunner });
  return (
    <Switch fallback={<output class={cx(LOADING_LINE, "block")}>Loading {props.pluginName}'s view…</output>}>
      <Match when={runner()?.kind === "worker"}>
        <WorkerView {...props} />
      </Match>
      <Match when={(() => { const r = runner(); return r?.kind === "page" ? r : null; })()}>
        {(r) => <PageView {...props} shadow={r().shadow} />}
      </Match>
      <Match when={runner()?.kind === "off"}>
        <p class={props.compact ? SAFE_MODE_OFF_COMPACT : SAFE_MODE_OFF} role="note" data-plugin={props.plugin} data-view={props.path} data-view-state="safe-mode">
          Safe mode: {props.pluginName}'s view is off.
        </p>
      </Match>
    </Switch>
  );
}

/** A view in a worker: its tree drawn by the shell's own components. */
function WorkerView(props: RemoteViewProps) {
  const [generation, setGeneration] = createSignal(0);
  // The plugin's id as a value: its parent may hand a new entry object for the same plugin at each
  // move of the address (a status item's list is rebuilt), and reading `props.plugin` directly would
  // then rebuild the runtime, restarting the view (the header's camera blinked out at each tab switch).
  const pluginId = createMemo(() => props.plugin);
  const workspaceId = createMemo(() => props.workspace);
  // The slot's size class, from its own width or `sizeFrom`'s (viewSize.ts); the status bar's is always compact.
  const [measured, setMeasured] = createSignal<SizeClass>("regular");
  const size = (): SizeClass => (props.compact && !props.sizeFrom ? "compact" : measured());
  let frame: HTMLDivElement | undefined;
  onMount(() => {
    if (!frame) return;
    const target = sizeTargetOf(frame, props.compact === true, props.sizeFrom);
    if (target) onCleanup(observeSizeClass(target, setMeasured));
  });
  // Whether the slot is on screen: the view is told `hidden` and `visible` (viewShown.ts).
  const [shown, setShown] = createSignal(true);
  onMount(() => {
    if (frame) onCleanup(observeShown(frame, setShown));
  });
  // What the view is told of its surroundings: read in the effect below, and untracked at start.
  const environment = (): ViewEnvironment => ({
    size: size(),
    theme: { mode: themeMode(), tokens: themeTokens(themeMode()) },
    locale: currentLocale(),
    worktree: viewWorktree(props.workspace),
  });
  // A tab, pane or viewer keeps its plugin from the idle stop while it is mounted (state/openViews.ts).
  createEffect(() => {
    if (!keepsPluginUp(props.slot)) return;
    onCleanup(viewOpened(workspaceId(), pluginId()));
  });
  // The plugin's grant as the core serves it, read when the view asks to copy (`copy-text`).
  const plugins = usePlugins(() => props.workspace);
  const grant = () => pluginOf(plugins().data?.plugins, props.plugin)?.host;
  // One runtime per generation, only built here: the memo stays free of side effects. The plugin
  // read again (`plugin.reloaded`, its sources forgotten already) starts a new one too.
  const runtime = createMemo(() => {
    generation();
    reloadsOf(pluginId());
    return untrack(() => {
      const deps = {
        ...viewDeps(props.workspace, props.plugin, props.path, `${props.slot}:${props.viewId}`, props.pluginName),
        navigate: (m: NavigateMessage) => props.onNavigate?.(m),
        config: (config: Record<string, unknown>) => (props.onConfig ? props.onConfig(config) : Promise.reject(new ConfigRefusal("no-host", NOT_HOSTED))),
        acts: { grant },
      };
      const workspace = viewWorkspaceOf(props.workspace, workspaces.list);
      return new ViewRuntime(deps, { slot: props.slot, context: props.context, ...environment(), plugin: props.plugin, ...(workspace ? { workspace } : {}) });
    });
  });
  // The worker starts here, and stops when a reload replaces the runtime or the slot goes. Its
  // plugin's events reach it while it runs (`notice`); none once it is disposed.
  createEffect(() => {
    const rt = runtime();
    // Untracked: only a new runtime restarts it, not a signal its start happens to read.
    const unlisten = untrack(() => {
      const stop = listenToViewEvents(props.workspace, props.plugin, rt);
      void rt.start();
      return stop;
    });
    onCleanup(() => {
      unlisten();
      rt.dispose();
    });
  });
  // A new size class, theme or locale reaches the running view as an `init` again (the runtime
  // sends nothing when nothing changed); before it starts, its first `init` has them.
  createEffect(() => { runtime().setEnvironment(environment()); });
  // Out of sight and back reaches it as `hidden` / `visible`; a new runtime (Reload) is told too.
  createEffect(() => { runtime().setVisible(shown()); });
  // The window back in front while the view shows reaches it as `focus` (not at mount).
  createEffect(on(appInFront, (front) => { if (front) untrack(runtime).focus(); }, { defer: true }));
  // A new context (the address moved) reaches the running view as `context`.
  createEffect(() => { runtime().setContext(props.context); });
  // A status item's popover is anchored on the item, not the page: a move of the address closes it.
  createEffect(on(currentAddress, () => {
    if (props.closeOnNavigate) closeOverlays(runtime(), "navigate");
  }, { defer: true }));
  const reload = () => {
    forgetViews(props.workspace, props.plugin);
    setGeneration(generation() + 1);
  };
  const state = () => runtime().state();
  const drawn = () => {
    const s = state();
    return s.kind === "running" && s.drawn;
  };
  const retry = createAutoRetry({ enabled: () => props.inBar === true, state, reload });
  // A part that throws while drawing the tree (a prop no reader caught) costs only this slot: the
  // view stops and shows why, with Reload, as a crash of its worker does (wiki: Plugin runtime).
  const drawFailed = (error: unknown) => {
    const rt = untrack(runtime);
    console.error("%s's view could not be drawn:", props.pluginName, error);
    queueMicrotask(() => { rt.fail(`The view could not be drawn: ${reasonOf(error)}`); });
    return null;
  };
  const [root, setRoot] = createSignal<HTMLElement>();
  // One per runtime: a reload draws the view afresh, with its own elements. Only the runtime is
  // tracked: a parent handing a new entry object with the same values (a status item's list is
  // rebuilt at each plugins snapshot) must not make a new `Ctx`, whose empty `els` would lose the
  // anchors the drawn parts registered in the old one (popovers, menus, tooltips).
  const ctx = createMemo(() => {
    const rt = runtime();
    return untrack(() => createCtx(rt, () => viewHeadingOffset(props.slot, props.headingOffset), root, { workspace: workspaceId(), plugin: pluginId(), view: `${props.slot}:${props.viewId}` }));
  });

  return (
    <div
      ref={frame}
      class="remote-view"
      classList={{ compact: props.compact === true }}
      data-plugin={props.plugin}
      data-view={props.path}
      data-view-state={drawn() ? "drawn" : state().kind}
      data-size={size()}
    >
      <Switch>
        <Match when={retry.failed()}>
          {(s) => <ViewFailed pluginName={props.pluginName} plugin={props.plugin} view={`${props.slot}:${props.viewId}`} path={props.path} reason={s().reason} compact={props.compact} inBar={props.inBar} onReload={retry.reload} failed={props.failed} />}
        </Match>
        <Match when={!drawn()}>
          <Show when={props.pending} fallback={<output class={cx(LOADING_LINE, "block")}>Loading {props.pluginName}'s view…</output>}>
            {props.pending}
          </Show>
        </Match>
      </Switch>
      <Show when={drawn()}>
        <section class="remote-root" aria-label={props.label} ref={setRoot}>
          <LinkScopeProvider workspace={props.workspace} conversation={null}>
           {/* Its Markdown draws its fences with its own workspace's plugins, on any address. */}
           <FenceWorkspaceContext.Provider value={workspaceId}>
            {/* A view inside a grid's cell (a lent panel) never reaches its host's gestures. */}
            <GridCellEditContext.Provider value={null}>
              {/* Nor is it framed by its host's panel: its own `ui-slot`s name themselves. */}
              <FramedContext.Provider value={() => false}>
                {/* Nor does a `wandSlot` of it take a wand of its host (wandSlots.ts). */}
                <WandHostContext.Provider value={undefined}>
                  <ErrorBoundary fallback={drawFailed}>
                    <RemoteChildren ids={runtime().tree.rootChildren} ctx={ctx()} />
                  </ErrorBoundary>
                </WandHostContext.Provider>
              </FramedContext.Provider>
            </GridCellEditContext.Provider>
           </FenceWorkspaceContext.Provider>
          </LinkScopeProvider>
        </section>
      </Show>
      {/* The view's `announce`, read out and never shown; there from the start, as a live region must be. */}
      <p class="sr-only" role="status" aria-live="polite" aria-atomic="true" data-view-live="polite">{runtime().announcer.spoken().polite}</p>
      <p class="sr-only" aria-live="assertive" aria-atomic="true" data-view-live="assertive">{runtime().announcer.spoken().assertive}</p>
    </div>
  );
}
