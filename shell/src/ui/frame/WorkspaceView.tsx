// One workspace: from regular width the tabs rail (TabsRail.tsx; on a page such as Settings too,
// no tab marked open there, each leading back to where it was left), the page (left bar and the work area, showing the tab the address names; or
// another page of the workspace's, such as Settings › This workspace), the splitter, the conversations panel, the Activity
// pane (`?rpane=activity`, in the conversations' place) or a plugin's right pane (`?rpane=<plugin>:<id>`),
// the pane bar, the status bar, and the phone's bottom bar. The conversations panel and the status
// bar are views a power plugin may replace or wrap (Replaceable); its views placed at
// `sidebar.top` and `sidebar.bottom` go above and below the panel (InjectPlace).

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Match, Show, Switch, createEffect, createMemo, type JSX } from "solid-js";
import { dropStaleRestore } from "../../state/placeMemory";
import type { RouteInfo } from "@papote/plugin";
import { codes } from "../../api/rpc";
import { useWorkspace } from "../../state/client";
import { byRecent, presentConversations } from "../../state/conversationGroups";
import { et, failedLine } from "../../state/emptyStrings";
import { NotFound, namesNothing } from "../brand/NotFound";
import { rightPanes, usePlugins, useWorkFacts } from "../../state/plugins";
import { followLink, navigate, pluginQuery, rightPaneParam, route } from "../../state/router";
import { Dock, type ListSource } from "../dock/Dock";
import { PageIcon } from "../icons";
import { InjectPlace } from "../plugins/InjectPlace";
import { RightPane } from "../plugins/Panes";
import { Replaceable } from "../plugins/Replaceable";
import { ActivityPane } from "./ActivityPane";
import { ConversationsRail, PhoneTabbar, Splitter, collapseRight } from "./PanelChrome";
import { StatusBar } from "./StatusBar";
import { cx } from "../lib/native";
import { CONVERSATIONS_PANE, FrameShell, PageColumn } from "./Layout";
import { WorkArea } from "./WorkArea";
import { TabsRail } from "./TabsRail";
import { createBarLayout } from "./barLayout";
import { DOCK } from "../dock/look";
import { LOADING_LINE, VIEW_ERROR } from "../look";

/**
 * The tabs rail and the shell's grid side by side, from regular width; under it no box of its own
 * (`contents`), so the grid stays the window column's child as the phone layout wants it.
 */
const WITH_RAIL = "contents regular:flex regular:min-block-0 regular:flex-1";

/** A page the frame shows instead of the work area, and how the phone's bottom bar names it. */
export interface FramePage {
  label: string;
  icon: () => JSX.Element;
  render: (snapshot: WorkspaceSnapshot) => JSX.Element;
}

export function WorkspaceView(props: { slug: string; page?: FramePage }) {
  const topic = useWorkspace(() => props.slug);
  // A restored last address whose workspace is gone (new data folder): Home, not an error page.
  createEffect(() => {
    if (topic().status === "error" && topic().errorCode === codes.notFound && dropStaleRestore()) {
      navigate("/", { replace: true });
    }
  });
  return (
    <Switch>
      {/* No such workspace: the neutral not-found state. A read that failed stays a danger notice. */}
      <Match when={topic().status === "error" && namesNothing(topic().errorCode)}>
        <PageColumn main>
          <NotFound title={et("notFound.workspace", { slug: props.slug })} line={et("notFound.workspaceLine")} action={et("notFound.home")} href="/" name="workspace" />
        </PageColumn>
      </Match>
      <Match when={topic().status === "error"}>
        <PageColumn main>
          <h1 class="sr-only">{et("failed.workspaceHeading", { slug: props.slug })}</h1>
          <div class={VIEW_ERROR} role="alert" data-view-error="workspace">
            {failedLine("failed.workspace", topic().error)}{" "}
            <a href="/" onClick={(e) => { followLink(e, "/"); }}>{et("notFound.home")}</a>
          </div>
        </PageColumn>
      </Match>
      <Match when={topic().data}>
        {(data) => <Frame snapshot={data()} page={props.page} />}
      </Match>
      <Match when={true}>
        <output class={cx(LOADING_LINE, "block")}>Opening the workspace…</output>
      </Match>
    </Switch>
  );
}

