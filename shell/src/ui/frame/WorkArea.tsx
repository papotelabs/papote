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
import { PaneRail, TabPane } from "../plugins/Panes";
import { PluginTabPage } from "../plugins/PluginTabPage";
import { NotFound } from "../brand/NotFound";
import { LOADING_LINE } from "../look";
import { InvestigateError } from "../InvestigateButton";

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
  /** Choosing the open pane closes the column (`?pane=none`); another opens it. A new pane is a history entry. */
  const pick = (key: string) => { navigate(withPane(open()?.key === key ? NO_PANE : key)); };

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
    <>
      <PaneRail workspace={props.slug} owner={entry()?.plugin.id ?? ""} panes={entry() ? panes() : []} open={open()?.key ?? null} onPick={pick} />
      <Show when={openKey()} keyed>
        {(k) => <Show when={open()?.key === k ? open() : null}>{(p) => <TabPane workspace={props.slug} snapshot={plugins().data} entry={p()} route={routeInfo()} />}</Show>}
      </Show>
      <div class="flex min-block-0 min-inline-0 flex-1 flex-col">
        <Switch>
          <Match when={key()} keyed>
            {(k) => {
              const e = tabs().find((t) => keyOf(t) === k);
              return e ? <PluginTabPage workspace={props.slug} workspaceName={props.name} entry={e} path={path()} query={pluginQuery()} /> : null;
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
    </>
  );
}
