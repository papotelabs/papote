// The usage meter at the end of the status line (mockups: header-redo/1 to 5): the context's share
// as a ring and a percent at every width, "context" after it and the cost before it where the row
// has room (headFit.tsx); the cost alone before any model call. Its tone warns from 80% and alarms
// from 95%. A press opens Details (UsageDetails.tsx), a popover of the library's, which takes
// focus and gives it back as the others do; Edit tags… there opens the tags dialog.

import type { Conversation } from "@bindings/Conversation";
import { Show, createEffect, createSignal, on } from "solid-js";
import { choices } from "../../state/choices";
import { contextUse, formatShare, meterName, usageTone } from "../../state/contextUse";
import { formatTokens } from "../../state/format";
import { conversationCostText } from "../../state/planCost";
import { hdt } from "../../state/headStrings";
import { costEstimated } from "../../state/outside";
import { pt } from "../../state/providerStrings";
import { Button, Popover } from "../lib";
import { TagsDialog } from "./TagsDialog";
import { UsageDetails } from "./UsageDetails";
import { useHeadFit } from "./headFit";
import * as H from "./headLook";

/** The ring's radius in a 16 px box; its circumference is set to 100, so a dash is a percent. */
const RADIUS = 6;

function Ring(props: { percent: number }) {
  const filled = () => Math.max(0, Math.min(100, props.percent));
  return (
    <svg class={H.RING} viewBox="0 0 16 16" aria-hidden="true">
      <circle class={H.RING_TRACK} cx="8" cy="8" r={RADIUS} stroke-width="3" pathLength="100" />
      <circle class={H.RING_VALUE} cx="8" cy="8" r={RADIUS} stroke-width="3" pathLength="100" stroke-dasharray={`${String(filled())} 100`} />
    </svg>
  );
}

export function UsageMeter(props: { conversation: Conversation }) {
  const fit = useHeadFit();
  const [open, setOpen] = createSignal(false);
  const [tags, setTags] = createSignal(false);
  const [button, setButton] = createSignal<HTMLButtonElement>();
  // Another conversation shown in its place closes what this one had open.
  createEffect(on(() => props.conversation.id, () => { setOpen(false); setTags(false); }, { defer: true }));
  const use = () => contextUse(props.conversation);
  const estimated = () => costEstimated(choices.options, props.conversation);
  const cost = () => `${conversationCostText(props.conversation)}${estimated() ? ` ${pt("est")}` : ""}`;
  /** The cost leaves under 28rem, except before the first model call, when it is all the meter says. */
  const showCost = () => use() === null || fit("cost");
  const name = () => meterName(conversationCostText(props.conversation), estimated(), use());
  return (
    <>
      <Button
        ref={setButton}
        class={H.METER_PLACE}
        emphasis="low"
        title={name()}
        aria-controls={`usage-${props.conversation.id}`}
        data-action="usage-meter"
        data-usage={usageTone(use()?.percent ?? null)}
        onPress={() => setOpen(!open())}
      >
        <span class={H.METER[usageTone(use()?.percent ?? null)]}>
          {/* Its name is its words: a part the row leaves out is kept for screen readers (headFit.tsx). */}
          <span class={showCost() ? undefined : "sr-only"} data-meter="cost">{cost()}</span>
          <Show when={showCost() && use()}><span class={H.METER_SEP} aria-hidden="true">·</span></Show>
          <Show when={use()}>
            {(u) => (
              <Show when={u().percent} fallback={<span data-meter="tokens">{hdt("meter.tokens", { tokens: formatTokens(u().tokens) })}</span>}>
                {(p) => (
                  <>
                    <Ring percent={p()} />
                    <span data-meter="share">{formatShare(p())}</span>
                    <span class={fit("context") ? undefined : "sr-only"} data-meter="word">{hdt("meter.context")}</span>
                  </>
                )}
              </Show>
            )}
          </Show>
        </span>
      </Button>
      <Popover
        open={open()}
        anchor={button()}
        placement="bottom-end"
        fit
        width={21}
        label={hdt("details.label")}
        id={`usage-${props.conversation.id}`}
        onClose={() => setOpen(false)}
      >
        <UsageDetails conversation={props.conversation} onEditTags={() => { setOpen(false); setTags(true); }} />
      </Popover>
      <TagsDialog open={tags()} conversation={props.conversation} onClose={() => { setTags(false); button()?.focus(); }} />
    </>
  );
}
