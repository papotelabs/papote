// Settings (`/settings[/<category>]?ws=<workspace>`): the workspace's frame (conversations panel,
// status bar) around a page with the category list on the left (a row of pills on a phone) and the
// category's page. Which workspace: `?ws=`, or the first one, written back into the address.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Match, Show, Switch, createEffect, on } from "solid-js";
import { Dynamic } from "solid-js/web";
import { workspaces } from "../../state/client";
import { ring } from "../../state/links";
import { pluginList, usePlugins } from "../../state/plugins";
import { followLink, fragment, navigate, pluginSettingsHref, searchParam, settingsHref, settingsRouteHref, showAddedParam, workspaceParam } from "../../state/router";
import { SETTINGS_ROOT, anchorSelector } from "../../state/settingsAnchor";
import { PageColumn } from "../frame/Layout";
import { WorkspaceView } from "../frame/WorkspaceView";
import { GearIcon } from "../icons";
import { DEFAULT_CATEGORY, SETTINGS_CATEGORIES, categoryOf } from "./categories";
import { LAYOUT_SIDE, NAV_COUNT, PAGE, SETTINGS_MAIN, SIDENAV, SIDENAV_LABEL, SIDENAV_LINK } from "./look";
import { remoteOn } from "../../state/experimental";
import { sourcesState } from "../../state/pluginSources";
import { isOnThisComputer } from "../../state/sourceRows";
import { xp } from "../../state/experimentalStrings";
import { ExperimentalNote } from "./ExperimentalNote";
import { pluginUpdates } from "../../state/pluginUpdates";
import { uxCount } from "../../state/pluginUpdateStrings";
import { PluginSettingsPage } from "./PluginSettings";
import { st } from "./pluginSettingsStrings";
import { InstallPage } from "./InstallPage";
import { sv } from "./settingsViewStrings";
import { SourceInstallPage } from "./SourceInstallPage";
import type { McpPage, SourcePlugin } from "../../state/routes";
import { McpServers } from "./mcp/McpServers";
import { StorePage } from "./StorePage";
import { LOADING_LINE, NOTICE, NOTICE_BAD, VIEW_ERROR } from "../look";
import { Glyph } from "../lib";
import { cx } from "../lib/native";

/** `aria-current` of a sidebar entry: "page" on its own page, "true" while a store page under it shows. */
function ariaCurrent(isCurrent: boolean, onStorePage: boolean): "page" | "true" | undefined {
  if (!isCurrent) return undefined;
  return onStorePage ? "true" : "page";
}

/** The left list's groups, in the order their first category comes. */
const GROUPS = [...new Set(SETTINGS_CATEGORIES.map((c) => c.group))];

