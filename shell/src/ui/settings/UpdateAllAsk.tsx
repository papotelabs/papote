// The updates of Update all's confirmation whose plan adds a permission (wiki: Updates and
// distribution › Updates and the policy, "added permissions always ask"): each from → to, what it
// asks for that the version installed did not (UpdateDiffLines, as the card's Review update shows
// it), and **Allow**. Allowed, it is installed with the others (state/updateRun.ts); **Allow all**
// when there are several.

import { For, Show } from "solid-js";
import { allowAllUpdates, allowUpdate, type BatchItem } from "../../state/updateRun";
import { offerText } from "../../state/updateStrip";
import { ux } from "../../state/pluginUpdateStrings";
import { Checkbox } from "../lib";
import { UpdateDiffLines } from "./UpdateDiffLines";

export function UpdateAllAsk(props: { items: readonly BatchItem[]; locked: boolean }) {
  const allowedCount = () => props.items.filter((i) => i.allowed).length;
  return (
    <div class="flex flex-col gap-2" data-part="ask">
      <ul class="m-0 flex list-none flex-col gap-2 p-0 text-sm">
        <For each={props.items}>
          {(i) => (
            <li class="flex flex-col gap-1" data-plugin={i.offer.plugin} data-status={i.status} data-allowed={i.allowed ? "true" : "false"}>
              <div class="flex flex-wrap items-start gap-2">
                <span class="min-w-0 flex-1">{offerText(i.offer, i.name)}</span>
                <Checkbox
                  label={ux("all.allow")}
                  aria-label={ux("all.allowLabel", { name: i.name, to: i.offer.offered })}
                  checked={i.allowed}
                  disabled={props.locked}
                  data-action="allow-update"
                  data-plugin={i.offer.plugin}
                  onChange={(on) => { allowUpdate(i.offer.plugin, on); }}
                />
              </div>
              <Show when={i.plan}>
                {(p) => (
                  <ul class="m-0 flex list-disc flex-col gap-1 ps-5 text-xs text-muted">
                    <UpdateDiffLines diff={p().permissions} replaces={p().replaces ?? i.offer.installed} />
                  </ul>
                )}
              </Show>
            </li>
          )}
        </For>
      </ul>
      <Show when={props.items.length > 1}>
        <Checkbox
          label={ux("all.allowAll")}
          checked={allowedCount() === props.items.length}
          indeterminate={allowedCount() > 0 && allowedCount() < props.items.length}
          disabled={props.locked}
          data-action="allow-all-updates"
          onChange={(on) => { allowAllUpdates(on); }}
        />
      </Show>
    </div>
  );
}
