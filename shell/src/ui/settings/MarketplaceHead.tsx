// The head of Settings › Marketplace, in its two views (wiki: Plugin runtime, "As built: the
// workspace's Plugins page"): the whole Marketplace, "every workspace", with a link to this
// workspace's plugins; or the plugins added to the `?ws` workspace (`?show=added`, which
// `/w/<ws>/plugins[/catalogue]` leads to), with its workspace picker and a link back to the whole
// Marketplace. Both links keep the search (`q`). Mockups: settings-marketplace's "This
// workspace's plugins ›", plugin-catalogue's "Browse the marketplace ›".

import type { Workspace } from "@bindings/Workspace";
import { Show } from "solid-js";
import { mx } from "../../state/marketStrings";
import { followLink, marketplaceHref } from "../../state/router";
import { PAGE_HEAD, PAGE_TITLE } from "./look";
import { TOOL_LINK } from "../dock/look";
import { ScopeBadge } from "./SettingsHead";
import { pageLabel } from "./settingsViewStrings";
import { WorkspaceScope } from "./WorkspaceScope";

export function MarketplaceHead(props: { workspace: Workspace; added: boolean; query: string | null }) {
  const otherHref = () => marketplaceHref(props.workspace.slug, props.query, !props.added);
  const other = (label: string, action: string) => (
    <a class={`${TOOL_LINK} whitespace-nowrap`} href={otherHref()} data-action={action} onClick={(e) => { followLink(e, otherHref()); }}>
      {label}
    </a>
  );
  return (
    <div class={PAGE_HEAD}>
      <Show
        when={props.added}
        fallback={
          <>
            <div class={PAGE_TITLE}>
              <h1>{pageLabel("plugins/marketplace")}</h1>
              <ScopeBadge scope="all" title={mx("head.scopeTitle")} />
            </div>
            <p>
              {mx("head.intro")}{" "}
              {other(mx("head.toAdded"), "show-workspace-plugins")}
            </p>
          </>
        }
      >
        <div class={PAGE_TITLE}>
          <h1>{mx("head.addedTitle")}</h1>
          <ScopeBadge scope="workspace" workspace={props.workspace.name} />
          <WorkspaceScope workspace={props.workspace} />
        </div>
        <p>
          {mx("head.addedIntro", { workspace: props.workspace.name })}{" "}
          {other(mx("head.toAll"), "browse-marketplace")}
        </p>
      </Show>
    </div>
  );
}
