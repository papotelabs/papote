// What a view's `ui-browser` props mean (the bridge is RemoteBrowser.tsx), pure so it is tested
// without a page.

import type { BrowserPageOwner } from "@bindings/BrowserPageOwner";
import type { PictureFill } from "../../state/screencastLayout";

/** The `page` prop as a page owner: the person's active tab unless it names a tab or a conversation. */
export function pageOf(value: unknown): BrowserPageOwner {
  if (typeof value === "object" && value !== null) {
    if ("conversation" in value) {
      const id = value.conversation;
      if (typeof id === "string" && /^c_[A-Za-z0-9_-]{1,64}$/.test(id)) return { conversation: id };
    }
    if ("tab" in value) {
      const n = value.tab;
      if (typeof n === "number" && Number.isSafeInteger(n) && n >= 0) return { tab: n };
    }
  }
  return "person";
}

/** Whether the page is an agent's (watched, taken over on request): the person's own tabs take their input. */
export function isAgentPage(page: BrowserPageOwner): boolean {
  return typeof page === "object" && "conversation" in page;
}

/**
 * How the page's picture takes the box: an agent's page keeps the size its agent set, so it is
 * drawn to the box's width and scrolls down; the person's tabs follow the box and fit it whole.
 */
export function fillOf(page: BrowserPageOwner): PictureFill {
  return isAgentPage(page) ? "width" : "fit";
}

/** The `quality` prop, 1 to 100; `undefined` (the server's 70) for anything else. */
export function qualityOf(value: unknown): number | undefined {
  return typeof value === "number" && Number.isInteger(value) && value >= 1 && value <= 100 ? value : undefined;
}
