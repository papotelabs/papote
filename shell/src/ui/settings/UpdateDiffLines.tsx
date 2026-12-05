// The permission change an update, a reinstall or a downgrade brings, as lines of the install
// confirmation (wiki: Updates and distribution › Plugin updates, "Permissions: added ones always
// ask"): what it asks for that the version it replaces did not, marked new; what it no longer asks
// for; or that nothing changes. From the plan's `permissions` diff.

import type { PermissionDiff } from "@bindings/PermissionDiff";
import { Show, createMemo } from "solid-js";
import { diffText } from "../../state/updateDiff";
import { permissionRows } from "../../state/storePage";
import { ux } from "../../state/pluginUpdateStrings";
import { IF_NEW } from "./installLook";

export function UpdateDiffLines(props: { diff: PermissionDiff; replaces: string }) {
  const added = createMemo(() => permissionRows(props.diff.added));
  const removed = createMemo(() => permissionRows(props.diff.removed));
  return (
    <>
      <Show when={added().length > 0}>
        <li data-part="permissions-added">
          <span class={IF_NEW}>{ux("diff.new")}</span> {ux("diff.added", { from: props.replaces, list: diffText(added()) })}
        </li>
      </Show>
      <Show when={removed().length > 0}>
        <li data-part="permissions-removed">{ux("diff.removed", { list: diffText(removed()) })}</li>
      </Show>
      <Show when={added().length === 0 && removed().length === 0}>
        <li data-part="permissions-same">{ux("diff.same", { from: props.replaces })}</li>
      </Show>
    </>
  );
}
