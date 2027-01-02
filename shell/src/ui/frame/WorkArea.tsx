// The work area of a workspace: the left column of the shown tab's panes (`nav data-slot="shell.panes"`,
// the rail, then the open pane) and the plugin tab the address names (`/w/<ws>` alone: the first),
// or why none shows. The tab's view gets its part of the address (`path`, `query`); where each tab
// was left is remembered for its header tab (state/tabPlaces.ts).

import { cx } from "../lib/native";
import { Match, Show, Switch, createEffect, createMemo } from "solid-js";
import type { RouteInfo } from "@papote/plugin";
import { startNewConversation } from "../../state/layout";
import { NO_PANE } from "../../plugins/contributions";
import { openPane, pluginGoneFrom, pluginTabs, tabAt, tabPanes, tabWentAway, usePlugins, useWorkFacts, type PluginTab } from "../../state/plugins";
import { conversationParam, followLink, navigate, paneParam, pluginQuery, route, withPane, workspaceHref } from "../../state/router";
import { rememberTabPlace } from "../../state/tabPlaces";
import { EmptyState } from "../brand/EmptyState";
import { et } from "../../state/emptyStrings";
import { cutName } from "../../state/textCut";
import { marketplaceHref } from "../../state/routes";
import { Button, ButtonLink } from "../lib";
import { PaneRail, TURN_AWAY, TabPane } from "../plugins/Panes";
import { paneTurn } from "../../state/paneTurn";
import { tabt } from "../../state/tabStrings";
import { createPaneTurns } from "./paneTurns";
import { PluginTabPage } from "../plugins/PluginTabPage";
import { NotFound } from "../brand/NotFound";
import { LOADING_LINE } from "../look";
import { InvestigateError } from "../InvestigateButton";

/**
 * The work area's box: the pane's rail, the pane and the page side by side; under 40rem (Panes.tsx's
 * PANE_TURNS_BELOW) a column, the rail a row on top, then the pane or the page in its turn (the
 * other laid over it, not drawn: `relative`).
 */
const WORK_BOX = "relative flex flex-1 min-block-0 @max-[40rem]/page:flex-col";
/** Narrow, in the page's turn: the way back to the pane's list, above the page (drawn under 40rem only). */
const BACK_BAR = "hidden flex-none items-center border-be border-border bg-surface px-2 py-1 @max-[40rem]/page:flex";

/** The work area while it shows no tab: why, and the ways on (its empty state, or the unknown tab's not-found state). */
const EMPTY_WORK = "flex flex-1 flex-col items-center justify-center gap-3 px-5 py-6 text-center";

