// "Where it shows" of the editor (mockup 3): one chip per place, any number selected, the New menu
// (the ▾ of ＋ New) among them. A plugin's preset keeps the places its manifest names: they are
// said, not chosen.

import { For } from "solid-js";
import type { PlaceOption } from "../../state/preparedSettings";
import { pst } from "../../state/preparedSettingsStrings";
import { Chip } from "../lib";
import { PC_CHIPS } from "./preparedLook";

export function PreparedPlaces(props: {
  options: readonly PlaceOption[];
  value: readonly string[];
  disabled: boolean;
  labelledBy: string;
  invalid: boolean;
  describedBy: string | undefined;
  onChange: (places: string[]) => void;
}) {
  const toggle = (place: string) => {
    props.onChange(props.value.includes(place) ? props.value.filter((p) => p !== place) : [...props.value, place]);
  };
  return (
    <fieldset
      class={`m-0 min-inline-0 border-0 p-0 ${PC_CHIPS}`}
      aria-labelledby={props.labelledBy}
      aria-invalid={props.invalid}
      aria-describedby={props.describedBy}
      data-field="places"
    >
      <For each={props.options}>
        {(p) => (
          <Chip
            selected={props.value.includes(p.place)}
            label={p.label}
            title={p.plugin === null ? pst("place.papote") : pst("place.from", { plugin: p.plugin })}
            disabled={props.disabled}
            data-place={p.place}
            onPress={() => { toggle(p.place); }}
          />
        )}
      </For>
    </fieldset>
  );
}
