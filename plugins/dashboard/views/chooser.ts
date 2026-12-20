// The chooser, **Add a panel** (wiki: Dashboard plugin › Chooser): a popover on an empty slot,
// the panels grouped by the plugin that lends them (the Dashboard's own first, then the order the
// plugins were added), a list of cards each, with its sentence and the size it gets there, capped
// to the slot's width. One loading state for the whole
// list, since `slot.list` answers once for every plugin; a plugin that failed shows its reason (its
// state). A list that could not be asked is the page's toast: here, what is missing, with Retry.

import { el, type ElementNode } from "@papote/plugin/view";
import { widthInSlot, type EmptySlot } from "../shared/layout.ts";
import type { SlotList } from "../shared/types.ts";
import { notLoaded } from "./failures.ts";
import { chooserGroups, sizeWords, type Choice } from "./model.ts";
import type { Words } from "./strings.ts";

export interface ChooserView {
  slot: EmptySlot;
  anchor: string;
  narrow: boolean;
  list: SlotList | null | { error: string };
  /** The dashboard holds the most panels it may: say so instead of listing. */
  full: number | null;
  /** Asks the list again (Retry of a list that could not be asked). */
  relist: () => void;
}

type Group = ReturnType<typeof chooserGroups>[number];

/** One plugin's part of the list: its heading, why it failed if it did, a card per panel. */
function groupNode(w: Words, g: Group, columns: number | null, choose: (c: Choice) => void): ElementNode {
  const parts: ElementNode[] = [el("ui-heading", { level: 4, size: "small" }, [g.title])];
  if (g.failure !== undefined) parts.push(el("ui-text", { tone: "warning" }, [w.t("chooserFailed", { plugin: g.title, message: g.failure })]));
  // A card per panel, one list per plugin: its icon and name, its sentence and size under it.
  if (g.choices.length > 0) {
    const options = g.choices.map((c, i) => {
      const size = sizeWords(w, widthInSlot(c.width, columns), c.height);
      return { value: String(i), label: c.title, detail: c.description === "" ? size : w.t("choiceDetail", { description: c.description, size }), ...(c.icon ? { icon: c.icon } : {}) };
    });
    parts.push(
      el("ui-listbox", { label: g.title, options }, [], {
        change: (p) => {
          const c = g.choices[Number(p.value)];
          if (c) choose(c);
        },
      }),
    );
  }
  return el("ui-stack", { gap: 1 }, parts);
}

export function chooser(w: Words, view: ChooserView, choose: (c: Choice) => void, close: () => void): ElementNode {
  const columns = view.narrow ? null : view.slot.columns;
  const label = w.t("chooserLabel", { columns: w.plural("columns", view.slot.columns) });
  const body: ElementNode[] = [];
  if (view.full !== null) {
    body.push(el("ui-text", { tone: "warning" }, [w.t("chooserFull", { count: view.full })]));
  } else if (view.list === null) {
    body.push(el("ui-row", { gap: 2, align: "center" }, [el("ui-spinner", { label: w.t("chooserLoading") })]));
  } else {
    const list = "error" in view.list ? { contributions: [], unavailable: [], errors: [], plugins: [], withheld: [], notAdded: [] } : view.list;
    for (const g of chooserGroups(w, list)) {
      body.push(groupNode(w, g, columns, choose));
    }
    if ("error" in view.list) body.push(notLoaded(w, "missingPanels", view.relist));
  }
  // The header pads itself; the groups sit in the padded body under it.
  return el("ui-popover", { open: true, anchor: view.anchor, placement: "bottom-start", label }, [el("ui-page-header", { title: label, icon: "plus" }), el("ui-stack", { gap: 3, pad: 2 }, body)], { close });
}
