// A plugin's settings page's head (mockup generic/plugin-settings.html): its tile, name, version,
// scope and workspace picker; its whole description and the page's lede; its process in this
// workspace; and, while it is added here, Open (its tab, when it lends one the tab strip shows)
// and Remove… (the same confirmation as the Marketplace's, PluginChangeDialog). Once removed, the
// page says it is not added (PluginSettings).

import type { PluginView } from "@bindings/PluginView";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Show } from "solid-js";
import { nameIn } from "../../state/pluginAdmin";
import { shownTabOf } from "../../state/pluginPage";
import { usePlugins } from "../../state/plugins";
import { followLink, workspaceHref } from "../../state/router";
import { tabPrefs } from "../../state/tabOrder";
import { ButtonLink } from "../lib";
import { BADGE_NON, PAGE_HEAD, PAGE_TITLE } from "./look";
import { InlineMarkdown } from "./InlineMarkdown";
import { PluginChangeButton } from "./PluginChangeButton";
import { PluginLogo } from "./PluginLogo";
import { PP_HEAD, PP_HEAD_ACTS, PP_HEAD_LOGO, PP_HEAD_TITLE, PP_HEAD_WORDS } from "./pluginPageLook";
import { st } from "./pluginSettingsStrings";
import { ProcessLine } from "./ProcessLine";
import { ScopeBadge } from "./SettingsHead";
import { WorkspaceScope } from "./WorkspaceScope";

export function PluginPageHead(props: { plugin: string; snapshot: WorkspaceSnapshot; view: PluginView | undefined; name: string }) {
  const ws = () => props.snapshot.workspace;
  const plugins = usePlugins(() => ws().slug);
  const openHref = () => {
    if (!props.view?.added) return null;
    const segment = shownTabOf(plugins().data, props.plugin, tabPrefs(ws().slug).hidden);
    return segment === null ? null : workspaceHref(ws().slug, null, segment);
  };
  return (
    <div class={PAGE_HEAD}>
      <div class={PP_HEAD}>
        <span class={PP_HEAD_LOGO}>
          <PluginLogo plugin={props.plugin} name={props.name} logo={props.view?.logo} icon={props.view?.icon} mark={props.view?.mark} size="md" />
        </span>
        <div class={`${PAGE_TITLE} ${PP_HEAD_TITLE}`}>
          <h1>{props.name}</h1>
          <Show when={props.view?.version}>{(v) => <span class={BADGE_NON}>v{v()}</span>}</Show>
          <ScopeBadge scope="workspace" workspace={ws().name} />
        </div>
        {/* Under the first line, as wide as the title and the actions together. */}
        <div class={PP_HEAD_WORDS}>
          <WorkspaceScope workspace={ws()} />
          <Show when={props.view?.description.trim()}>{(d) => <p data-part="plugin-description"><InlineMarkdown text={d()} /></p>}</Show>
          <p>{st("page.lede", { plugin: props.name, workspace: ws().name })}</p>
        </div>
        <Show when={props.view?.added ? props.view : undefined}>
          {(v) => (
            <div class={PP_HEAD_ACTS} role="group" aria-label={st("page.actions", { plugin: props.name })}>
              <Show when={openHref()}>
                {(href) => (
                  <ButtonLink href={href()} aria-label={st("page.openLabel", { plugin: props.name })} data-action="open-plugin" onPress={(e) => { followLink(e, href()); }}>
                    {st("page.open")}
                  </ButtonLink>
                )}
              </Show>
              <PluginChangeButton
                emphasis="low"
                blockedBy={v().requiredBy}
                change={{
                  mode: "remove",
                  workspace: ws().slug,
                  workspaceName: ws().name,
                  plugin: props.plugin,
                  name: props.name,
                  nameOf: (id) => nameIn(plugins().data, id),
                }}
              />
            </div>
          )}
        </Show>
      </div>
      {/* Its process in this workspace: running, stopped idle (not an error), failed with Reload. */}
      <Show when={props.view?.added ? props.view : undefined}>
        {(v) => <ProcessLine plugin={v()} workspace={ws().slug} workspaceName={ws().name} idleMinutes={ws().settings.pluginIdleMinutes} />}
      </Show>
    </div>
  );
}
