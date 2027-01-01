// The Runner tab's tree under its root, for the layouts that show scripts (layout.ts `split`):
// which nodes hold the list, the selected script's column and the form, so each takes the room the
// shell gives it. The tab (tab.ts) keeps the places this hands back and fills them.
//
// - A `ui-scroll` fills only as the root's child, or as a child of a column that is; in a
//   `ui-splitter`'s region, as a child of the region's stack or of a stack of that stack. So the
//   form (a column whose fields scroll over its footer, form.ts) is the root's child when alone,
//   and the one child of the region's stack when beside the list.

import { el, type ElementNode } from "@papote/plugin/view";
import { Place } from "@papote/plugin-common/place";
import { ScriptList, type ListHooks } from "./scriptList.ts";
import type { Strings } from "./strings.ts";

/** The selected script's column: its head in a row, which does not grow, over the stack that takes the room left, where the log fills it. */
export interface Column {
  node: ElementNode;
  head: Place;
  under: Place;
}

export function scriptColumn(): Column {
  const head = el("ui-row", {}, []);
  const under = el("ui-stack", { gap: 0 }, []);
  return { node: el("ui-stack", { gap: 0 }, [head, under]), head: new Place(head), under: new Place(under) };
}

export interface Tree {
  body: ElementNode;
  scripts: ScriptList | null;
  /** Side by side, the right column: the tab puts the form or the script's column in it. */
  side: Place | null;
  /** The script's column, when the tree holds it from the start. */
  column: Column | null;
}

/** The tree of `panes`; `form`: the form's node, for the form alone; `back`: **All scripts**, above a script alone. */
export function splitTree(panes: "both" | "list" | "detail" | "form", w: Strings, hooks: ListHooks, form: ElementNode | null, back: () => void): Tree {
  const none = { scripts: null, side: null, column: null };
  // The form alone is the tab's body itself.
  if (panes === "form") return { ...none, body: form ?? el("ui-stack", { gap: 0 }, []) };
  if (panes === "detail") {
    // The script alone: the way back scrolls with it, so the scroll box is the tab's whole body.
    const column = scriptColumn();
    const row = el("ui-row", { padInline: 4, padBlock: 2 }, [el("ui-button", { size: "small", emphasis: "low", icon: "arrow-left" }, [w.t("back")], { press: back })]);
    return { ...none, body: el("ui-scroll", { label: w.t("title") }, [row, column.node]), column };
  }
  const scripts = new ScriptList(hooks, w);
  if (panes === "list") return { ...none, body: scripts.node, scripts };
  const host = el("ui-stack", { gap: 0 }, []);
  return { body: el("ui-splitter", { label: w.t("splitter"), value: 32, min: 20, max: 60, keep: "scripts" }, [scripts.node, host]), scripts, side: new Place(host), column: null };
}
