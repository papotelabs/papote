// The chooser, **Add a panel** (wiki: Dashboard plugin › Chooser): a popover on an empty slot. A
// search field, focused, over one list of every panel, grouped by the plugin that lends it (the
// Dashboard's own first, then the plugins by name), each with its sentence and, at the end of its
// row, the size it gets there, capped to the slot's width. The title and the field stay; the list
// alone scrolls. ↓ ↑ Home End in the field move the list's choice, Enter adds it, Escape empties
// the field, then closes. One loading state for the whole list, since `slot.list` answers once for
// every plugin; a plugin that failed shows its reason (its state). A list that could not be asked
// is the page's toast: here, what is missing, with Retry.

import { el, send, setProp, setText, text, type ChoiceOption, type ElementNode, type ListboxGroup } from "@papote/plugin/view";
import { widthInSlot, type EmptySlot } from "../shared/layout.ts";
import type { SlotList } from "../shared/types.ts";
import { notLoaded } from "./failures.ts";
import { chooserGroups, sizeWords, type Choice, type ChoiceGroup } from "./model.ts";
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

const KEYS = ["ArrowDown", "ArrowUp", "Home", "End"];

/** What the list shows for `query`: the panels whose title, sentence or plugin's name holds it, under their plugin's heading. */
export function matching(w: Words, groups: readonly ChoiceGroup[], columns: number | null, query: string): { options: ChoiceOption[]; groups: ListboxGroup[]; choices: Choice[] } {
  const q = query.trim().toLowerCase();
  const out = { options: [] as ChoiceOption[], groups: [] as ListboxGroup[], choices: [] as Choice[] };
  for (const g of groups) {
    const found = g.choices.filter((c) => [c.title, c.description, g.title].some((s) => s.toLowerCase().includes(q)));
    // A plugin's one panel, named as it is, needs no heading over it.
    const alone = g.choices.length === 1 && g.choices[0]?.title.toLowerCase() === g.title.toLowerCase();
    if (found.length > 0 && !alone) out.groups.push({ key: g.plugin, label: g.title });
    for (const c of found) {
      const trailing = sizeWords(w, widthInSlot(c.width, columns), c.height);
      out.options.push({ value: String(out.choices.length), label: c.title, trailing, group: g.plugin, ...(c.description === "" ? {} : { detail: c.description }), ...(c.icon ? { icon: c.icon } : {}) });
      out.choices.push(c);
    }
  }
  return out;
}

/** The search field, the line that says nothing matches, and the list they filter. */
function picker(w: Words, groups: readonly ChoiceGroup[], columns: number | null, choose: (c: Choice) => void): { field: ElementNode; none: ElementNode; list: ElementNode } {
  let shown = matching(w, groups, columns, "");
  let at = 0;
  const none = text("");
  const list = el("ui-listbox", { label: w.t("chooserList"), options: shown.options, groups: shown.groups, value: "0" }, [], {
    change: (p) => {
      const c = shown.choices[Number(p.value)];
      if (c) choose(c);
    },
  });
  const field = el("ui-text-field", { label: w.t("chooserSearch"), labelHidden: true, placeholder: w.t("chooserSearch"), search: true, autoFocus: true, keys: KEYS }, [], {
    input: (p) => {
      shown = matching(w, groups, columns, p.value);
      at = 0;
      send(setProp(list, "options", shown.options), setProp(list, "groups", shown.groups), setProp(list, "value", "0"), setText(none, shown.options.length > 0 ? "" : w.t("chooserNone", { query: p.value.trim() })));
    },
    key: (k) => {
      const last = shown.options.length - 1;
      at = Math.max(0, Math.min(last, { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: last }[k.name] ?? at));
      send(setProp(list, "value", String(at)));
    },
    submit: () => {
      const c = shown.choices[at];
      if (c) choose(c);
    },
  });
  return { field, none: el("ui-text", { emphasis: "low" }, [none]), list };
}

export function chooser(w: Words, view: ChooserView, choose: (c: Choice) => void, close: () => void): ElementNode {
  const columns = view.narrow ? null : view.slot.columns;
  const label = w.t("chooserLabel", { columns: w.plural("columns", view.slot.columns) });
  const top: ElementNode[] = [el("ui-page-header", { title: label, icon: "plus" })];
  const body: ElementNode[] = [];
  if (view.full !== null) {
    body.push(el("ui-text", { tone: "warning" }, [w.t("chooserFull", { count: view.full })]));
  } else if (view.list === null) {
    body.push(el("ui-row", { gap: 2, align: "center" }, [el("ui-spinner", { label: w.t("chooserLoading") })]));
  } else {
    const groups = chooserGroups(w, "error" in view.list ? { contributions: [], unavailable: [], errors: [], plugins: [], withheld: [], notAdded: [] } : view.list);
    const { field, none, list } = picker(w, groups, columns, choose);
    top.push(el("ui-stack", { padInline: 2, padBlock: 1 }, [field]));
    body.push(none, list);
    for (const g of groups) {
      if (g.failure !== undefined) body.push(el("ui-text", { tone: "warning" }, [w.t("chooserFailed", { plugin: g.title, message: g.failure })]));
    }
    if ("error" in view.list) body.push(notLoaded(w, "missingPanels", view.relist));
  }
  // The header pads itself and stays, with the search field; what is under them scrolls. A set
  // width, so the popover does not shrink and grow with what the search leaves.
  return el("ui-popover", { open: true, anchor: view.anchor, placement: "bottom-start", label, width: 26 }, [...top, el("ui-scroll", { label: w.t("chooserList") }, [el("ui-stack", { gap: 2, pad: 2 }, body)])], { close });
}
