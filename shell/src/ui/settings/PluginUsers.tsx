// "Who uses it" on a plugin's settings page (mockup generic/plugin-settings.html): the workspaces
// it is added to, from the topic `workspaces` (`WorkspaceEntry.plugins`), each a link to the same
// page in that workspace; then the plugins of this workspace whose `requires` names it
// (`PluginView.requiredBy`), as the mockup's "plugin" rows. The mockup's glue rows (a workspace
// customisation linking to it) have no data yet and are not drawn.

import type { PluginRef } from "@bindings/PluginRef";
import { For, Match, Show, Switch, createMemo } from "solid-js";
import { workspaces } from "../../state/client";
import { workspacesUsing } from "../../state/pluginPage";
import { followLink, pluginSettingsHref } from "../../state/router";
import { WorkspaceAvatar } from "../brand/Avatar";
import { Glyph } from "../lib";
import { TOOL_LINK } from "../dock/look";
import { BADGE_PLUG, LOADING_LINE, NMAIN, NMETA } from "../look";
import { CARD } from "./look";
import { PP_END, PP_HERE, PP_ICON, PP_LIST, PP_NOTE, PP_ROW, PP_SUB } from "./pluginPageLook";
import { st } from "./pluginSettingsStrings";

export function PluginUsers(props: { plugin: string; name: string; workspace: string; workspaceName: string; requiredBy: readonly PluginRef[] }) {
  const using = createMemo(() => workspacesUsing(workspaces.list, props.plugin));
  return (
    <section class={CARD} aria-labelledby="pp-users-h" data-part="users">
      <h2 id="pp-users-h">{st("users.h")}</h2>
      <h3 class={PP_SUB}>{st("users.workspaces")}</h3>
      <Switch>
        <Match when={workspaces.status === "error"}>
          <p class="m-0 text-xs text-bad-text" role="alert">{st("users.failed", { message: workspaces.error ?? "" })}</p>
        </Match>
        <Match when={workspaces.status !== "ready" && using().length === 0}>
          <output class={LOADING_LINE}>{st("users.loading")}</output>
        </Match>
        <Match when={true}>
          <ul class={PP_LIST}>
            <For each={using()}>
              {(w) => {
                const href = () => pluginSettingsHref(props.plugin, w.slug);
                const here = () => w.slug === props.workspace;
                return (
                  <li class={PP_ROW} data-user-workspace={w.slug}>
                    <WorkspaceAvatar slug={w.slug} avatar={w.avatar} size={24} />
                    <div class={NMAIN}>
                      <b>{w.name}</b>
                      <span class={`${NMETA} font-mono`}>/w/{w.slug}</span>
                    </div>
                    <span class={PP_END}>
                      <Show
                        when={!here()}
                        fallback={<span class={PP_HERE} aria-current="page">{st("users.here")}</span>}
                      >
                        <a
                          class={TOOL_LINK}
                          href={href()}
                          aria-label={st("users.openLabel", { plugin: props.name, workspace: w.name })}
                          onClick={(e) => { followLink(e, href()); }}
                        >
                          {st("users.open")}
                        </a>
                      </Show>
                    </span>
                  </li>
                );
              }}
            </For>
          </ul>
        </Match>
      </Switch>
      <h3 class={PP_SUB}>{st("users.plugins", { workspace: props.workspaceName })}</h3>
      <Show when={props.requiredBy.length > 0} fallback={<p class={PP_NOTE}>{st("users.noPlugins", { workspace: props.workspaceName })}</p>}>
        <ul class={PP_LIST}>
          <For each={props.requiredBy}>
            {(p) => {
              const href = () => pluginSettingsHref(p.id, props.workspace);
              return (
                <li class={PP_ROW} data-user-plugin={p.id}>
                  <Glyph name="plug" class={PP_ICON} />
                  <div class={NMAIN}>
                    <a class={TOOL_LINK} href={href()} onClick={(e) => { followLink(e, href()); }}><b>{p.name ?? p.id}</b></a>
                  </div>
                  <span class={`${BADGE_PLUG} ${PP_END}`}>{st("users.pluginBadge")}</span>
                </li>
              );
            }}
          </For>
        </ul>
      </Show>
    </section>
  );
}
