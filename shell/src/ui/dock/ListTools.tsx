// Home's list tools (mockup generic/home.html, .list-tools): the search field, then the filter
// chips with their counts. The field echoes each key at once; the list follows after a short
// pause (frontend performance principle 7). Escape empties the field; ↓ goes to the list.
// No slot: these are the list's own controls (UI component guidelines, rule 2).

import { cx } from "../lib/native";
import { For, onCleanup } from "solid-js";
import {
  CONVERSATION_FILTERS,
  applyListQuery,
  listFilter,
  listQuery,
  setListFilter,
  setListQuery,
  type ConversationFilter,
} from "../../state/conversationFilter";
import { clt } from "../../state/conversationListStrings";
import { SearchIcon } from "../icons";
import { Chip, TextField } from "../lib";
import * as L from "./look";

/** How long the list waits after the last key before it filters. */
const SEARCH_PAUSE_MS = 120;

const CHIP_KEY: Record<ConversationFilter, "filter.all" | "filter.needs-you" | "filter.done" | "filter.ended"> = {
  all: "filter.all",
  "needs-you": "filter.needs-you",
  done: "filter.done",
  ended: "filter.ended",
};

export function ListTools(props: {
  counts: Record<ConversationFilter, number>;
  /** Focuses the list's current row, for ↓ in the field. */
  onFocusList: () => void;
}) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const type = (value: string) => {
    setListQuery(value);
    clearTimeout(timer);
    timer = setTimeout(() => { applyListQuery(value); }, SEARCH_PAUSE_MS);
  };
  /** Empties the field and filters at once, with no pause. */
  const empty = () => {
    clearTimeout(timer);
    setListQuery("");
    applyListQuery("");
  };
  onCleanup(() => {
    clearTimeout(timer);
    applyListQuery(listQuery());
  });
  return (
    <div class={L.LIST_TOOLS} data-part="conversation-list-tools">
      <div class={L.LIST_SEARCH}>
        <SearchIcon />
        <TextField
          type="search"
          aria-label={clt("search.label")}
          title={clt("search.hint")}
          placeholder={clt("search.placeholder")}
          value={listQuery()}
          data-part="conversation-search"
          onInput={(v) => { type(v); }}
          onKeyDown={(e) => {
            if (e.key === "Escape" && listQuery() !== "") {
              e.preventDefault();
              e.stopPropagation();
              empty();
            } else if (e.key === "ArrowDown") {
              e.preventDefault();
              props.onFocusList();
            }
          }}
        />
      </div>
      <fieldset class={cx(L.LIST_CHIPS, "m-0 min-inline-0 border-0 p-0")} aria-label={clt("filter.group")}>
        <For each={CONVERSATION_FILTERS}>
          {(f) => (
            <Chip
              selected={listFilter() === f}
              data-filter={f}
              onPress={() => { setListFilter(f); }}
            >
              {clt(CHIP_KEY[f], { count: props.counts[f] })}
            </Chip>
          )}
        </For>
      </fieldset>
    </div>
  );
}