export function SettingsView(props: { category: string | null; plugin: string | null; install: boolean; installFrom: SourcePlugin | null; mcp: McpPage | null; workspace: string | null }) {
  // Puts the workspace (and the default category) in the address, so a reload keeps the place.
  createEffect(() => {
    const ws = props.workspace;
    if (ws !== null && workspaceParam() === null) {
      navigate(settingsRouteHref(props.install ? { category: props.category, plugin: props.plugin, install: true, ...(props.installFrom ? { from: props.installFrom } : {}) } : { category: props.category, plugin: props.plugin, ...(props.mcp ? { mcp: props.mcp } : {}) }, DEFAULT_CATEGORY, ws, searchParam(), showAddedParam()), { replace: true });
    }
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
              render: (snapshot) => <SettingsPage category={props.category} plugin={props.plugin} install={props.install} installFrom={props.installFrom} mcp={props.mcp} snapshot={snapshot} />,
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

function SettingsPage(props: { category: string | null; plugin: string | null; install: boolean; installFrom: SourcePlugin | null; mcp: McpPage | null; snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  const current = () => categoryOf(props.category);
  // "Plugins in <workspace>": one entry per plugin added here (wiki: Plugin manifest, "The form").
  const plugins = usePlugins(slug);
  const added = () => pluginList(plugins().data).filter((p) => p.added !== null);
  const pluginPage = () => (props.category === "plugins" ? props.plugin : null);
  // `#<anchor>` in the address: that part of the page, once drawn, is brought into view and ringed
  // (state/settingsAnchor.ts). Again when the page or the fragment changes.
  createEffect(on([fragment, () => props.category, () => props.plugin, slug], ([f]) => {
    const selector = anchorSelector(f);
    // After the page's own first scroll (a store page starts at its top).
    if (selector !== null) requestAnimationFrame(() => { ring(selector, SETTINGS_ROOT); });
  }));
  return (
    <main class={PAGE} id="settings" data-settings-category={current()?.id ?? props.category ?? ""}>
      <div class={LAYOUT_SIDE}>
        <nav class={SIDENAV} aria-label={sv("title")}>
          <For each={GROUPS}>
            {(group) => (
              <>
                <span class={SIDENAV_LABEL}>{group}</span>
                <For each={SETTINGS_CATEGORIES.filter((c) => c.group === group)}>
                  {(c) => (
                    <a
                      class={SIDENAV_LINK}
                      href={settingsHref(c.id, slug())}
                      // A store page is under Marketplace: its entry stays marked, as the section.
                      aria-current={ariaCurrent(current()?.id === c.id, props.plugin !== null || props.mcp !== null)}
                      data-category={c.id}
                      onClick={(e) => { followLink(e, settingsHref(c.id, slug())); }}
                    >
                      <Glyph name={c.icon} /> {c.label}
                      <Show when={c.id === "marketplace" && pluginUpdates.offers.length > 0}>
                        <span class={NAV_COUNT} title={uxCount("nav.count", pluginUpdates.offers.length)} data-part="update-count">
                          <span aria-hidden="true">{pluginUpdates.offers.length}</span>
                          <span class="sr-only">{uxCount("nav.count", pluginUpdates.offers.length)}</span>
                        </span>
                      </Show>
                    </a>
                  )}
                </For>
              </>
            )}
          </For>
          <Show when={added().length > 0}>
            <span class={SIDENAV_LABEL}>{st("nav.plugins", { workspace: props.snapshot.workspace.name })}</span>
            <For each={added()}>
              {(p) => (
                <a
                  class={SIDENAV_LINK}
                  href={pluginSettingsHref(p.id, slug())}
                  aria-current={pluginPage() === p.id ? "page" : undefined}
                  data-plugin-settings-link={p.id}
                  onClick={(e) => { followLink(e, pluginSettingsHref(p.id, slug())); }}
                >
                  <Glyph name="plug" /> {p.name}
                </a>
              )}
            </For>
          </Show>
        </nav>
        <Show when={pluginPage() === null} fallback={<Show when={pluginPage()} keyed>{(plugin) => <PluginSettingsPage plugin={plugin} snapshot={props.snapshot} />}</Show>}>
          <Show
            when={current()}
            fallback={
              <div class={NOTICE_BAD} role="alert" data-view-error="settings-category">
                {sv("noPage", { category: props.category ?? "" })}{" "}
                <a
                  href={settingsHref(DEFAULT_CATEGORY, slug())}
                  onClick={(e) => { followLink(e, settingsHref(DEFAULT_CATEGORY, slug())); }}
                >
                  {sv("toDefault")}
                </a>
              </div>
            }
          >
            {(c) => (
              <Switch fallback={<Dynamic component={c().page} snapshot={props.snapshot} />}>
                {/* Installing from a network source needs Remote marketplace (Settings › Experimental): off, the line saying so; an offline export installs either way. */}
                <Match when={c().id === "marketplace" && props.install && props.installFrom !== null && !installable(props.installFrom)}>
                  <div class={SETTINGS_MAIN} data-settings-page="install-from-source">
                    <ExperimentalNote text={xp("off.remote")} workspace={slug()} flag="remoteMarketplace" />
                  </div>
                </Match>
                <Match when={c().id === "marketplace" && props.install ? props.installFrom : null}>
                  {(from) => <SourceInstallPage from={from()} snapshot={props.snapshot} />}
                </Match>
                <Match when={c().id === "marketplace" && props.install}>
                  <InstallPage snapshot={props.snapshot} />
                </Match>
                <Match when={c().id === "mcp"}>
                  <McpServers page={props.mcp} snapshot={props.snapshot} />
                </Match>
                <Match when={c().id === "marketplace" ? props.plugin : null} keyed>
                  {(plugin) => <StorePage plugin={plugin} snapshot={props.snapshot} />}
                </Match>
              </Switch>
            )}
          </Show>
        </Show>
      </div>
    </main>
  );
}
