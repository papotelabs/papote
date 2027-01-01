// What a view's `ui-menu-item` does by itself when the person chooses it, beside its `select`
// (wiki: Remote rendering, "Leaving the view: an address, the clipboard"): `open`, an `https:`
// address opened as a web link (state/external.ts: the Browser tab or the system's browser), or `copyText`, put on the clipboard. The shell acts in
// the person's own press of the item, so no gesture window applies. The item shows where it goes
// (the host, "github.com ↗") and the whole address on hover, as a link does (`externalTitle`). An
// item that cannot act (another scheme, both props, a copy without `clipboard.write`) is drawn
// disabled and said once in the console, for the view's author.

import { createEffect, on } from "solid-js";
import { externalTitle, openExternal } from "../../state/external";
import { usePlugins } from "../../state/plugins";
import { toasts } from "../../state/toasts";
import type { ElementNode } from "../../plugins/tree";
import { COPY_WORDS, copyWithGrant } from "../lib/copy/copyModel";
import { menuItemAct } from "./menuItemActModel";
import type { Ctx } from "./remoteCtx";
import { pluginOf } from "./viewHelpers";

/** The owner of the toasts a menu item's failed copy shows. */
const OWNER = {};

/**
 * The look and the action of one drawn item: `disabled` adds to the view's own, `detail` and
 * `title` show the address, `run` acts (call it in the press, before telling the view).
 */
export function useMenuItemAct(item: () => ElementNode, ctx: Ctx) {
  const plugins = usePlugins(() => ctx.workspace);
  const plugin = () => pluginOf(plugins().data?.plugins, ctx.plugin);
  const act = () => menuItemAct(item().props, plugin()?.host);
  createEffect(on(() => { const a = act(); return a.kind === "refused" ? a.why : null; }, (why) => {
    if (why !== null) console.warn(`Papote: ${ctx.plugin}: ${why}; the item is drawn disabled.`);
  }));
  return {
    disabled: () => act().kind === "refused",
    detail: () => { const a = act(); return a.kind === "open" ? `${a.host} ↗` : undefined; },
    title: (label: string) => { const a = act(); return a.kind === "open" ? externalTitle(a.href, label) : undefined; },
    run: () => {
      const a = act();
      if (a.kind === "open") void openExternal(a.href);
      if (a.kind !== "copy") return;
      void copyWithGrant(plugin()?.host, a.text, typeof navigator === "undefined" ? undefined : navigator.clipboard).then((failure) => {
        if (failure) toasts.pushView(OWNER, "menu-copy", plugin()?.name ?? ctx.plugin, { text: failure.message || COPY_WORDS["clipboard-failed"], tone: "danger" }, null);
      });
    },
  };
}
