// A conversation list's tools (mockup generic/home.html, .list-tools): the search field while it is
// open (the magnifying glass in the list's header, SearchToggle, opens it: listSearch.ts), then the
// filter chips with their counts (All, then one a state, any number pressed at once) and the tag
// picker (a chip that opens the tags the conversations carry, with a check box each), always shown,
// then, while anything is filtered, how many rows are left and Clear. The field echoes each key at
// once; the list follows after a short pause (frontend performance principle 7). Escape empties
// the field, or closes it once empty; ↓ goes to the list. No slot: these are the list's own
// controls (UI component guidelines, rule 2). Home and each workspace have their own filter (`filter`).

import type { ConversationState } from "@bindings/ConversationState";
import { cx } from "../lib/native";
import { For, Show } from "solid-js";
import {
  CONVERSATION_STATES,
  type ListFilter,
  type StateCounts,
  type TagOption,
} from "../../state/conversationFilter";
import { clt } from "../../state/conversationListStrings";
import { SearchIcon } from "../icons";
import { Button, Chip, ClearSearchButton, IconButton, TextField } from "../lib";
import { MultiPicker } from "../lib/MultiPicker";
import type { ListSearch } from "./listSearch";
import * as L from "./look";

const CHIP_KEY: Record<ConversationState, "filter.needs-you" | "filter.your-turn" | "filter.working" | "filter.done" | "filter.ended"> = {
  "needs-you": "filter.needs-you",
  "your-turn": "filter.your-turn",
  working: "filter.working",
  done: "filter.done",
  ended: "filter.ended",
};

/** The list header's magnifying glass: shows the search field, pressed while it is open. */
export function SearchToggle(props: { search: ListSearch }) {
  return (
    <IconButton
      icon="search"
      label={clt("search.toggle")}
      class={L.SEARCH_TOGGLE}
      aria-expanded={props.search.open()}
      aria-controls={props.search.open() ? props.search.fieldId : undefined}
      data-action="toggle-conversation-search"
      ref={props.search.buttonRef}
      onPress={() => { props.search.toggle(); }}
    />
  );
}

export function ListTools(props: {
  /** The filter of the list's place (state/conversationFilter.ts's `listFilterOf`). */
  filter: ListFilter;
  /** The search field's state and typing pause (listSearch.ts), shared with the header's SearchToggle. */
  search: ListSearch;
  counts: StateCounts;
  /** The tags to pick among (state/conversationFilter.ts's `tagOptions`); none: no picker. */
  tags: readonly TagOption[];
  /** How many rows the search and the filters leave, of how many. */
  shown: number;
  total: number;
  /** Focuses the list's current row, for ↓ in the field. */
  onFocusList: () => void;
}) {
  const f = () => props.filter;
  const s = () => props.search;
  const tagChoices = () => props.tags.map((o) => ({ value: o.tag, label: clt("tags.option", { tag: o.tag, count: o.count }) }));
  return (
    <div class={L.LIST_TOOLS} data-part="conversation-list-tools">
      <Show when={s().open()}>
        <div class={L.LIST_SEARCH} id={s().fieldId}>
          <SearchIcon />
          <TextField
            type="search"
            aria-label={clt("search.label")}
            title={clt("search.hint")}
            placeholder={clt("search.placeholder")}
            value={f().query()}
            data-part="conversation-search"
            ref={s().fieldRef}
            onInput={(v) => { s().type(v); }}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                s().escape();
              } else if (e.key === "ArrowDown") {
                e.preventDefault();
                props.onFocusList();
              }
            }}
          />
          <Show when={f().query() !== ""}><ClearSearchButton onClear={() => { s().wipe(); }} /></Show>
        </div>
      </Show>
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
          <Button emphasis="low" label={clt("filter.clearHint")} title={clt("filter.clearHint")} data-action="clear-list-filters" onPress={() => { s().clear(); }}>
            {clt("filter.clear")}
          </Button>
        </div>
      </Show>
    </div>
  );
}
