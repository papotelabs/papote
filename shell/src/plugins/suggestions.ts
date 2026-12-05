// A view's suggestions for its text fields (wiki: Remote rendering, "Text fields: the shell owns
// the value"): the worker answers an `input` of a `seq` with `suggest`; the shell keeps the items
// of the field's latest input only, and the field draws them in its popup (RemoteSuggest.tsx).

import { createStore, reconcile } from "solid-js/store";
import { SUGGEST_MAX, SUGGEST_TEXT_MAX, type SuggestMessage } from "@papote/plugin";
import { isRecord } from "../api/patch";

/** A suggestion as the shell draws it: its label filled in (the value when the view gave none). */
export interface Suggestion {
  value: string;
  label: string;
  detail?: string;
}

/** A `suggest` once read: at most {@link SUGGEST_MAX} items, each text cut. */
export interface ReadSuggest extends Omit<SuggestMessage, "items"> {
  items: Suggestion[];
}

const cut = (text: string) => text.slice(0, SUGGEST_TEXT_MAX);

/**
 * Reads a `suggest`: `null` when its node or seq is malformed or `items` is not a list. An item
 * without a string `value` is left out; the first {@link SUGGEST_MAX} usable ones are kept.
 */
export function parseSuggest(data: Record<string, unknown>): ReadSuggest | null {
  const { node, seq, items } = data;
  if (typeof node !== "string" || node === "" || typeof seq !== "number" || !Number.isInteger(seq) || seq < 1 || !Array.isArray(items)) return null;
  const read: Suggestion[] = [];
  for (const item of items as unknown[]) {
    if (read.length === SUGGEST_MAX) break;
    if (!isRecord(item) || typeof item.value !== "string") continue;
    const value = cut(item.value);
    const label = typeof item.label === "string" && item.label.trim() !== "" ? cut(item.label) : value;
    if (label.trim() === "") continue;
    const suggestion: Suggestion = { value, label };
    if (typeof item.detail === "string" && item.detail.trim() !== "") suggestion.detail = cut(item.detail);
    read.push(suggestion);
  }
  return { t: "suggest", node, seq, items: read };
}

/** The suggestions shown per text field, by node id; reactive. */
export class SuggestionStore {
  private readonly items: Record<string, Suggestion[] | undefined>;
  private readonly set: (node: string, items: Suggestion[] | undefined) => void;

  constructor() {
    const [items, setItems] = createStore<Record<string, Suggestion[] | undefined>>({});
    this.items = items;
    this.set = (node, next) => { setItems(node, next === undefined ? undefined : reconcile(next)); };
  }

  /** What field `node` shows; empty when nothing. */
  of(node: string): readonly Suggestion[] {
    return this.items[node] ?? [];
  }

  /** Shows `items` under `node`; an empty list closes its popup. */
  offer(node: string, items: Suggestion[]): void {
    this.set(node, items.length > 0 ? items : undefined);
  }

  clear(node: string): void {
    if (this.items[node] !== undefined) this.set(node, undefined);
  }
}
