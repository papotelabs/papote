// A legend: colour swatches with names (`ui-legend`, and the legend of a `ui-chart`), in a wrapping
// row or a column. The swatch is decoration; the list and its text say everything.

import { For, Show } from "solid-js";
import { themeMode } from "../../../state/theme";
import type { LegendEntry } from "./chartModel";
import { paintOf } from "./chartPaint";

export type { LegendEntry } from "./chartModel";

/** The legend named `label`; `vertical` stacks the entries instead of wrapping them. */
export function Legend(props: { label: string; items: readonly LegendEntry[]; vertical?: boolean }) {
  return (
    <ul
      class={`ui-legend m-0 flex list-none p-0 text-xs text-text-2 ${props.vertical === true ? "flex-col gap-y-1" : "flex-row flex-wrap gap-x-3 gap-y-1"}`}
      aria-label={props.label}
    >
      <For each={props.items}>
        {(item) => (
          <li class="flex min-inline-0 items-center gap-1.5">
            <span class="inline-block inline-[10px] block-[10px] flex-none rounded-[2px]" style={{ background: paintOf(item.color, themeMode()) }} aria-hidden="true" />
            <span class="min-inline-0 [overflow-wrap:anywhere]">{item.label}</span>
            <Show when={item.value}>{(value) => <span class="text-muted tabular-nums">{value()}</span>}</Show>
          </li>
        )}
      </For>
    </ul>
  );
}