function Frame(props: { snapshot: WorkspaceSnapshot; page: FramePage | undefined }) {
  const conversations = createMemo(() => presentConversations(props.snapshot.conversations));
  const needsYou = createMemo(() => conversations().filter((c) => c.state === "needs-you" || c.state === "interrupted").length);
  /** The panel lists this workspace's conversations, as one group. */
  const list = createMemo((): ListSource => {
    const ws = props.snapshot.workspace;
    const rows = [...conversations()].sort(byRecent);
    return { status: "ready", error: null, groups: rows.length > 0 ? [{ slug: ws.slug, name: ws.name, rows }] : [] };
  });
  const plugins = usePlugins(() => props.snapshot.workspace.slug);
  /** The panes plugins lend the right bar, after Conversations and Activity. */
  const facts = useWorkFacts(() => plugins().data);
  const right = createMemo(() => rightPanes(plugins().data, facts()));
  const openRight = createMemo(() => {
    const key = rightPaneParam();
    return key === null || key === "activity" ? null : (right().find((p) => p.key === key) ?? null);
  });
  const openRightKey = createMemo(() => openRight()?.key ?? null);
  /** Where the work area stands, read only, for a right pane's view. */
  const routeInfo = createMemo((): RouteInfo => {
    const r = route();
    return r.name === "workspace" ? { tab: r.tab, path: r.path, query: pluginQuery() } : { tab: null, path: [], query: {} };
  });
  // From regular width the tabs stand in the rail beside the page, a Settings page included; under
  // it, in the top bar.
  const layout = createBarLayout();
  return (
    <>
      <div class={WITH_RAIL} data-part="frame-row">
        <Show when={layout() === "regular"}>
          <TabsRail slug={props.snapshot.workspace.slug} />
        </Show>
        <FrameShell workspace={props.snapshot.workspace.slug}>
          <Show
            when={props.page}
            fallback={
              <PageColumn fixed>
                {/* The tab's pane and its page take turns under 40rem (WorkArea.tsx, Panes.tsx's PANE_TURNS_BELOW). */}
                <WorkArea slug={props.snapshot.workspace.slug} name={props.snapshot.workspace.name} />
              </PageColumn>
            }
          >
            {(page) => <PageColumn>{page().render(props.snapshot)}</PageColumn>}
          </Show>

          <aside class={cx(DOCK, CONVERSATIONS_PANE)} aria-label="Conversations" id="conversations-panel">
            <Splitter />
            <InjectPlace place="sidebar.top" />
            <Replaceable id="workspace.dock">
              <Dock workspace={props.snapshot.workspace} list={list()} />
            </Replaceable>
            <InjectPlace place="sidebar.bottom" />
          </aside>

          {/* Shown in place of the conversations, which stay mounted (Layout.tsx hides them). */}
          <Show when={rightPaneParam() === "activity"}>
            <ActivityPane
              slug={props.snapshot.workspace.slug}
              settings={props.snapshot.workspace.settings}
              onCollapse={collapseRight}
            />
          </Show>

          <Show when={openRightKey()} keyed>
            {(k) => (
              <Show when={openRight()?.key === k ? openRight() : null}>
                {(entry) => (
                  <RightPane workspace={props.snapshot.workspace.slug} snapshot={plugins().data} entry={entry()} route={routeInfo()} onCollapse={collapseRight} />
                )}
              </Show>
            )}
          </Show>

          <ConversationsRail needsYou={needsYou()} withActivity panes={right()} />
        </FrameShell>
      </div>

      <Replaceable id="shell.statusBar">
        <StatusBar snapshot={props.snapshot} />
      </Replaceable>

      <PhoneTabbar
        pageLabel={props.page?.label ?? props.snapshot.workspace.name}
        pageIcon={<Show when={props.page} fallback={<PageIcon />}>{(page) => page().icon()}</Show>}
        needsYou={needsYou()}
        withActivity
        panes={right()}
      />
    </>
  );
}
