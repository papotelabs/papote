// The head of Settings › Marketplace, in its two views (wiki: Plugin runtime, "As built: the
// workspace's Plugins page"): the whole Marketplace, "every workspace", with a link to this
// workspace's plugins; or the plugins added to the `?ws` workspace (`?show=added`, which
// `/w/<ws>/plugins[/catalogue]` leads to), with its workspace picker and a link back to the whole
// Marketplace. Both links keep the search (`q`). Mockups: settings-marketplace's "This
// workspace's plugins ›", plugin-catalogue's "Browse the marketplace ›".

import type { Workspace } from "@bindings/Workspace";
import { Show } from "solid-js";
import { followLink, marketplaceHref } from "../../state/router";
import { BADGE_NON, PAGE_HEAD, PAGE_TITLE } from "./look";
import { TOOL_LINK } from "../dock/look";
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
              <h1>Marketplace</h1>
              <span class={BADGE_NON} title="Applies to this Papote, every workspace">every workspace</span>
            </div>
            <p>
              Plugins from every source this Papote trusts, for any of its workspaces.{" "}
              {other("This workspace's plugins ›", "show-workspace-plugins")}
            </p>
          </>
        }
      >
        <div class={PAGE_TITLE}>
          <h1>This workspace's plugins</h1>
          <WorkspaceScope workspace={props.workspace} />
        </div>
        <p>
          The plugins added to {props.workspace.name}, from the Marketplace.{" "}
          {other("Browse the marketplace ›", "browse-marketplace")}
        </p>
      </Show>
    </div>
  );
}
