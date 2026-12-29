// What the window's strip and toolbar show, as data (tested in test/chromeModel.test.ts): the
// props of each tab of the strip, the toolbar's entries and the address bar's site mark.

import type { TabMark } from "@papote/plugin/view";
import type { Words } from "./strings.ts";
import { tabTitle, type Security, type Tab } from "./tabsModel.ts";

/** The props of one `ui-tab`. */
export interface StripTab {
  key: string;
  label: string;
  icon: string;
  closable: true;
  current: boolean;
  mark?: TabMark;
}

/**
 * The strip's tabs. A loading tab shows a spinner mark in place of its icon; an agent's page a
 * robot badge naming the agent; a shared tab an eye (read) or robot (control) badge naming who.
 */
export function stripTabs(list: readonly Tab[], current: string | undefined, w: Words, nameOf: (conversation: string) => string): StripTab[] {
  return list.map((t) => {
    const controller = t.shares.find((x) => x.level === "control");
    const sharers = t.shares.map((x) => nameOf(x.conversation)).join(", ");
    let mark: TabMark | undefined;
    if (t.agent !== null) {
      const name = nameOf(t.agent);
      mark = { icon: "bot", text: name, label: w.t("openedBy", { name }) };
    } else if (controller) {
      mark = { icon: "bot", text: sharers, label: w.t("sharedControl", { name: nameOf(controller.conversation) }) };
    } else if (t.shares.length > 0) {
      mark = { icon: "eye", text: sharers, label: w.t("sharedRead", { name: sharers }) };
    }
    return {
      key: t.id,
      label: tabTitle(t, { newTab: w.t("newTab"), agentPage: w.t("agentTabTitle") }),
      icon: t.loading ? "loader-circle" : t.agent !== null ? "bot" : "globe",
      closable: true,
      current: t.id === current,
      ...(mark ? { mark } : {}),
    };
  });
}

/** What the toolbar's buttons can do now. */
export interface BarState {
  canBack: boolean;
  canForward: boolean;
  canReload: boolean;
  /** A call runs or the page is loading: Reload shows Stop. */
  busy: boolean;
}

/** The toolbar's three buttons: Back, Forward, and Reload (Stop while busy). */
export function navButtons(w: Words, b: BarState): {
  back: { disabled: boolean };
  forward: { disabled: boolean };
  reload: { disabled: boolean; icon: string; label: string };
} {
  return {
    back: { disabled: !b.canBack },
    forward: { disabled: !b.canForward },
    reload: { disabled: !b.canReload, icon: b.busy ? "x" : "rotate-cw", label: b.busy ? w.t("stop") : w.t("reload") },
  };
}

/** The icon, tone and word of the site mark of the address bar. */
export function siteMark(kind: Security): { icon: string; tone: "neutral" | "success" | "warning"; word: "siteLocal" | "siteSecure" | "siteInsecure" | "siteNone" } {
  switch (kind) {
    case "local":
      return { icon: "monitor", tone: "neutral", word: "siteLocal" };
    case "secure":
      return { icon: "lock", tone: "success", word: "siteSecure" };
    case "insecure":
      return { icon: "triangle-alert", tone: "warning", word: "siteInsecure" };
    case "none":
      return { icon: "globe", tone: "neutral", word: "siteNone" };
  }
}
