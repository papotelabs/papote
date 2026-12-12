// The permission change an update, a reinstall or a downgrade brings, as lines of the install
// confirmation (wiki: Updates and distribution › Plugin updates, "Permissions: added ones always
// ask"): what it asks for that the version it replaces did not, marked new; what it no longer asks
// for; or that nothing changes. From the plan's `permissions` diff: the items as written
// (`addedItems`, `removedItems`) when there are any, since the drawn block cannot say every glob;
// else the block's rows.

import type { PermissionDiff } from "@bindings/PermissionDiff";
import { Show, createMemo } from "solid-js";
import { diffText } from "../../state/updateDiff";
import { permissionRows } from "../../state/storePage";
import { ux } from "../../state/pluginUpdateStrings";
import { IF_NEW } from "./installLook";

export function UpdateDiffLines(props: { diff: PermissionDiff; replaces: string }) {
  const added = createMemo(() => listOf(props.diff.addedItems, props.diff.added));
  const removed = createMemo(() => listOf(props.diff.removedItems, props.diff.removed));
  return (
    <>
      <Show when={added()}>
        {(list) => (
          <li data-part="permissions-added">
            <span class={IF_NEW}>{ux("diff.new")}</span> {ux("diff.added", { from: props.replaces, list: list() })}
          </li>
        )}
      </Show>
      <Show when={removed()}>{(list) => <li data-part="permissions-removed">{ux("diff.removed", { list: list() })}</li>}</Show>
      <Show when={!added() && !removed()}>
        <li data-part="permissions-same">{ux("diff.same", { from: props.replaces })}</li>
      </Show>
    </>
  );
}

/** The change as one line, or "" when there is none. */
function listOf(items: readonly string[], block: PermissionDiff["added"]): string {
  if (items.length > 0) return items.join(", ");
  return diffText(permissionRows(block));
}
