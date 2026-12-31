// A conversation list's tools (mockup conversations/list-redo/1, .tools): the search field while it
// is open (the magnifying glass in the list's header, SearchToggle, opens it: listSearch.ts), then
// one row of state marks with their counts (All, then one a state, any number pressed at once; a
// pressed mark spells its word, the others say it to a screen reader and in their tooltip) and the
// tag picker at its end (a chip that opens the tags the conversations carry, with a check box
// each; under 22rem the list's head has it as an icon button, TagFilter), then, while anything is
// filtered, how many rows are left and Clear. The field echoes each key at
// once; the list follows after a short pause (frontend performance principle 7). Escape empties
// the field, or closes it once empty; ↓ goes to the list. No slot: these are the list's own
// controls (UI component guidelines, rule 2). Home and each workspace have their own filter (`filter`).

import { For, Show } from "solid-js";
import {
  CONVERSATION_STATES,
  type ListFilter,
  type StateCounts,
  type TagOption,
} from "../../state/conversationFilter";
import { clt } from "../../state/conversationListStrings";
import { STATE_LABEL } from "../../state/format";
import { SearchIcon } from "../icons";
import { Button, Chip, ClearSearchButton, IconButton, TextField } from "../lib";
import { MultiPicker } from "../lib/MultiPicker";
import type { ListSearch } from "./listSearch";
import * as L from "./listLook";

/**
 * The tag picker: a chip at the end of the state marks, or, with `icon`, the icon button the head
 * shows instead under 22rem (listLook.ts). Nothing while no conversation carries a tag.
 */
export function TagFilter(props: { filter: ListFilter; tags: readonly TagOption[]; icon?: boolean }) {
  const choices = () => props.tags.map((o) => ({ value: o.tag, label: clt("tags.option", { tag: o.tag, count: o.count }) }));
  return (
    <Show when={props.tags.length > 0}>
      <MultiPicker
        label={clt("tags.label")}
        summary={clt("tags.summary")}
        filterLabel={clt("tags.find")}
        title={clt("tags.hint")}
        value={props.filter.tags()}
        options={choices()}
        icon={props.icon === true ? "hash" : undefined}
        class={props.icon === true ? "flex-none" : undefined}
        data-part={props.icon === true ? "conversation-tag-filter-icon" : "conversation-tag-filter"}
        onChange={(tags) => { props.filter.setTags(tags); }}
      />
    </Show>
  );
}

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
      <fieldset class={L.LIST_CHIPS} aria-label={clt("filter.group")}>
        <Chip
          selected={f().states().length === 0}
          title={clt("filter.title", { state: clt("filter.all"), count: props.counts.all })}
          data-filter="all"
          onPress={() => { f().clearStates(); }}
        >
          {clt("filter.all")} <b class={L.MARK_COUNT}>{props.counts.all}</b>
        </Chip>
        <For each={CONVERSATION_STATES}>
          {(state) => (
            <Chip
              selected={f().states().includes(state)}
              tone={state === "needs-you" && props.counts[state] > 0 ? "danger" : undefined}
              title={clt("filter.title", { state: STATE_LABEL[state].text, count: props.counts[state] })}
              data-filter={state}
              onPress={() => { f().toggleState(state); }}
            >
              {/* The mark alone, its word read to a screen reader; a pressed mark spells its word. */}
              <span aria-hidden="true">{STATE_LABEL[state].mark}</span>
              <span class={f().states().includes(state) ? undefined : "sr-only"} data-part="filter-word"> {STATE_LABEL[state].text}</span>{" "}
              <b class={L.MARK_COUNT}>{props.counts[state]}</b>
            </Chip>
          )}
        </For>
        <span class={L.TAGS_END}>
          <TagFilter filter={f()} tags={props.tags} />
        </span>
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
