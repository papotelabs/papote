// Which shape the QA tab takes (modelled on the Runner's layout.ts): the list and the centre pane
// side by side, or one of them at a time at the compact size (master-detail), or a whole-tab
// state: reading, the read failed (with Retry), or no scenario yet.

import { el, type ElementNode } from "@papote/plugin/view";
import { notLoadedPage } from "./failures.ts";
import type { Strings } from "./strings.ts";

export interface LayoutInput {
  /** Scenarios were read at least once. */
  loaded: boolean;
  loadError: string | null;
  scenarioCount: number;
  compact: boolean;
  formOpen: boolean;
  /** The centre has something of its own to show: a scenario, or the findings. */
  centre: boolean;
}

/** A whole-tab state: its node, given the words and what its buttons do. */
export interface WholeTab {
  kind: "loading" | "failed" | "empty";
  /** What it says beyond its kind (an error): the tab builds it again when this changes. */
  text: string;
  node: (s: Strings, newScenario: () => void, retry: () => void) => ElementNode;
}

export type Layout = { kind: "split"; panes: "both" | "list" | "detail" } | WholeTab;

export function layoutOf(i: LayoutInput): Layout {
  if (!i.loaded) {
    if (i.loadError === null) {
      return { kind: "loading", text: "", node: (s) => el("ui-empty", { title: s.t("reading") }, [el("ui-spinner", { label: s.t("reading") })]) };
    }
    // The failure itself is a toast (failures.ts); the page says what is missing, with Retry.
    return { kind: "failed", text: "", node: (s, _n, retry) => notLoadedPage(s, "notLoaded", retry) };
  }
  if (i.scenarioCount === 0 && !i.formOpen) {
    return {
      kind: "empty",
      text: "",
      node: (s, newScenario) => el("ui-empty", { title: s.t("emptyTitle"), text: s.t("emptyText"), icon: "bug" }, [
        el("ui-button", { tone: "primary", icon: "plus" }, [s.t("newScenario")], { press: newScenario }),
      ]),
    };
  }
  if (i.compact && (i.formOpen || i.centre)) return { kind: "split", panes: "detail" };
  return { kind: "split", panes: i.compact ? "list" : "both" };
}
