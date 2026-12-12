// What a view's `ui-menu-item` does by itself when chosen, decided from its props alone (wiki:
// Remote rendering, "Leaving the view: an address, the clipboard"); menuItemAct.ts draws and runs it.

import { httpsHref } from "@papote/plugin";
import { copyTextOf, mayCopy } from "../lib/copy/copyModel";

export type MenuItemAct =
  | { kind: "none" }
  | { kind: "open"; href: string; host: string }
  | { kind: "copy"; text: string }
  /** `why`: for the console, in the author's terms. */
  | { kind: "refused"; why: string };

const given = (value: unknown) => value !== undefined && value !== null;

/** What an item with these props does when chosen; `grant`: the plugin's, as the core serves it (`PluginView.host`). */
export function menuItemAct(props: Record<string, unknown>, grant: readonly string[] | undefined): MenuItemAct {
  const open = props.open;
  const copy = props.copyText;
  if (given(open) && given(copy)) return { kind: "refused", why: "a ui-menu-item takes open or copyText, not both" };
  if (given(open)) {
    const href = httpsHref(open);
    return href === null ? { kind: "refused", why: "a ui-menu-item's open must be an https: address" } : { kind: "open", href, host: new URL(href).host };
  }
  if (!given(copy)) return { kind: "none" };
  if (typeof copy !== "string") return { kind: "refused", why: "a ui-menu-item's copyText must be a string" };
  if (!mayCopy(grant)) return { kind: "refused", why: "a ui-menu-item's copyText needs the grant capability:clipboard.write" };
  return { kind: "copy", text: copyTextOf(copy) };
}
