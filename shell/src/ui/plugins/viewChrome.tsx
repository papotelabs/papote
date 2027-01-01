// What a worker view (RemoteView) and a page view (PageView) share around their runtime: the
// slot's size, visibility and environment, the idle-stop hold of a view that is open, and the
// failure and loading lines shown in place of a view that is not drawn.

import { Match, Show, Switch, createEffect, createMemo, createSignal, onCleanup, onMount, untrack, type Accessor } from "solid-js";
import type { ViewEnvironment, ViewState } from "../../plugins/runtime";
import type { ViewEventTarget } from "../../plugins/viewEvents";
import { onPageHide } from "../../plugins/pageHide";
import { currentLocale } from "../../state/locale";
import { listenToViewEvents } from "../../state/plugins";
import { viewWorktree } from "../../state/router";
import { themeMode } from "../../state/theme";
import { viewOpened } from "../../state/viewsOpen";
import type { SizeClass } from "../../styles/breakpoints";
import { LOADING_LINE } from "../look";
import { cx } from "../lib/native";
import type { RemoteViewProps } from "./RemoteView";
import { createAutoRetry } from "./barFailure";
import { themeTokens } from "./themeTokens";
import { ViewFailed } from "./ViewFailed";
import { observeShown } from "./viewShown";
import { observeSizeClass, sizeTargetOf } from "./viewSize";

/** The core slots whose views count as open for the idle stop: not a status item or a card, always there. */
const KEEPS_PLUGIN_UP: ReadonlySet<string> = new Set(["shell.tab", "shell.pane", "shell.viewer", "shell.widget"]);
/** A view slot a plugin owns (a Dashboard panel) is shown as a tab is: it keeps its plugin up too. */
const keepsPluginUp = (slot: string) => KEEPS_PLUGIN_UP.has(slot) || !(slot.startsWith("shell.") || slot.startsWith("conversation."));

/** Whether the view is running and has drawn. */
export const isDrawn = (state: ViewState): boolean => state.kind === "running" && state.drawn;

type SurroundingsProps = Pick<RemoteViewProps, "workspace" | "plugin" | "slot" | "compact" | "sizeFrom">;

/**
 * What a view is told of its surroundings, read from the element `frame` is set on: the slot's
 * size class (its own width or `sizeFrom`'s, viewSize.ts; a status item's is always compact),
 * whether it is on screen (viewShown.ts), and the environment to give its runtime. A tab, pane
 * or viewer keeps its plugin from the idle stop while it is mounted (state/openViews.ts).
 */
export function useViewSurroundings(props: SurroundingsProps) {
  const pluginId = createMemo(() => props.plugin);
  const workspaceId = createMemo(() => props.workspace);
  const [measured, setMeasured] = createSignal<SizeClass>("regular");
  const size = (): SizeClass => (props.compact && !props.sizeFrom ? "compact" : measured());
  let frame: HTMLElement | undefined;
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
  return { setFrame: (element: HTMLElement) => { frame = element; }, size, shown, environment };
}

/** What the view takes of the runtime that runs it, a worker's (ViewRuntime) or the page's (PageRuntime). */
interface RunningView extends ViewEventTarget {
  start(): Promise<void>;
  dispose(): void;
  setEnvironment(next: Partial<ViewEnvironment>): void;
  setVisible(visible: boolean): void;
  /** `once`: facts for this one delivery (RemoteViewProps' `once`); a page view's runtime takes none. */
  setContext(context: Record<string, unknown>, once?: Readonly<Record<string, unknown>>): void;
  /** The window is being hidden: write what waits (a worker view's `flush`). */
  flush?(): void;
}

/**
 * Runs each runtime the view makes, from its start until a reload replaces it or the slot goes
 * (`onEnd` then runs too, once the runtime is disposed), and tells it what changes meanwhile: the
 * plugin's events (`notice`), a new size class, theme or locale (an `init` again, nothing when
 * nothing changed; before it starts, its first `init` has them), `hidden` / `visible` (a new
 * runtime is told too) and a new context (the address moved), with the facts of `once` when it has
 * some, handed over once: `taken` then drops them, so a later runtime (a reload) never hears them.
 */
export function useRuntimeSession(
  props: Pick<RemoteViewProps, "workspace" | "plugin" | "context" | "once">,
  runtime: Accessor<RunningView>,
  surroundings: Pick<ReturnType<typeof useViewSurroundings>, "shown" | "environment">,
  onEnd?: () => void,
): void {
  createEffect(() => {
    const rt = runtime();
    // Untracked: only a new runtime restarts it, not a signal its start happens to read.
    const unlisten = untrack(() => {
      const stop = listenToViewEvents(props.workspace, props.plugin, rt);
      void rt.start();
      return stop;
    });
    const unhide = onPageHide(() => { rt.flush?.(); });
    onCleanup(() => {
      unhide();
      unlisten();
      rt.dispose();
      onEnd?.();
    });
  });
  createEffect(() => { runtime().setEnvironment(surroundings.environment()); });
  createEffect(() => { runtime().setVisible(surroundings.shown()); });
  createEffect(() => {
    const once = props.once?.facts() ?? null;
    runtime().setContext(props.context, once ?? undefined);
    if (once !== null) untrack(() => { props.once?.taken(); });
  });
}

type ProgressProps = Pick<RemoteViewProps, "plugin" | "pluginName" | "path" | "slot" | "viewId" | "compact" | "inBar" | "pending" | "failed"> & {
  state: ViewState;
  onReload: () => void;
};

/**
 * In place of a view that failed (its reason, with Reload) or has not drawn yet (its loading line).
 * In the top bar (`inBar`) a failure is first started again once by itself, the loading line
 * showing meanwhile, then is the bar's warning icon (barFailure.ts). The retry is counted here: a
 * view keeps this mounted for as long as it lives, across each reload of its runtime.
 */
export function ViewProgress(props: ProgressProps) {
  const retry = createAutoRetry({ enabled: () => props.inBar === true, state: () => props.state, reload: () => { props.onReload(); } });
  return (
    <Switch>
      <Match when={retry.failed()}>
        {(s) => <ViewFailed pluginName={props.pluginName} plugin={props.plugin} view={`${props.slot}:${props.viewId}`} path={props.path} reason={s().reason} compact={props.compact} inBar={props.inBar} onReload={retry.reload} failed={props.failed} />}
      </Match>
      <Match when={!isDrawn(props.state)}>
        <Show when={props.pending} fallback={<output class={cx(LOADING_LINE, "block")}>Loading {props.pluginName}'s view…</output>}>
          {props.pending}
        </Show>
      </Match>
    </Switch>
  );
}
