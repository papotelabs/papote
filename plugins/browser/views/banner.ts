// What the tab says about who else uses it (mockups 3b and 4b): the banner under the toolbar, with
// Allow control (an upgrade the person alone makes, for the reader its button names) and Stop
// sharing (which says whom it stops), and the chip in the address bar. Every conversation the tab
// is shared with is named with its level. Nothing here locks the page: control is shared.

import { el, text, type ElementNode } from "@papote/plugin/view";
import type { Words } from "./strings.ts";
import { hostOf } from "./model.ts";
import { controllerOf, sharedWith, type Share, type Tab } from "./tabsModel.ts";

/** A button of the banner: give one reader control, or end every share of the tab. */
export type BannerAction = { kind: "allow"; conversation: string; label: string } | { kind: "stop"; label: string };

/** What the banner shows: a key that changes when anything it says changes, its words and its buttons. */
export interface Banner {
  key: string;
  tone: "primary" | "neutral";
  icon: string;
  title: string;
  text: string;
  actions: BannerAction[];
}

/** The shares, the controller first. */
const ordered = (tab: Tab): Share[] => [...tab.shares].sort((a, b) => Number(b.level === "control") - Number(a.level === "control"));

/** Stop sharing's words for a tab shared with `count` conversations, two or more: both, or how many (the banner's button, the tab's menu). */
export function stopSharingSeveral(count: number, w: Words): string {
  return w.t(count === 2 ? "stopSharingBoth" : "stopSharingAll", { count });
}

/** Stop sharing, saying whom it stops: the one conversation, both, or how many. */
function stopAction(tab: Tab, w: Words, name: (conversation: string) => string): BannerAction {
  const [only] = tab.shares;
  if (tab.shares.length === 1 && only !== undefined) return { kind: "stop", label: w.t("stopSharingWith", { name: name(only.conversation) }) };
  return { kind: "stop", label: stopSharingSeveral(tab.shares.length, w) };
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
  const readers = tab.shares.filter((s) => s.level === "read");
  const readerNames = readers.map((s) => name(s.conversation)).join(", ");
  const key = JSON.stringify([tab.id, tab.shares, sharedWith(tab, name)]);
  const stop = stopAction(tab, w, name);
  if (controller !== undefined) {
    const duration = w.t(controller.duration === "turn" ? "thisTurn" : "untilStopped");
    const also = readers.length === 0 ? "" : ` ${w.t("bannerAlsoRead", { names: readerNames })}`;
    return {
      key,
      tone: "primary",
      icon: "bot",
      title: w.t("bannerControlTitle", { name: name(controller.conversation) }),
      text: w.t("bannerControl", { site: controller.site === "" ? hostOf(tab.url) : controller.site, duration }) + also,
      actions: [stop],
    };
  }
  const [first] = readers;
  const words = readers.length === 1 && first !== undefined
    ? w.t("bannerRead", { name: readerNames, duration: w.t(first.duration === "turn" ? "thisTurn" : "untilStopped") })
    : w.t("bannerReadMany", { names: readerNames });
  const allows: BannerAction[] = readers.map((s) => ({ kind: "allow", conversation: s.conversation, label: w.t("allowControlFor", { name: name(s.conversation) }) }));
  return { key, tone: "primary", icon: "eye", title: w.t("bannerReadTitle", { name: readerNames }), text: words, actions: [...allows, stop] };
}

/** The share chip of the address bar, naming every conversation with its level, or `null` when nothing is shared. */
export function chipOf(tab: Tab | undefined, w: Words, name: (conversation: string) => string): { icon: string; text: string; tone: "primary" } | null {
  if (tab === undefined || tab.agent !== null || tab.shares.length === 0) return null;
  const each = ordered(tab).map((s) => w.t(s.level === "control" ? "chipControl" : "chipRead", { name: name(s.conversation) }));
  return { icon: controllerOf(tab) !== undefined ? "bot" : "eye", text: each.join(", "), tone: "primary" };
}

/** The callout for `banner`, its buttons calling `allow` (with the reader each names) and `stop`. */
export function bannerNode(banner: Banner, act: { allow: (conversation: string) => void; stop: () => void }): ElementNode<"ui-callout"> {
  const buttons = banner.actions.map((a) =>
    a.kind === "allow"
      ? el("ui-button", {}, [text(a.label)], { press: () => { act.allow(a.conversation); } })
      : el("ui-button", { tone: "danger", emphasis: "low" }, [text(a.label)], { press: act.stop }),
  );
  return el("ui-callout", { tone: banner.tone, icon: banner.icon, title: banner.title }, [text(banner.text), ...buttons]);
}
