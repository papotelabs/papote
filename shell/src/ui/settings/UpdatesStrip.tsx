// The Updates strip above the Marketplace's cards (mockup settings-marketplace's `.mk-strip`; wiki:
// Updates and distribution › Updates and the policy): how many updates, each plugin from → to, a
// security fix or a withdrawn version in use marked, Papote's own update first (installed last,
// it restarts Papote: state/papoteUpdateStep.ts), then **Update both** / **Update all**, which
// plans each (state/updateRun.ts) and asks once (UpdateAllDialog). An offer whose plan adds a
// permission is named as needing a review: Update all plans it too and lists it apart, to be
// allowed there, or reviewed on its card. Below, a line per version in
// use that its source withdrew with nothing newer (D20): a warning, no Update. Nothing to say,
// no strip.

import { For, Show, createMemo } from "solid-js";
import { pluginUpdatesOn } from "../../state/experimental";
import { papoteUpdate } from "../../state/papoteUpdateStep";
import { loadUpdates, needsReview, pluginUpdates } from "../../state/pluginUpdates";
import { batchOffers, batchProgress, startUpdateAll, updateBatch } from "../../state/updateRun";
import { stripLine, updateAllLabel } from "../../state/updateStrip";
import { ux, uxCount } from "../../state/pluginUpdateStrings";
import { Button, Glyph } from "../lib";
import { MK_STRIP, MK_STRIP_LBL, MK_STRIP_WARN } from "./marketLook";
import { UpdateAllDialog } from "./UpdateAllDialog";

export function UpdatesStrip(props: { nameOf: (plugin: string) => string }) {
  const offers = () => pluginUpdates.offers;
  const papote = createMemo(() => papoteUpdate());
  const count = () => offers().length + (papote() === null ? 0 : 1);
  const takes = createMemo(() => {
    const b = batchOffers(offers(), needsReview);
    return b.take.length + b.planReview.length + (papote() === null ? 0 : 1);
  });
  // Papote's update alone still reads Update all (mockup, Only Papote).
  const label = () => (papote() !== null && takes() === 1 ? ux("strip.updateAll") : updateAllLabel(takes()));
  const progress = () => {
    if (updateBatch.phase === "papote") return ux("strip.papoteWorking");
    const p = batchProgress(updateBatch.items, updateBatch.phase);
    return updateBatch.phase === "installing" ? ux("strip.installing", p) : ux("strip.preparing", p);
  };
  const working = () => updateBatch.phase === "preparing" || updateBatch.phase === "installing" || updateBatch.phase === "papote";
  const failed = () => (pluginUpdates.load.status === "error" ? pluginUpdates.load.message : null);
  const shown = () => count() > 0 || pluginUpdates.withdrawn.length > 0 || failed() !== null;

  return (
    <>
    <Show when={shown()}>
      <section class={MK_STRIP} aria-label={ux("strip.label")} data-part="updates-strip" data-count={count()} data-papote={papote()?.to}>
        <Show when={count() > 0}>
          <span class={MK_STRIP_LBL}><Glyph name="zap" /> {uxCount("strip.count", count())}</span>
          <span class="text-xs text-muted" data-part="strip-line">{stripLine(offers(), props.nameOf, needsReview, papote(), pluginUpdatesOn())}</span>
          <span class="flex-1" />
          <Show when={working()}>
            <output class="text-xs text-muted">{progress()}</output>
          </Show>
          <Show when={takes() > 0}>
            <Button
              tone="primary"
              disabled={updateBatch.phase !== "idle"}
              aria-busy={working() ? "true" : undefined}
              aria-haspopup="dialog"
              data-action="update-all"
              onPress={() => void startUpdateAll(offers(), props.nameOf, papote())}
            >
              {label()}
            </Button>
          </Show>
        </Show>
        <For each={pluginUpdates.withdrawn}>
          {(w) => (
            <p class={MK_STRIP_WARN} data-part="withdrawn" data-plugin={w.plugin}>
              <Glyph name="triangle-alert" />
              <span>{ux("strip.withdrawn", { name: props.nameOf(w.plugin), version: w.version })}</span>
            </p>
          )}
        </For>
        <Show when={failed()}>
          {(m) => (
            <p class={MK_STRIP_WARN} role="alert">
              <Glyph name="circle-alert" />
              <span>{ux("strip.loadFailed", { message: m() })}</span>
              <Button emphasis="low" onPress={() => void loadUpdates()}>{ux("strip.retry")}</Button>
            </p>
          )}
        </Show>
      </section>
    </Show>
    {/* Outside the strip: the offers go as they are installed, while the dialog still shows. */}
    <Show when={updateBatch.phase === "confirm" || updateBatch.phase === "installing"}>
      <UpdateAllDialog />
    </Show>
    </>
  );
}
