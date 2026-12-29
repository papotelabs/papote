// What the tab says about who else uses it (mockups 3b and 4b): the banner under the toolbar, with
// Allow control (an upgrade the person alone makes) and Stop sharing, and the chip in the address
// bar. Nothing here locks the page: control is shared.

import { el, text, type ElementNode } from "@papote/plugin/view";
import type { Words } from "./strings.ts";
import { hostOf } from "./model.ts";
import { controllerOf, sharedWith, type Tab } from "./tabsModel.ts";

/** What the banner shows: a key that changes when anything it says changes, its words and its buttons. */
export interface Banner {
  key: string;
  tone: "primary" | "neutral";
  icon: string;
  title: string;
  text: string;
  /** `allow`: upgrade a read share to control; `stop`: end the shares. */
  actions: ("allow" | "stop")[];
}

/** The banner of `tab`, or `null` when it is nobody's but the person's. `name` words a conversation. */
export function bannerOf(tab: Tab | undefined, w: Words, name: (conversation: string) => string): Banner | null {
  if (tab === undefined) return null;
  if (tab.agent !== null) {
    const who = name(tab.agent);
    return { key: `agent:${tab.agent}:${who}`, tone: "neutral", icon: "bot", title: w.t("bannerAgentTitle", { name: who }), text: w.t("bannerAgent"), actions: [] };
  }
  if (tab.shares.length === 0) return null;
  const controller = controllerOf(tab);
  const key = JSON.stringify([tab.id, tab.shares, sharedWith(tab, name)]);
  if (controller !== undefined) {
    const duration = w.t(controller.duration === "turn" ? "thisTurn" : "untilStopped");
    const who = name(controller.conversation);
    return {
      key,
      tone: "primary",
      icon: "bot",
      title: w.t("bannerControlTitle", { name: who }),
      text: w.t("bannerControl", { site: controller.site === "" ? hostOf(tab.url) : controller.site, duration }),
      actions: ["stop"],
    };
  }
  const first = tab.shares[0];
  const names = sharedWith(tab, name).join(", ");
  const duration = w.t(first?.duration === "turn" ? "thisTurn" : "untilStopped");
  return { key, tone: "primary", icon: "eye", title: w.t("bannerReadTitle", { name: names }), text: w.t("bannerRead", { name: names, duration }), actions: ["allow", "stop"] };
}

/** The share chip of the address bar, or `null` when nothing is shared. */
export function chipOf(tab: Tab | undefined, w: Words, name: (conversation: string) => string): { icon: string; text: string; tone: "primary" } | null {
  if (tab === undefined || tab.agent !== null || tab.shares.length === 0) return null;
  const controller = controllerOf(tab);
  if (controller !== undefined) return { icon: "bot", text: w.t("chipControl", { name: name(controller.conversation) }), tone: "primary" };
  return { icon: "eye", text: w.t("chipRead"), tone: "primary" };
}

/** The callout for `banner`, its buttons calling `allow` and `stop`. */
export function bannerNode(banner: Banner, w: Words, act: { allow: () => void; stop: () => void }): ElementNode<"ui-callout"> {
  const buttons = banner.actions.map((a) =>
    a === "allow"
      ? el("ui-button", {}, [text(w.t("allowControl"))], { press: act.allow })
      : el("ui-button", { tone: "danger", emphasis: "low" }, [text(w.t("stopSharing"))], { press: act.stop }),
  );
  return el("ui-callout", { tone: banner.tone, icon: banner.icon, title: banner.title }, [text(banner.text), ...buttons]);
}
