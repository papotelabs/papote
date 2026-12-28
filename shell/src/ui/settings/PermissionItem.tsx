// One line of a plugin's permissions: its icon, title, values and note. The store page
// (StoreSections.tsx) and the install view (InstallSections.tsx) each draw a value their own way.

import { For, Show, type JSX } from "solid-js";
import type { PermissionRow } from "../../state/storePage";
import { Glyph } from "../lib";
import { cx } from "../lib/native";
import { NMAIN, NMETA } from "../look";
import { MP_PERM, MP_PERM_ICON, MP_VALS } from "./storeLook";

export function PermissionItem(props: { row: PermissionRow; value: (value: string) => JSX.Element }) {
  return (
    <li class={MP_PERM} data-permission={props.row.key}>
      <Glyph name={props.row.icon} class={MP_PERM_ICON} />
      <div class={NMAIN}>
        <b>{props.row.title}</b>
        <span class={cx(NMETA, MP_VALS)}>
          <For each={props.row.values}>{props.value}</For>
        </span>
        <Show when={props.row.note}>{(n) => <span class={NMETA}>{n()}</span>}</Show>
      </div>
    </li>
  );
}
