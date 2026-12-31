// Parts of Settings › Prepared conversations' list (wiki: Prepared conversations › Screens › 4):
// the filter chips (All, each place with how many show there, Hidden), the empty state with
// "Start from an example", and each place's switch: the wand button's, or for the New menu the
// split ▾ part of ＋ New.

import type { PreparedPreset } from "@bindings/PreparedPreset";
import { For, Show } from "solid-js";
import { NEW_MENU_PLACE, placeCounts, type PresetFilter } from "../../state/preparedSettings";
import { pst } from "../../state/preparedSettingsStrings";
import { Button, Chip, Empty, SwitchControl } from "../lib";
import { PC_CHIPS, PC_NOTE, PC_WAND_CARD, PC_WAND_ROW } from "./preparedLook";

export function PresetFilters(props: {
  presets: readonly PreparedPreset[];
  filter: PresetFilter;
  label: (place: string) => string;
  onFilter: (filter: PresetFilter) => void;
}) {
  const is = (f: PresetFilter) => {
    const now = props.filter;
    return now.kind === f.kind && (now.kind !== "place" || (f.kind === "place" && f.place === now.place));
  };
  const hidden = () => props.presets.filter((p) => p.hidden).length;
  return (
    <fieldset class={`m-0 min-inline-0 border-0 p-0 ${PC_CHIPS}`} aria-label={pst("filter.label")} data-part="preset-filter">
      <Chip selected={is({ kind: "all" })} label={pst("filter.all", { count: props.presets.length })} onPress={() => { props.onFilter({ kind: "all" }); }} />
      <For each={placeCounts(props.presets)}>
        {(p) => (
          <Chip
            selected={is({ kind: "place", place: p.place })}
            label={pst("filter.place", { place: props.label(p.place), count: p.count })}
            title={p.place}
            data-filter-place={p.place}
            onPress={() => { props.onFilter({ kind: "place", place: p.place }); }}
          />
        )}
      </For>
      <Show when={hidden() > 0}>
        <Chip selected={is({ kind: "hidden" })} label={pst("filter.hidden", { count: hidden() })} onPress={() => { props.onFilter({ kind: "hidden" }); }} />
      </Show>
    </fieldset>
  );
}

/** No preset at all: what one is, a new one, or the example. */
export function PresetsEmpty(props: { workspace: string; onAdd: () => void; onExample: () => void }) {
  return (
    <div data-part="presets-empty">
      <Empty
        level={2}
        icon="wand"
        title={pst("empty.title", { workspace: props.workspace })}
        text={pst("empty.text")}
        actions={
          <>
            <Button tone="primary" icon="plus" data-action="preset-add-empty" onPress={props.onAdd}>{pst("add")}</Button>
            <Button data-action="preset-example" onPress={props.onExample}>{pst("empty.example")}</Button>
          </>
        }
      />
    </div>
  );
}

/** A place's switch in words: the New menu's is its ▾ part, any other's its wand button. */
export function switchLabel(place: string, label: (place: string) => string): string {
  return place === NEW_MENU_PLACE ? pst("wand.newMenu") : pst("wand.switch", { place: label(place) });
}

/** Each place's switch (wiki: The person's presets › What can be changed). */
export function WandSwitches(props: {
  places: string[];
  hidden: readonly string[];
  busy: boolean;
  /** A place in words. */
  label: (place: string) => string;
  onChange: (place: string, shown: boolean) => void;
}) {
  return (
    <section class={PC_WAND_CARD} aria-labelledby="pc-wand-title" data-part="wand-switches">
      <h2 id="pc-wand-title">{pst("wand.title")}</h2>
      <p class={PC_NOTE}>{pst("wand.intro")}</p>
      <Show when={props.places.length > 0} fallback={<p class={PC_NOTE}>{pst("wand.none")}</p>}>
        <For each={props.places}>
          {(place) => (
            <div class={PC_WAND_ROW} data-wand-place={place}>
              <span title={place}>{switchLabel(place, props.label)}</span>
              <SwitchControl
                label={switchLabel(place, props.label)}
                labelHidden
                checked={!props.hidden.includes(place)}
                disabled={props.busy}
                data-action="wand-switch"
                onChange={(on) => { props.onChange(place, on); }}
              />
            </div>
          )}
        </For>
      </Show>
    </section>
  );
}
