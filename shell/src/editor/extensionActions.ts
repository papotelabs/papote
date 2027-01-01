// What a click on a gutter marker or a lens item does (wiki: Code editor widget, "Extension
// points"): a `link` is followed, an in-app route in place and an `https:` address as a web link (state/external.ts). A
// contributor's `handler` and a `popover` are not run yet (the core cannot call one contribution;
// `ui-slot` hosts only `shell.viewer`), so they are drawn as text, not as buttons.

import type { EditorAction } from "@papote/plugin";
import { openExternal } from "../state/external";
import { navigate } from "../state/router";
import { safeHttpsUrl } from "../state/storePage";
import { statusLinkRoute } from "../state/statusLink";

/** The link the shell can follow, or null (none, or an action not run yet). */
export function linkOf(action: EditorAction | null): string | null {
  if (!action || !("link" in action)) return null;
  return statusLinkRoute(action.link) ?? safeHttpsUrl(action.link);
}

/** Follows a link `linkOf` accepted. */
export function follow(link: string): void {
  if (link.startsWith("https:")) void openExternal(link);
  else navigate(link);
}

/** A button that follows `link`, or a span when there is none. */
export function actionElement(action: EditorAction | null, cls: string): HTMLElement {
  const link = linkOf(action);
  const el = document.createElement(link ? "button" : "span");
  el.className = cls;
  if (link && el instanceof HTMLButtonElement) {
    el.type = "button";
    el.addEventListener("click", (e) => {
      e.preventDefault();
      follow(link);
    });
  }
  return el;
}
