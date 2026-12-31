// The New workspace dialog's "Start with" (state/starters.ts): one labelled checkbox per starter
// plugin, its name and what it is for; a row that is off says why under it, tied to its checkbox
// by aria-describedby. Drawn by index: the rows are made again at each tick, and the checkbox
// that was pressed keeps the focus.

import { Index, Show, createUniqueId } from "solid-js";
import type { RowState, StarterId, StarterRow } from "../../state/starters";
import { stt, type StarterStringKey } from "../../state/starterStrings";
import { Checkbox } from "../lib";
import { cx } from "../lib/native";
import { DIALOG_NOTE } from "./look";

/** Why a row is off, or what it waits for; null when it may be ticked. */
const REASON: Record<RowState, StarterStringKey | null> = {
  checking: "row.checking",
  ready: null,
  needsFolder: "row.needsFolder",
  missing: "row.missing",
  unreadable: "row.unreadable",
  needsOthers: "row.needsOthers",
};

export function StarterPicker(props: {
  rows: readonly StarterRow[];
  onTick: (id: StarterId, on: boolean) => void;
  /** Every box shown but not pressable, while the workspace is created; false if left out. */
  disabled?: boolean;
}) {
  const base = createUniqueId();
  return (
    <fieldset class="m-0 flex min-inline-0 flex-col gap-2 border-0 p-0" data-part="starters">
      <legend class="mbe-1 p-0 text-sm font-semibold">{stt("legend")}</legend>
      <Index each={props.rows}>
        {(row) => {
          const reasonId = () => `ws-new-starter-${base}-${row().id}`;
          const reason = () => REASON[row().state];
          return (
            <div class="flex flex-col gap-[0.15rem]" data-starter={row().id} data-state={row().state}>
              <Checkbox
                label={stt(`${row().id}.name`)}
                detail={stt(`${row().id}.line`)}
                checked={row().ticked}
                disabled={row().disabled || props.disabled === true}
                aria-describedby={reason() === null ? undefined : reasonId()}
                onChange={(on) => { props.onTick(row().id, on); }}
              />
              <Show when={reason()}>{(key) => <p class={cx(DIALOG_NOTE, "ps-[2rem]")} id={reasonId()}>{stt(key())}</p>}</Show>
            </div>
          );
        }}
      </Index>
    </fieldset>
  );
}
