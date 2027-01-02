// Which shape the QA tab takes (modelled on the Runner's layout.ts): the list and the centre pane
// side by side, or one of them at a time at the compact size (master-detail), the form alone
// (compact, or no scenario yet), or a whole-tab state: reading, the read failed (with Retry), or no
// scenario yet. And the tree of the shapes that show scenarios (`splitTree`), with the places the
// tab fills.

import { el, type ElementNode } from "@papote/plugin/view";
import { notLoadedPage } from "./failures.ts";
import { Place } from "@papote/plugin-common/place";
import { ScenarioList, type ListHooks } from "./scenarioList.ts";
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

export type Panes = "both" | "list" | "detail" | "form";
export type Layout = { kind: "split"; panes: Panes } | WholeTab;

/** What the tab fills in a tree: the list, the splitter's right region (side by side), the centre's scroll box (the centre alone). */
export interface Places {
  list: ScenarioList | null;
  side: Place | null;
  centre: Place | null;
}
export const NO_PLACES: Places = { list: null, side: null, centre: null };

/**
 * The tree of `panes`. A `ui-scroll` takes the room left only as the root's child, as a child of a
 * column that is, or in a `ui-splitter`'s region. So the form (a column whose fields scroll over
 * its footer, scenarioForm.ts) is the tab's body itself when alone (`form`: its node), and side by
 * side the right region has no scroll box of its own: the tab puts the form in it, or the centre's.
 */
export function splitTree(panes: Panes, s: Strings, hooks: ListHooks, filterText: string, form: ElementNode | null, back: () => void): Places & { body: ElementNode } {
  if (panes === "form") return { ...NO_PLACES, body: form ?? el("ui-stack", { gap: 0 }, []) };
  const host = el("ui-stack", { gap: 0 }, []);
  if (panes === "detail") {
    // The centre alone: the way back scrolls with it.
    const row = el("ui-row", { padInline: 4, padBlock: 2 }, [el("ui-button", { size: "small", emphasis: "low", icon: "arrow-left" }, [s.t("back")], { press: back })]);
    return { ...NO_PLACES, body: el("ui-scroll", { label: s.t("title"), keep: "centre" }, [row, host]), centre: new Place(host) };
  }
  const list = new ScenarioList(hooks, s, filterText);
  if (panes === "list") return { ...NO_PLACES, body: list.node, list };
  // The shell keeps the share the person drags (`keep`); 34 is only where it starts.
  return { ...NO_PLACES, body: el("ui-splitter", { label: s.t("splitter"), value: 34, min: 20, max: 60, keep: "main" }, [list.node, host]), list, side: new Place(host) };
}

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
  // The form alone: its column is the tab's body, so its fields scroll and Save stays in sight.
  if (i.formOpen && (i.compact || i.scenarioCount === 0)) return { kind: "split", panes: "form" };
  if (i.compact && i.centre) return { kind: "split", panes: "detail" };
  return { kind: "split", panes: i.compact ? "list" : "both" };
}
