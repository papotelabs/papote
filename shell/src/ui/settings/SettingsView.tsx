// Settings (`/settings[/<category>/<page>]?ws=<workspace>`): the workspace's frame (conversations
// panel, status bar) around a page with the side list on the left (SettingsNav.tsx: the
// categories, the open one's sub-pages; rows of pills on a phone) and the sub-page, the category
// it is in written above its title. Which workspace: `?ws=`, or the first one, written back into
// the address; `/settings` alone is Workspace › Folder, written back too.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Match, Show, Switch, createEffect, createMemo, on } from "solid-js";
import { Dynamic } from "solid-js/web";
import { workspaces } from "../../state/client";
import { ring } from "../../state/links";
import { pluginList, usePlugins } from "../../state/plugins";
import { followLink, fragment, navigate, searchParam, settingsHref, settingsRouteHref, showAddedParam, workspaceParam } from "../../state/router";
import { SETTINGS_ROOT, anchorSelector } from "../../state/settingsAnchor";
import { ACCOUNTS_PAGE, DEFAULT_PAGE, MARKETPLACE_PAGE, MCP_PAGE, categoryOfPage, firstPage, isCategory, pageIdOf } from "../../state/settingsCategories";
import { NotFound } from "../brand/NotFound";
import { PageColumn } from "../frame/Layout";
import { WorkspaceView } from "../frame/WorkspaceView";
import { GearIcon } from "../icons";
import { SETTINGS_PAGES, settingsCategory } from "./categories";
import { LAYOUT_SIDE, PAGE, SETTINGS_COL, SETTINGS_MAIN } from "./look";
import { PageScroll, pageScrollName } from "./PageScroll";
import { scrollerOf } from "./reveal";
import { SettingsCrumbs, subPlace, type Crumb } from "./SettingsCrumbs";
import { connectedAccountsOn, experimental, mcpServersOn, pageGates, remoteOn } from "../../state/experimental";
import { sourcesState } from "../../state/pluginSources";
import { isOnThisComputer } from "../../state/sourceRows";
import { xp } from "../../state/experimentalStrings";
import { ExperimentalNote } from "./ExperimentalNote";
import { PluginSettingsPage } from "./PluginSettings";
import { InstallPage } from "./InstallPage";
import { SettingsNav, subCount, type NavPlace } from "./SettingsNav";
import { sv } from "./settingsViewStrings";
import { SourceInstallPage } from "./SourceInstallPage";
import type { McpPage, SourcePlugin } from "../../state/routes";
import { McpServers } from "./mcp/McpServers";
import { StorePage } from "./StorePage";
import { LOADING_LINE, NOTICE, VIEW_ERROR } from "../look";
import { cx } from "../lib/native";

/** What the address names, as the route reads it. */
interface Place {
  category: string | null;
  page: string | null;
  plugin: string | null;
  install: boolean;
  installFrom: SourcePlugin | null;
  mcp: McpPage | null;
}

export function SettingsView(props: Place & { workspace: string | null }) {
  // Puts the workspace (and the default page) in the address, so a reload keeps the place. The
  // fragment stays: it names the part of the page a link came for.
  createEffect(() => {
    const ws = props.workspace;
    if (ws === null || (workspaceParam() !== null && props.category !== null)) return;
    const base = { category: props.category, page: props.page, plugin: props.plugin };
    const route = props.install ? { ...base, install: true as const, ...(props.installFrom ? { from: props.installFrom } : {}) } : { ...base, ...(props.mcp ? { mcp: props.mcp } : {}) };
    navigate(`${settingsRouteHref(route, DEFAULT_PAGE, ws, searchParam(), showAddedParam())}${window.location.hash}`, { replace: true });
  });
  return (
    <Switch>
      <Match when={props.workspace}>
        {(slug) => (
          <WorkspaceView
            slug={slug()}
            page={{
              label: sv("title"),
              icon: () => <GearIcon />,
              render: (snapshot) => <SettingsPage category={props.category} page={props.page} plugin={props.plugin} install={props.install} installFrom={props.installFrom} mcp={props.mcp} snapshot={snapshot} />,
            }}
          />
        )}
      </Match>
      <Match when={workspaces.status === "loading"}>
        <PageColumn><output class={LOADING_LINE}>{sv("loading")}</output></PageColumn>
      </Match>
      <Match when={workspaces.status === "error"}>
        <PageColumn>
          <div class={VIEW_ERROR} role="alert">{sv("failed", { error: workspaces.error ?? "" })}</div>
        </PageColumn>
      </Match>
      <Match when={true}>
        <PageColumn>
          <output class={cx("block", NOTICE, "m-4")}>
            {sv("noWorkspace")}{" "}
            <a href="/" onClick={(e) => { followLink(e, "/"); }}>{sv("home")}</a>
          </output>
        </PageColumn>
      </Match>
    </Switch>
  );
}

