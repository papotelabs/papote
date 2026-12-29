// "What it lends <workspace>" and "See its log" on a plugin's settings page (mockup
// generic/plugin-settings.html). What it lends is the manifest's contributions as
// `plugin.details` counts them (`adds`: slots with their entries' titles, tools, agents, offers),
// the store page's rows less its settings, each titled in words, never by its slot id (a slot of
// another plugin by that plugin's name); the mockup's on/off toggle per part is not drawn, the core has
// no way to switch one off ("Switch parts on and off", not built). See its log is a link to the
// workspace's Activity pane filtered on the plugin: the pane already pages and filters entries.

import { For, Match, Show, Switch, createMemo } from "solid-js";
import { activityHref } from "../../state/bellLinks";
import { lentRows } from "../../state/pluginPage";
import type { DetailsState } from "../../state/pluginDetails";
import { MAX_NAMES } from "../../state/storePage";
import { followLink } from "../../state/router";
import { Button, Glyph } from "../lib";
import { TOOL_LINK } from "../dock/look";
import { LOADING_LINE, NMAIN } from "../look";
import { CARD } from "./look";
import { PP_ICON, PP_LIST, PP_NOTE, PP_ROW } from "./pluginPageLook";
import { MP_VAL, MP_VALS } from "./storeLook";
import { st } from "./pluginSettingsStrings";

export function PluginLends(props: {
  details: DetailsState;
  name: string;
  workspaceName: string;
  /** A plugin's name, null when not known: a slot another plugin offers is named by it. */
  nameOf?: (plugin: string) => string | null;
  onRetry: () => void;
}) {
  const rows = createMemo(() => (props.details.status === "ready" ? lentRows(props.details.details.adds, props.nameOf) : []));
  const failed = () => (props.details.status === "error" ? props.details.message : null);
  return (
    <section class={CARD} aria-labelledby="pp-lends-h" data-part="lends">
      <h2 id="pp-lends-h">{st("lends.h", { workspace: props.workspaceName })}</h2>
      <Switch>
        <Match when={props.details.status === "loading"}>
          <output class={LOADING_LINE}>{st("lends.loading", { plugin: props.name })}</output>
        </Match>
        <Match when={failed()}>
          {(message) => (
            <p class="m-0 text-xs text-bad-text" role="alert">
              {st("lends.failed", { plugin: props.name, message: message() })}{" "}
              <Button emphasis="low" data-action="retry-plugin-lends" onPress={() => { props.onRetry(); }}>{st("page.retry")}</Button>
            </p>
          )}
        </Match>
        <Match when={rows().length === 0}>
          <p class={PP_NOTE}>{st("lends.none", { plugin: props.name })}</p>
        </Match>
        <Match when={true}>
          <ul class={PP_LIST}>
            <For each={rows()}>
              {(r) => (
                <li class={PP_ROW} data-lends={r.key}>
                  <Glyph name={r.icon} class={PP_ICON} />
                  <div class={NMAIN}>
                    <b>{r.title}</b>
                    <Show when={r.names.length > 0}>
                      <span class={MP_VALS}>
                        <For each={r.names.slice(0, MAX_NAMES)}>{(n) => <span class={MP_VAL}>{n}</span>}</For>
                        <Show when={r.names.length > MAX_NAMES}>
                          <span class={PP_NOTE}>{st("lends.more", { count: r.names.length - MAX_NAMES })}</span>
                        </Show>
                      </span>
                    </Show>
                  </div>
                </li>
              )}
            </For>
          </ul>
        </Match>
      </Switch>
    </section>
  );
}

export function PluginLog(props: { plugin: string; name: string; workspace: string; workspaceName: string }) {
  const href = () => activityHref(props.workspace, props.plugin);
  return (
    <section class={CARD} aria-labelledby="pp-log-h" data-part="log">
      <h2 id="pp-log-h">{st("log.h")}</h2>
      <p class={PP_NOTE}>{st("log.lede", { plugin: props.name, workspace: props.workspaceName })}</p>
      <p class="m-0 text-sm">
        <a class={TOOL_LINK} href={href()} data-action="plugin-activity" onClick={(e) => { followLink(e, href()); }}>
          <Glyph name="eye" /> {st("log.open", { plugin: props.name })}
        </a>
      </p>
    </section>
  );
}