export function WorkArea(props: { slug: string; name: string }) {
  const plugins = usePlugins(() => props.slug);
  const facts = useWorkFacts(() => plugins().data);
  const tabs = createMemo(() => pluginTabs(plugins().data, facts()));
  const segment = () => {
    const r = route();
    return r.name === "workspace" ? r.tab : null;
  };
  const path = createMemo(
    () => {
      const r = route();
      return r.name === "workspace" ? r.path : [];
    },
    [],
    { equals: (a, b) => a.length === b.length && a.every((p, i) => p === b[i]) },
  );
  const entry = createMemo(() => tabAt(tabs(), segment()));
  // The tab shown went away (its plugin was removed from the workspace): go to the first tab,
  // replacing the address and keeping the open conversation, rather than say it does not exist.
  // A tab missing only for a moment (its plugin's view republished without it) is waited for.
  let lastShown: string | null = null;
  let lastShownPlugin: string | null = null;
  createEffect(() => {
    const seg = segment();
    const e = entry();
    if (e !== null) {
      lastShown = seg;
      lastShownPlugin = e.plugin.id;
      return;
    }
    const state = plugins();
    if (tabWentAway(lastShown, seg, false, state.status === "ready", pluginGoneFrom(state.data, lastShownPlugin))) {
      lastShown = null;
      lastShownPlugin = null;
      // Named: a bare address keeps the tab shown (router.ts), here the one that went away.
      navigate(workspaceHref(props.slug, conversationParam(), tabs()[0]?.segment ?? null), { replace: true });
    }
  });
  const routeInfo = createMemo((): RouteInfo => ({ tab: entry()?.segment ?? null, path: path(), query: pluginQuery() }));

  const panes = createMemo(() => tabPanes(plugins().data, entry(), facts()));
  // Where each tab stands and its open pane, for its header tab to lead back to. A pane the tab
  // no longer has is not kept, once its plugins are known: the tab opens on its first pane again.
  createEffect(() => {
    const e = entry();
    if (!e) return;
    const pane = paneParam();
    const known = pane === null || pane === NO_PANE || plugins().status !== "ready" || panes().some((p) => p.key === pane);
    rememberTabPlace(props.slug, e.segment, path(), pluginQuery(), known ? pane : null);
  });
  const open = createMemo(() => (paneParam() === NO_PANE ? null : openPane(panes(), paneParam())));
  /** The open pane's view stays while the same pane is open. */
  const openKey = createMemo(() => open()?.key ?? null);
  let box: HTMLDivElement | undefined;
  const turns = createPaneTurns({ box: () => box, tab: segment, path });
  /** Narrow, with a pane open: the page's turn hides the pane, the list's hides the page. */
  const pageAway = () => open() !== null && paneTurn() === "list";
  /**
   * Choosing the open pane closes the column (`?pane=none`); another opens it. A new pane is a
   * history entry. Narrow, in the page's turn, either brings the list back (the chosen pane's).
   */
  const pick = (key: string) => {
    const shown = open()?.key ?? null;
    if (turns.narrow() && shown !== null && paneTurn() === "page") {
      if (shown !== key) navigate(withPane(key));
      turns.toList();
      return;
    }
    navigate(withPane(shown === key ? NO_PANE : key));
  };

  // The page stays mounted while the same tab is shown; another tab starts its own view.
  const keyOf = (t: PluginTab) => `${t.plugin.id}/${t.tab.id}`;
  /**
   * Whether any plugin is added to the workspace: the snapshot lists every plugin found, with
   * `added: null` for those not added (a refused folder, `folder:<name>`, is never added).
   */
  const hasPlugins = createMemo(() => Object.entries(plugins().data?.plugins ?? {}).some(([id, p]) => !id.startsWith("folder:") && p !== null && p.added !== null));
  const askButton = (tone: "primary" | "neutral") => (
    <Button tone={tone} size="large" onPress={startNewConversation} data-action="ask-assistant">
      {et("work.ask")}
    </Button>
  );
  const key = createMemo(() => {
    const e = entry();
    return e ? keyOf(e) : null;
  });
  return (
    <div ref={box} class={WORK_BOX} data-part="work-box">
      <PaneRail workspace={props.slug} owner={entry()?.plugin.id ?? ""} panes={entry() ? panes() : []} open={open()?.key ?? null} onPick={pick} />
      <Show when={openKey()} keyed>
        {(k) => (
          <Show when={open()?.key === k ? open() : null}>
            {(p) => (
              <TabPane
                workspace={props.slug}
                snapshot={plugins().data}
                entry={p()}
                route={routeInfo()}
                away={paneTurn() === "page"}
                onNavigated={turns.paneNavigated}
                page={entry()?.tab.title}
                onShowPage={turns.toPage}
              />
            )}
          </Show>
        )}
      </Show>
      <div class={cx("flex min-block-0 min-inline-0 flex-1 flex-col", pageAway() && TURN_AWAY)} data-turn-away={pageAway() ? "" : undefined} data-part="work-page">
        <Show when={paneTurn() === "page" ? open() : null}>
          {(p) => (
            <div class={BACK_BAR}>
              <Button emphasis="low" icon="arrow-left" data-action="pane-back" aria-controls="tab-pane" onPress={turns.toList}>{tabt("pane.back", { pane: p().pane.title })}</Button>
            </div>
          )}
        </Show>
        <Switch>
          <Match when={key()} keyed>
            {(k) => {
              const e = tabs().find((t) => keyOf(t) === k);
              return e ? <PluginTabPage workspace={props.slug} workspaceName={props.name} entry={e} path={path()} query={pluginQuery()} onNavigated={turns.pageNavigated} /> : null;
            }}
          </Match>
          <Match when={plugins().status === "loading"}>
            <output class={cx(LOADING_LINE, "block")} id="work-area">Loading the workspace's plugins…</output>
          </Match>
          <Match when={segment() !== null && plugins().status === "ready"}>
            <main class={EMPTY_WORK} id="work-area" data-slot="shell.tab">
              <NotFound
                title={et("notFound.tab", { tab: segment() ?? "" })}
                line={et("notFound.tabLine")}
                action={et("notFound.firstTab")}
                href={workspaceHref(props.slug, null, tabs()[0]?.segment ?? null)}
                name="tab"
              />
            </main>
          </Match>
          <Match when={plugins().status === "error"}>
            <main class={EMPTY_WORK} id="work-area" data-slot="shell.tab">
              <EmptyState
                figure="slip"
                area="page"
                ground="bg"
                level={1}
                title={et("work.error")}
                role="alert"
                actions={<>{askButton("primary")}<InvestigateError surface="workspace" area="Work area: plugins" message={`${et("work.error")}\n${plugins().error ?? "unknown error"}`} details={{ Workspace: props.slug }} /></>}
                name="work-error"
              >
                {plugins().error ?? "unknown error"}
              </EmptyState>
            </main>
          </Match>
          <Match when={true}>
            <main class={EMPTY_WORK} id="work-area" data-slot="shell.tab">
              <EmptyState
                figure="house"
                area="page"
                ground="bg"
                level={1}
                title={hasPlugins() ? et("work.noTabs") : et("work.noPlugins")}
                actions={
                  <>
                    <ButtonLink
                      tone="primary"
                      size="large"
                      href={marketplaceHref(props.slug)}
                      data-action="browse-plugins"
                      onPress={(e) => { followLink(e, marketplaceHref(props.slug)); }}
                    >
                      {et("work.browse")}
                    </ButtonLink>
                    {askButton("neutral")}
                  </>
                }
                name="work"
              >
                {hasPlugins() ? et("work.noTabsLine", { name: cutName(props.name) }) : et("work.noPluginsLine", { name: cutName(props.name) })}
              </EmptyState>
            </main>
          </Match>
        </Switch>
      </div>
    </div>
  );
}