/** Whether a plugin of this source can be installed now: any with Remote marketplace on, else an offline export or local folder. */
function installable(from: SourcePlugin): boolean {
  return remoteOn() || isOnThisComputer(sourcesState.sources.find((s) => s.id === from.source)?.kind);
}

function SettingsPage(props: Place & { snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  // `/settings` alone is Workspace › Folder, until the address says so.
  const pageId = () => (props.category === null ? DEFAULT_PAGE : pageIdOf(props.category, props.page));
  const current = () => SETTINGS_PAGES.find((p) => p.id === pageId());
  // A plugin's settings page, `/settings/plugins/<plugin>` (wiki: Plugin manifest, "The form").
  const pluginPage = () => (props.category === "plugins" && props.page === null ? props.plugin : null);
  /** The category the side list opens: the page's, or the address's when it names no page the tree has. */
  const category = () => {
    const id = pageId();
    if (id !== null) return categoryOfPage(id);
    return props.category !== null && isCategory(props.category) ? props.category : null;
  };
  const marketplace = () => pageId() === MARKETPLACE_PAGE;
  /** A page under the Marketplace or MCP servers, which draws its own crumbs. */
  const under = () => pluginPage() === null && (props.plugin !== null || props.install || props.mcp !== null);
  const place = (): NavPlace => ({ category: category(), page: pluginPage() === null ? pageId() : null, plugin: pluginPage(), under: under() });
  const plugins = usePlugins(slug);
  /**
   * The category the page is in and the page, above its title, when the side list shows the page
   * under it; then the place the page has open in it (the preset editor), the page a step back to it.
   */
  const crumb = (): { trail: Crumb[]; here: string } | null => {
    const c = category();
    // Experimental features names its category in its title, and keeps its head as it is when MCP servers joins the list.
    if (c === null || under() || pageId() === "experimental/features") return null;
    const list = pluginList(plugins().data);
    const sub = subPlace();
    if (sub === null && subCount(c, pageGates(), list.filter((p) => p.added !== null).length) <= 1) return null;
    const plugin = pluginPage();
    const here = plugin === null ? current()?.label : (list.find((p) => p.id === plugin)?.name ?? plugin);
    if (here === undefined) return null;
    const trail: Crumb[] = [{ label: settingsCategory(c).label, href: settingsHref(firstPage(c), slug()) }];
    if (sub === null) return { trail, here };
    const page = pageId();
    trail.push({ label: here, href: page === null ? "" : settingsHref(page, slug()), onPress: sub.back, action: sub.action });
    return { trail, here: sub.here };
  };
  let main: HTMLElement | undefined;
  /** Where the address stands, as one text: a change of it is another page. */
  const placeKey = createMemo(() => JSON.stringify([props.category, props.page, props.plugin, props.install, props.installFrom, props.mcp, slug()]));
  /** The page's scroll is kept under its place, the workspace left out (PageScroll.tsx scopes it). */
  const scrollName = () => pageScrollName([props.category, props.page, props.plugin, props.install, props.installFrom, props.mcp]);
  let stopScrollRestore = (): void => undefined;
  // Another page opens at its top, not at the scroll the last one was left at (PageScroll then
  // brings back where that page was read); a `#<anchor>` is brought into view instead, below.
  createEffect(on(placeKey, () => {
    const box = main && anchorSelector(fragment()) === null ? scrollerOf(main) : null;
    if (box) box.scrollTop = 0;
  }, { defer: true }));
  // `#<anchor>` in the address: that part of the page, once drawn, is brought into view and ringed
  // (state/settingsAnchor.ts). Again when the page or the fragment changes. It wins over the kept scroll.
  createEffect(on([fragment, () => props.category, () => props.page, () => props.plugin, slug], ([f]) => {
    const selector = anchorSelector(f);
    // After the page's own first scroll (a store page starts at its top).
    if (selector !== null) requestAnimationFrame(() => { stopScrollRestore(); ring(selector, SETTINGS_ROOT); });
  }));
  return (
    <main class={PAGE} id="settings" ref={(el) => { main = el; }} data-settings-category={category() ?? props.category ?? ""} data-settings-at={pageId() ?? ""}>
      <PageScroll name={scrollName()} category={props.category} workspace={slug()} bind={(stop) => { stopScrollRestore = stop; }} />
      <div class={LAYOUT_SIDE}>
        <SettingsNav place={place()} snapshot={props.snapshot} />
        <div class={SETTINGS_COL}>
          <Show when={crumb()}>
            {(c) => <SettingsCrumbs label={sv("crumbs")} trail={c().trail} here={c().here} data-part="settings-crumb" />}
          </Show>
          <Switch
            fallback={
              // An address naming no page of the tree: said in place of the page, the side list kept.
              <NotFound title={sv("noPage")} line={sv("noPageLine")} action={sv("toDefault")} href={settingsHref(DEFAULT_PAGE, slug())} name="settings-page" />
            }
          >
            <Match when={pluginPage()} keyed>
              {(plugin) => <PluginSettingsPage plugin={plugin} snapshot={props.snapshot} />}
            </Match>
            {/* Installing from a network source needs Remote marketplace (Experimental › Features): off, the line saying so; an offline export installs either way. */}
            <Match when={marketplace() && props.install && props.installFrom !== null && !installable(props.installFrom)}>
              <div class={SETTINGS_MAIN} data-settings-page="install-from-source">
                <ExperimentalNote text={xp("off.remote")} workspace={slug()} flag="remoteMarketplace" />
              </div>
            </Match>
            <Match when={marketplace() && props.install ? props.installFrom : null}>
              {(from) => <SourceInstallPage from={from()} snapshot={props.snapshot} />}
            </Match>
            <Match when={marketplace() && props.install}>
              <InstallPage snapshot={props.snapshot} />
            </Match>
            <Match when={marketplace() ? props.plugin : null} keyed>
              {(plugin) => <StorePage plugin={plugin} snapshot={props.snapshot} />}
            </Match>
            {/* MCP servers is behind its flag (Experimental › Features), off until read: nothing is asked of the server meanwhile. */}
            <Match when={pageId() === MCP_PAGE && experimental.load.status === "loading"}>
              <output class={LOADING_LINE}>{xp("list.loading")}</output>
            </Match>
            <Match when={pageId() === MCP_PAGE && !mcpServersOn()}>
              <div class={SETTINGS_MAIN} data-settings-page="mcp-off">
                <ExperimentalNote text={xp("off.mcpServers")} workspace={slug()} flag="mcpServers" />
              </div>
            </Match>
            <Match when={pageId() === MCP_PAGE}>
              <McpServers page={props.mcp} snapshot={props.snapshot} />
            </Match>
            {/* Connected accounts too: off, the line saying so; the saved accounts stay. */}
            <Match when={pageId() === ACCOUNTS_PAGE && experimental.load.status === "loading"}>
              <output class={LOADING_LINE}>{xp("list.loading")}</output>
            </Match>
            <Match when={pageId() === ACCOUNTS_PAGE && !connectedAccountsOn()}>
              <div class={SETTINGS_MAIN} data-settings-page="accounts-off">
                <ExperimentalNote text={xp("off.connectedAccounts")} workspace={slug()} flag="connectedAccounts" />
              </div>
            </Match>
            <Match when={current()}>
              {(c) => <Dynamic component={c().page} snapshot={props.snapshot} />}
            </Match>
          </Switch>
        </div>
      </div>
    </main>
  );
}
