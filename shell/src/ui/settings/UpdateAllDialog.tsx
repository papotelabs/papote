// Update all's one confirmation (wiki: Updates and distribution › Updates and the policy: "a single
// confirmation listing them"): the offers whose plan adds no permission, each from → to, a security
// fix marked; then those left out and why (one adds a permission: reviewed on its card; one could
// not be planned: the reason). **Update <n>** installs them one after another (state/updateRun.ts),
// the toast after offering Undo for all; **Cancel** installs nothing.

import { For, Show, createMemo } from "solid-js";
import { cancelUpdateAll, confirmUpdateAll, updateBatch, type BatchItem } from "../../state/updateRun";
import { offerText } from "../../state/updateStrip";
import { ux, uxCount } from "../../state/pluginUpdateStrings";
import { Button, Dialog } from "../lib";

const leftText = (i: BatchItem): string =>
  i.status === "review"
    ? ux("all.leftReview", { name: i.name, to: i.offer.offered })
    : ux("all.leftRefused", { name: i.name, to: i.offer.offered, message: i.message ?? "" });

export function UpdateAllDialog() {
  const taken = createMemo(() => updateBatch.items.filter((i) => i.status === "ready" || i.status === "installing" || i.status === "installed" || i.status === "failed"));
  const left = createMemo(() => updateBatch.items.filter((i) => i.status === "review" || i.status === "refused"));
  const installing = () => updateBatch.phase === "installing";
  const count = () => taken().length;
  return (
    <Dialog
      open
      title={count() > 0 ? uxCount("all.title", count()) : ux("strip.label")}
      class="text-start"
      data-dialog="update-all"
      onClose={() => { if (!installing()) cancelUpdateAll(); }}
    >
      <Show when={count() > 0} fallback={<p class="m-0 text-sm">{ux("all.none")}</p>}>
        <p class="m-0 text-sm">{ux("all.lede")}</p>
        <ul class="m-0 flex list-disc flex-col gap-1 ps-5 text-sm" data-part="taken">
          <For each={taken()}>
            {(i) => <li data-plugin={i.offer.plugin} data-status={i.status}>{offerText(i.offer, i.name)}</li>}
          </For>
        </ul>
      </Show>
      <Show when={left().length > 0}>
        <Show when={count() > 0}><p class="m-0 text-sm">{ux("all.left")}</p></Show>
        <ul class="m-0 flex list-disc flex-col gap-1 ps-5 text-sm text-muted" data-part="left">
          <For each={left()}>{(i) => <li data-plugin={i.offer.plugin} data-status={i.status}>{leftText(i)}</li>}</For>
        </ul>
      </Show>
      <div class="flex flex-wrap items-center gap-2">
        <span class="flex-1" />
        <Button size="large" emphasis="low" disabled={installing()} onPress={cancelUpdateAll}>
          {count() > 0 ? ux("all.cancel") : ux("all.close")}
        </Button>
        <Show when={count() > 0}>
          <Button size="large" tone="primary" disabled={installing()} aria-busy={installing() ? "true" : undefined} data-action="confirm-update-all" onPress={() => void confirmUpdateAll()}>
            {uxCount("all.confirm", count())}
          </Button>
        </Show>
      </div>
    </Dialog>
  );
}
