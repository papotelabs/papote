// Update all's one confirmation (wiki: Updates and distribution › Updates and the policy: "a single
// confirmation listing them"): the offers whose plan adds no permission, each from → to, a security
// fix marked; then those whose plan adds one, with what it adds and **Allow** (UpdateAllAsk): an
// allowed one is installed with the others; then those left out and why (a conflict, a plan that
// could not be made, a review not planned). **Update <n>** installs them one after another
// (state/updateRun.ts), the toast after offering Undo for all; **Cancel** installs nothing.
// Papote's own update, when listed, comes first, set apart (mockup `.mk-ua-self`): installed last,
// it restarts Papote; alone, the title is "Update Papote?" and the button "Update and restart".

import { For, Show, createMemo } from "solid-js";
import { batchAllowable, batchLeft, batchTaken, cancelUpdateAll, confirmUpdateAll, updateBatch, type BatchItem } from "../../state/updateRun";
import { allConfirmLabel, allTitle, offerText } from "../../state/updateStrip";
import { ux, uxCount } from "../../state/pluginUpdateStrings";
import { Button, Dialog, Glyph } from "../lib";
import { MK_UA_SELF } from "./marketLook";
import { RichText } from "./WithPart";
import { UpdateAllAsk } from "./UpdateAllAsk";

const leftText = (i: BatchItem): string =>
  i.status === "review"
    ? ux("all.leftReview", { name: i.name, to: i.offer.offered })
    : ux("all.leftRefused", { name: i.name, to: i.offer.offered, message: i.message ?? "" });

export function UpdateAllDialog() {
  const taken = createMemo(() => batchTaken(updateBatch.items));
  // Those that need no Allow; an allowed one stays in its own list, checked, while it installs.
  const plain = createMemo(() => taken().filter((i) => !i.allowed));
  const ordered = createMemo(() => {
    const allowable = batchAllowable(updateBatch.items);
    return updateBatch.items.filter((i) => i.allowed || allowable.includes(i));
  });
  const left = createMemo(() => batchLeft(updateBatch.items));
  const installing = () => updateBatch.phase === "installing";
  const count = () => taken().length;
  const papote = () => updateBatch.papote;
  /** What Update installs: the plugins taken, and Papote. */
  const total = () => count() + (papote() === null ? 0 : 1);
  const asking = () => ordered().length > 0;
  const title = () => allTitle(count(), ordered().length, papote() !== null);
  return (
    <Dialog
      open
      title={title()}
      class="text-start"
      data-dialog="update-all"
      onClose={() => { if (!installing()) cancelUpdateAll(); }}
    >
      <Show when={papote()}>
        {(p) => (
          <div class={MK_UA_SELF} data-part="papote">
            <Glyph name="zap" />
            <span>
              <RichText
                text={ux(count() > 0 ? "all.papoteLast" : "all.papoteRestarts")}
                parts={{ item: () => <b>{ux("all.papote", { from: p().from, to: p().to })}</b> }}
              />
            </span>
          </div>
        )}
      </Show>
      <Show when={papote() !== null && count() === 0 && !asking()}>
        <p class="m-0 text-sm" data-part="papote-lede">{ux("all.papoteLede")}</p>
      </Show>
      <Show when={count() > 0 || asking()} fallback={<Show when={papote() === null}><p class="m-0 text-sm">{ux("all.none")}</p></Show>}>
        <Show when={count() > 0} fallback={<p class="m-0 text-sm" data-part="ask-lede">{uxCount("all.askLede", ordered().length)}</p>}>
          <p class="m-0 text-sm">{ux(papote() === null ? "all.lede" : "all.ledePlugins")}</p>
        </Show>
        <Show when={plain().length > 0}>
          <ul class="m-0 flex list-disc flex-col gap-1 ps-5 text-sm" data-part="taken">
            <For each={plain()}>
              {(i) => <li data-plugin={i.offer.plugin} data-status={i.status}>{offerText(i.offer, i.name)}</li>}
            </For>
          </ul>
        </Show>
      </Show>
      <Show when={asking()}>
        <Show when={count() > 0 && plain().length > 0}><p class="m-0 text-sm">{uxCount("all.ask", ordered().length)}</p></Show>
        <UpdateAllAsk items={ordered()} locked={updateBatch.phase !== "confirm"} />
      </Show>
      <Show when={left().length > 0}>
        <Show when={count() > 0 || asking()}><p class="m-0 text-sm">{ux("all.left")}</p></Show>
        <ul class="m-0 flex list-disc flex-col gap-1 ps-5 text-sm text-muted" data-part="left">
          <For each={left()}>{(i) => <li data-plugin={i.offer.plugin} data-status={i.status}>{leftText(i)}</li>}</For>
        </ul>
      </Show>
      <div class="flex flex-wrap items-center gap-2">
        <span class="flex-1" />
        <Button size="large" emphasis="low" disabled={installing()} onPress={cancelUpdateAll}>
          {total() > 0 || asking() ? ux("all.cancel") : ux("all.close")}
        </Button>
        <Show when={total() > 0 || asking()}>
          <Button
            size="large"
            tone="primary"
            disabled={installing() || total() === 0}
            aria-busy={installing() ? "true" : undefined}
            data-action="confirm-update-all"
            onPress={() => void confirmUpdateAll()}
          >
            {allConfirmLabel(count(), papote() !== null)}
          </Button>
        </Show>
      </div>
    </Dialog>
  );
}
