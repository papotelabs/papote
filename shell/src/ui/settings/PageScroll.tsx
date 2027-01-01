// The Settings page's scroll, kept per page (ui/lib/keptScroll.ts): the column around the page
// comes back where each page was read, after a page switch, a reload or a restart. A Papote page
// (General, Notifications…) is this machine's; the others are a workspace's, kept in it and pruned
// with it. A `#<anchor>` link wins: SettingsView stops the restore before it brings the part into view.

import { createMemo } from "solid-js";
import { KeptScopeContext, type KeptElementScope } from "../lib/useKept";
import { useKeptScroll } from "../lib/keptScroll";

/** The kept name of a Settings page's scroll: its place in the address, the workspace left out. */
export function pageScrollName(route: readonly unknown[]): string {
  return `settings.page:${JSON.stringify(route)}`;
}

/** Where a Settings page's scroll is kept: this machine for the Papote category, else the workspace. */
export function pageScrollScope(category: string | null, workspace: string): KeptElementScope | null {
  return category === "papote" ? null : { scope: "workspace", id: workspace };
}

/**
 * Keeps the scroll of the column around it under `name`. `bind` receives what stops a restore
 * under way, for a link that brings a part of the page into view.
 */
export function PageScroll(props: { name: string; category: string | null; workspace: string; bind: (stop: () => void) => void }) {
  const scope = createMemo(() => pageScrollScope(props.category, props.workspace), null, {
    equals: (a, b) => a?.id === b?.id && a?.scope === b?.scope,
  });
  return (
    <KeptScopeContext.Provider value={scope}>
      <Kept name={props.name} bind={props.bind} />
    </KeptScopeContext.Provider>
  );
}

function Kept(props: { name: string; bind: (stop: () => void) => void }) {
  const ref = useKeptScroll(() => props.name, { nearest: true });
  // eslint-disable-next-line solid/reactivity -- handed once, at the build
  props.bind(ref.stop);
  return <span hidden data-part="page-scroll" ref={ref} />;
}
