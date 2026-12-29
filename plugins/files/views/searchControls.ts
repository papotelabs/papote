// The Search side's controls above the results (searchSide.ts keeps the state): the field with
// its clear button and the option toggles in one row, then the summary row (the count, Collapse
// all, Search again), then the block for the state (searchNodes.ts). Built once per mount; each
// change of state sets their props, and draws the summary and the block again only when what they
// show changed, so the field keeps the focus and its text.

import { el, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { leadKey, leadNodes, optionItems, replaceChildren, statusKey, statusNodes, type StatusActions, type StatusView } from "./searchNodes.ts";
import type { Strings } from "./strings.ts";

/** The controls' nodes, and what the blocks drawn afresh hold now. */
export interface Controls {
  /** The field's row: its buttons stay level with the input, not with the error under it. */
  fieldRow: ElementNode<"ui-row">;
  field: ElementNode<"ui-text-field">;
  clear: ElementNode<"ui-icon-button">;
  options: ElementNode<"ui-toolbar">;
  lead: ElementNode<"ui-row">;
  collapse: ElementNode<"ui-icon-button">;
  again: ElementNode<"ui-icon-button">;
  status: ElementNode<"ui-stack">;
  drawn: { lead: string; leadCount: number; status: string; statusCount: number };
}

/** What the controls show. */
export interface ControlState {
  query: string;
  caseSensitive: boolean;
  regex: boolean;
  /** Whether a file of the results is open (Collapse all has something to do). */
  anyOpen: boolean;
  view: StatusView;
}

/** What the controls do. */
export interface ControlHandlers extends StatusActions {
  typed(value: string): void;
  submit(value: string): void;
  clear(): void;
  toggle(key: string): void;
  collapseAll(): void;
  again(): void;
}

const fieldError = (s: Strings, st: ControlState): string | null => (st.view.regexError === null ? null : s.t("regexInvalid", { reason: st.view.regexError }));

/**
 * How the field's row aligns: centred on the input, or at its top while the field shows an error
 * under the input (centred, the buttons would drop to the middle of the input and its error).
 */
const rowAlign = (error: string | null): "start" | "center" => (error === null ? "center" : "start");

/** The controls' nodes, built from `st`; `focus` puts the keyboard focus in the field once inserted. */
export function buildControls(s: Strings, st: ControlState, h: ControlHandlers, focus = false): { nodes: ElementNode[]; controls: Controls } {
  const error = fieldError(s, st);
  const label = s.t("searchLabel");
  const props = { label, labelHidden: true, placeholder: label, search: true, grow: true, value: st.query, ...(error === null ? {} : { error }), ...(focus ? { autoFocus: true } : {}) };
  const field = el("ui-text-field", props, [], {
    // `search`: the shell empties the field on Escape and says so with an `input`.
    input: ({ value }) => h.typed(value),
    submit: ({ value }) => h.submit(value),
  });
  const clear = el("ui-icon-button", { icon: "x", label: s.t("clearSearch"), size: "small", disabled: st.query === "" }, [], { press: () => h.clear() });
  const options = el("ui-toolbar", { label: s.t("searchOptions"), items: optionItems(s, st.caseSensitive, st.regex) }, [], { press: ({ key }) => h.toggle(key) });
  const leads = leadNodes(s, st.view);
  const lead = el("ui-row", { gap: 1, align: "center" }, leads);
  const collapse = el("ui-icon-button", { icon: "shrink", label: s.t("collapseAll"), size: "small", disabled: !st.anyOpen }, [], { press: () => h.collapseAll() });
  const again = el("ui-icon-button", { icon: "refresh-cw", label: s.t("searchAgain"), size: "small", disabled: st.query.trim() === "" }, [], { press: () => h.again() });
  const blocks = statusNodes(s, st.view, h);
  const status = el("ui-stack", { gap: 1 }, blocks);
  // A toolbar takes the room it is given: in a stack of its own it keeps its own width.
  const fieldRow = el("ui-row", { gap: 1, align: rowAlign(error) }, [field, clear, el("ui-stack", { gap: 0 }, [options])]);
  const nodes = [
    fieldRow,
    el("ui-row", { gap: 1, align: "center", justify: "between" }, [lead, el("ui-row", { gap: 0 }, [collapse, again])]),
    status,
  ];
  const drawn = { lead: leadKey(st.view), leadCount: leads.length, status: statusKey(st.view), statusCount: blocks.length };
  return { nodes, controls: { fieldRow, field, clear, options, lead, collapse, again, status, drawn } };
}

/**
 * The records that make `c` show `st`: its props, and the summary and the block under it when
 * what they show changed (or with `force`, for new words).
 */
export function controlRecords(s: Strings, c: Controls, st: ControlState, h: StatusActions, force: boolean): MutationRecord[] {
  const error = fieldError(s, st);
  const records: MutationRecord[] = [
    setProp(c.field, "error", error),
    setProp(c.fieldRow, "align", rowAlign(error)),
    setProp(c.clear, "disabled", st.query === ""),
    setProp(c.options, "items", optionItems(s, st.caseSensitive, st.regex)),
    setProp(c.collapse, "disabled", !st.anyOpen),
    setProp(c.again, "disabled", st.query.trim() === ""),
  ];
  const lead = leadKey(st.view);
  if (force || lead !== c.drawn.lead) {
    const nodes = leadNodes(s, st.view);
    records.push(...replaceChildren(c.lead, c.drawn.leadCount, nodes));
    c.drawn.lead = lead;
    c.drawn.leadCount = nodes.length;
  }
  const status = statusKey(st.view);
  if (force || status !== c.drawn.status) {
    const nodes = statusNodes(s, st.view, h);
    records.push(...replaceChildren(c.status, c.drawn.statusCount, nodes));
    c.drawn.status = status;
    c.drawn.statusCount = nodes.length;
  }
  return records;
}

/** The records for new words. */
export function relabelRecords(s: Strings, c: Controls): MutationRecord[] {
  return [
    setProp(c.field, "label", s.t("searchLabel")),
    setProp(c.field, "placeholder", s.t("searchLabel")),
    setProp(c.clear, "label", s.t("clearSearch")),
    setProp(c.options, "label", s.t("searchOptions")),
    setProp(c.collapse, "label", s.t("collapseAll")),
    setProp(c.again, "label", s.t("searchAgain")),
  ];
}
