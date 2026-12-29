// A conversation list's tools (mockup generic/home.html, .list-tools): the search field, then the filter
// chips with their counts (All, then one a state, any number pressed at once) and the tag picker
// (a chip that opens the tags the conversations carry, with a check box each), then, while anything
// is filtered, how many rows are left and Clear. The field echoes each key at once; the list
// follows after a short pause (frontend performance principle 7). Escape empties the field; ↓ goes
// to the list. No slot: these are the list's own controls (UI component guidelines, rule 2).
// Home and each workspace have their own filter (`filter`): a pause still running applies to the place it was typed in.

import type { ConversationState } from "@bindings/ConversationState";
import { cx } from "../lib/native";
import { For, Show, onCleanup } from "solid-js";
import {
  CONVERSATION_STATES,
  type ListFilter,
  type StateCounts,
  type TagOption,
} from "../../state/conversationFilter";
import { clt } from "../../state/conversationListStrings";
import { SearchIcon } from "../icons";
import { Button, Chip, TextField } from "../lib";
import { MultiPicker } from "../lib/MultiPicker";
import * as L from "./look";

/** How long the list waits after the last key before it filters. */
const SEARCH_PAUSE_MS = 120;

const CHIP_KEY: Record<ConversationState, "filter.needs-you" | "filter.your-turn" | "filter.working" | "filter.done" | "filter.ended"> = {
  "needs-you": "filter.needs-you",
  "your-turn": "filter.your-turn",
  working: "filter.working",
  done: "filter.done",
  ended: "filter.ended",
};

export function ListTools(props: {
  /** The filter of the list's place (state/conversationFilter.ts's `listFilterOf`). */
  filter: ListFilter;
  counts: StateCounts;
  /** The tags to pick among (state/conversationFilter.ts's `tagOptions`); none: no picker. */
  tags: readonly TagOption[];
  /** How many rows the search and the filters leave, of how many. */
  shown: number;
  total: number;
  /** Focuses the list's current row, for ↓ in the field. */
  onFocusList: () => void;
}) {
  let root: HTMLDivElement | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** The filter a pause waits to apply to: the one typed in, even once the place changed. */
  let pending: ListFilter | undefined;
  /** Applies the query a pause waits on now, to its own place. */
  const flush = () => { clearTimeout(timer); pending?.applyQuery(pending.query()); pending = undefined; };
  const type = (value: string) => {
    if (pending !== props.filter) flush();
    props.filter.setQuery(value);
    clearTimeout(timer);
    pending = props.filter;
    timer = setTimeout(flush, SEARCH_PAUSE_MS);
  };
  /** Empties the field and filters at once, with no pause. */
  const empty = () => {
    flush();
    props.filter.setQuery("");
    props.filter.applyQuery("");
  };
  /** Clear: the field, the states and the tags, at once (a pending pause must not bring the query back). */
  const clear = () => {
    flush();
    props.filter.clear();
    // Clear leaves with the filters: the focus goes to the field rather than nowhere.
    root?.querySelector<HTMLElement>('[data-part="conversation-search"]')?.focus();
  };
  onCleanup(flush);
  const f = () => props.filter;
  const tagChoices = () => props.tags.map((o) => ({ value: o.tag, label: clt("tags.option", { tag: o.tag, count: o.count }) }));
  return (
    <div ref={root} class={L.LIST_TOOLS} data-part="conversation-list-tools">
      <div class={L.LIST_SEARCH}>
        <SearchIcon />
        <TextField
          type="search"
          aria-label={clt("search.label")}
          title={clt("search.hint")}
          placeholder={clt("search.placeholder")}
          value={f().query()}
          data-part="conversation-search"
          onInput={(v) => { type(v); }}
          onKeyDown={(e) => {
            if (e.key === "Escape" && f().query() !== "") {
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
        <Chip selected={f().states().length === 0} data-filter="all" onPress={() => { f().clearStates(); }}>
          {clt("filter.all", { count: props.counts.all })}
        </Chip>
        <For each={CONVERSATION_STATES}>
          {(state) => (
            <Chip
              selected={f().states().includes(state)}
              data-filter={state}
              onPress={() => { f().toggleState(state); }}
            >
              {clt(CHIP_KEY[state], { count: props.counts[state] })}
            </Chip>
          )}
        </For>
        <Show when={props.tags.length > 0}>
          <MultiPicker
            label={clt("tags.label")}
            summary={clt("tags.summary")}
            filterLabel={clt("tags.find")}
            title={clt("tags.hint")}
            value={f().tags()}
            options={tagChoices()}
            data-part="conversation-tag-filter"
            onChange={(tags) => { f().setTags(tags); }}
          />
        </Show>
      </fieldset>
      <Show when={f().filtered()}>
        <div class={L.LIST_FILTERED} data-part="conversation-filtered">
          {/* The live line beside the tools (Dock.tsx's output) says it to a screen reader. */}
          <span aria-hidden="true">{clt("filter.shown", { count: props.shown, total: props.total })}</span>
          <Button emphasis="low" label={clt("filter.clearHint")} title={clt("filter.clearHint")} data-action="clear-list-filters" onPress={clear}>
            {clt("filter.clear")}
          </Button>
        </div>
      </Show>
    </div>
  );
}
