// What the window's strip and toolbar show, as data (tested in test/chromeModel.test.ts): the
// props of each tab of the strip, the toolbar's entries and the address bar's site mark.

import type { TabMark } from "@papote/plugin/view";
import { hostOf } from "./model.ts";
import { netKind } from "./netError.ts";
import type { Words } from "./strings.ts";
import { securityOf, tabTitle, type Security, type Tab } from "./tabsModel.ts";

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
 * A shared tab's mark: an eye (read) or a robot (control). The strip's tab keeps its width and
 * only its title gives way, so the mark shows no name: with one share the icon alone, with several
 * their count, and the title and the × keep their room. Its name (the tab's accessible name and
 * tooltip) says who, each with its level; the chip and the banner name them too.
 */
function shareMark(t: Tab, w: Words, nameOf: (conversation: string) => string): TabMark | undefined {
  const [first, ...rest] = t.shares;
  if (first === undefined) return undefined;
  const icon = t.shares.some((x) => x.level === "control") ? "bot" : "eye";
  if (rest.length === 0) {
    const name = nameOf(first.conversation);
    return { icon, label: w.t(first.level === "control" ? "sharedControl" : "sharedRead", { name }) };
  }
  const list = t.shares.map((x) => w.t(x.level === "control" ? "sharedManyControl" : "sharedManyRead", { name: nameOf(x.conversation) })).join("; ");
  return { icon, text: String(t.shares.length), label: w.t("sharedMany", { count: String(t.shares.length), list }) };
}

/**
 * The strip's tabs. A loading tab shows a spinner mark in place of its icon; an agent's page a
 * robot badge naming the agent; a shared tab its share mark (`shareMark`). A tab loading an address
 * the bar may show (`loading`, tabStates.ts `loadingAddress`) is titled by its host.
 */
export function stripTabs(list: readonly Tab[], current: string | undefined, w: Words, nameOf: (conversation: string) => string, loading: (t: Tab) => string | null = () => null): StripTab[] {
  return list.map((t) => {
    let mark: TabMark | undefined;
    if (t.agent !== null) {
      const name = nameOf(t.agent);
      mark = { icon: "bot", text: name, label: w.t("openedBy", { name }) };
    } else mark = shareMark(t, w, nameOf);
    const to = loading(t);
    return {
      key: t.id,
      label: to !== null ? hostOf(to) : tabTitle(t, { newTab: w.t("newTab"), agentPage: w.t("agentTabTitle") }),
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

/**
 * The address bar's mark for `url`, its load weighed: a page that did not load (`problem`, loadError.ts)
 * earns no mark, the lock least of all, whatever its scheme; one whose certificate failed, a warning.
 */
export function siteKind(url: string, problem: { code: string } | null): Security {
  if (problem === null) return securityOf(url);
  return netKind(problem.code) === "certificate" ? "certificate" : "none";
}

/** The icon, tone and word of the site mark of the address bar. */
export function siteMark(kind: Security): { icon: string; tone: "neutral" | "success" | "warning"; word: "siteLocal" | "siteSecure" | "siteInsecure" | "siteCertificate" | "siteNone" } {
  switch (kind) {
    case "local":
      return { icon: "monitor", tone: "neutral", word: "siteLocal" };
    case "secure":
      return { icon: "lock", tone: "success", word: "siteSecure" };
    case "insecure":
      return { icon: "triangle-alert", tone: "warning", word: "siteInsecure" };
    case "certificate":
      return { icon: "shield-alert", tone: "warning", word: "siteCertificate" };
    case "none":
      return { icon: "globe", tone: "neutral", word: "siteNone" };
  }
}
