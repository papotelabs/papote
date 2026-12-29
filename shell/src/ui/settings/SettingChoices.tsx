// A list setting whose items are choices (`"type": "array"` with `items.enum` or `items.oneOf`):
// a tick per choice, with the choice's title, saved in the schema's order of choices. A value the
// file holds that is no choice is listed after them, ticked, so it is never dropped unseen.

import type { SettingSchema } from "@bindings/SettingSchema";
import { For, createMemo } from "solid-js";
import { choiceTicks, toggledChoice } from "../../state/pluginSettings";
import { Checkbox } from "../lib";
import { st } from "./pluginSettingsStrings";

export function SettingChoices(props: {
  setting: string;
  schema: SettingSchema;
  /** The ticked values, each as JSON. */
  items: readonly string[];
  disabled: boolean;
  labelledBy: string;
  describedBy: string;
  onChange: (items: string[]) => void;
}) {
  const ticks = createMemo(() => choiceTicks(props.schema, props.items));
  // Keyed by value (a string), so a tick keeps its box, and the focus, when another changes.
  const values = createMemo(() => ticks().map((t) => t.value));
  return (
    <div class="flex flex-col gap-1" role="group" aria-labelledby={props.labelledBy} aria-describedby={props.describedBy} data-choices={props.setting}>
      <For each={values()}>
        {(value) => {
          const tick = () => ticks().find((t) => t.value === value);
          return (
            <Checkbox
              label={tick()?.stray === true ? st("field.stray", { value }) : (tick()?.label ?? value)}
              checked={tick()?.ticked ?? false}
              disabled={props.disabled}
              data-choice={value}
              data-stray={tick()?.stray === true ? "" : undefined}
              onChange={(on) => { props.onChange(toggledChoice(props.schema, props.items, value, on)); }}
            />
          );
        }}
      </For>
    </div>
  );
}
