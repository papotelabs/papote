// A plugin's tab in the work area (`shell.tab`), at `/w/<ws>/<tab>[/<plugin path>][?<query>]`:
// the plugin's view, or its failure with Reload. The view runs while the tab is shown and is
// disposed when it is left; a move of the address under the tab reaches it as `context`, and
// its `navigate` moves the address (wiki: URL format, "A plugin's part of the address"). A web link
// the person clicked into the tab adds `clickedLink` to that one context (state/clickedLink.ts).

import { Show, untrack } from "solid-js";
import { withWorktree } from "../../plugins/navigate";
import type { NavigateMessage } from "../../plugins/protocol";
import { clickDelivered, clickedLinkFor } from "../../state/clickedLink";
import { tabHref, type PluginQuery } from "../../state/pluginAddress";
import type { PluginTab } from "../../state/plugins";
import { currentAddress, currentSearch } from "../../state/router";
import { tabt } from "../../state/tabStrings";
import { PageHeading } from "../frame/PageHeading";
import { Button, Glyph } from "../lib";
import { cx } from "../lib/native";
import { InvestigateError } from "../InvestigateButton";
import { createPluginReload } from "./pluginReload";
import { RemoteView } from "./RemoteView";
import { followNavigate } from "./viewHelpers";
import { KeptHostScroll, pageScrollName } from "./hostScroll";
import { TAB_PAGE, VIEW_FAILED_PAGE, VIEW_FAILED_REASON } from "./viewLook";

/**
 * `workspaceName` names the page's level-one heading with the tab's title (PageHeading.tsx), the
 * page's own unless the view draws one. `onNavigated` hears each `navigate` of the view once
 * followed (WorkArea.tsx: a route naming a pane brings its list back, state/paneTurn.ts). The page
 * takes the focus when it takes a narrow work area over (`tabindex="-1"`, no ring of its own).
 */
export function PluginTabPage(props: { workspace: string; workspaceName: string; entry: PluginTab; path: string[]; query: PluginQuery; onNavigated?: (m: NavigateMessage) => void }) {
  const plugin = () => props.entry.plugin;
  /**
   * `path` and `query` replace the tab's part (the shell's own parameters stay); `route` goes
   * anywhere in the app, the open conversation and the worktree kept within this workspace
   * (`followNavigate`); `worktree` sets `wt` on where either leads, or on the tab as it stands.
   */
  const tabAddress = (m: NavigateMessage) =>
    m.path === undefined && m.query === undefined
      ? currentAddress() + location.hash
      : tabHref(props.workspace, props.entry.segment, m.path ?? props.path, m.query ?? props.query, currentSearch());
  const onNavigate = (m: NavigateMessage) => {
    followNavigate(withWorktree(m.route ?? tabAddress(m), m), m);
    props.onNavigated?.(m);
  };
  /** The web link the person just clicked into this tab (state/clickedLink.ts), told the view once as `clickedLink`. */
  const clicked = {
    facts: () => {
      const url = clickedLinkFor(props.workspace, plugin().id, props.query);
      return url === null ? null : { clickedLink: url };
    },
    taken: () => {
      const url = untrack(() => clickedLinkFor(props.workspace, plugin().id, props.query));
      if (url !== null) clickDelivered(url);
    },
  };
  // The page's scroll, kept per place inside the tab (hostScroll.tsx).
  const owner = () => ({ workspace: props.workspace, plugin: plugin().id, view: `shell.tab:${props.entry.tab.id}` });
  return (
    <KeptHostScroll owner={owner()} name={() => pageScrollName(props.path, props.query)}>
      {(scroll) => (
        <main ref={scroll} class={cx(TAB_PAGE, "outline-none")} id="work-area" tabindex="-1" data-slot="shell.tab" data-plugin={plugin().id} data-tab={props.entry.tab.id}>
          <PageHeading text={tabt("page.heading", { title: props.entry.tab.title, workspace: props.workspaceName })} />
          <Show
            when={plugin().state !== "failed"}
            fallback={<PluginFailed workspace={props.workspace} id={plugin().id} name={plugin().name} error={plugin().error} />}
          >
            <RemoteView
              workspace={props.workspace}
              plugin={plugin().id}
              pluginName={plugin().name}
              path={props.entry.tab.view}
              viewId={props.entry.tab.id}
              slot="shell.tab"
              context={{ tab: props.entry.tab.id, path: props.path, query: props.query }}
              once={clicked}
              onNavigate={onNavigate}
              label={props.entry.tab.title}
            />
          </Show>
        </main>
      )}
    </KeptHostScroll>
  );
}

export function PluginFailed(props: { workspace: string; id: string; name: string; error: string | null }) {
  const { busy, error, reload } = createPluginReload(() => props.workspace, () => props.id);
  return (
    <div class={VIEW_FAILED_PAGE} role="alert" data-plugin-failed={props.id}>
      <p><Glyph name="triangle-alert" /> <b>{props.name} failed.</b></p>
      <Show when={props.error}>{(e) => <pre class={VIEW_FAILED_REASON} data-plugin-failed-reason="">{e()}</pre>}</Show>
      <div class="flex flex-wrap items-center gap-2">
        <Button tone="primary" disabled={busy()} data-action="reload-plugin" onPress={() => void reload()}>
          Reload
        </Button>
        <InvestigateError
          surface="view-failed"
          area="Plugin tab"
          message={[`${props.name} failed.`, props.error ?? ""].filter((s) => s !== "").join("\n")}
          plugin={props.id}
          details={{ Workspace: props.workspace }}
        />
      </div>
      <Show when={error()}>{(m) => <><p class="text-xs text-bad-text">{m()}</p><InvestigateError surface="view-failed" area="Plugin tab: reload" message={m()} plugin={props.id} details={{ Workspace: props.workspace }} /></>}</Show>
    </div>
  );
}
