// What the usage meter's Details popover holds (mockup: header-redo/4): the title whole, the cost
// and why it is an estimate, the context in tokens with Compact (the ⋯ menu's), the model an
// outside agent ran, the tags with Edit tags…, and the pills plugins attached.

import type { Conversation } from "@bindings/Conversation";
import { Show } from "solid-js";
import { choices } from "../../state/choices";
import { compacting, runCompaction } from "../../state/conversationCompact";
import { compactWhy } from "../../state/conversationMenu";
import { tagsWhy } from "../../state/conversationTags";
import { contextUse, formatShare, usageTone } from "../../state/contextUse";
import { titleOrUntitled } from "../../state/conversationStrings";
import { conversationCostText } from "../../state/planCost";
import { hdt } from "../../state/headStrings";
import { costEstimated, ranLine } from "../../state/outside";
import { pt } from "../../state/providerStrings";
import { Button, Progress } from "../lib";
import { MetaPills } from "./MetaPills";
import { TagList } from "./TagList";
import * as H from "./headLook";

const TONE = { neutral: "neutral", warning: "warning", danger: "danger" } as const;

export function UsageDetails(props: { conversation: Conversation; onEditTags: () => void }) {
  const c = () => props.conversation;
  const use = () => contextUse(c());
  const estimated = () => costEstimated(choices.options, c());
  const ran = () => ranLine(choices.options, c());
  const compactNo = () => compactWhy(c().state, c().messageCount);
  const tagsNo = () => tagsWhy(c());
  const exact = (n: number) => n.toLocaleString("en-US");
  return (
    <div class={H.DETAILS} data-usage-details="">
      <p class={H.DETAILS_TITLE}>{titleOrUntitled(c().title)}</p>
      <h3 class={H.DETAILS_SEC}>{hdt("details.usage")}</h3>
      <div class={H.DETAILS_KV} data-details="cost">
        <span class={H.DETAILS_KEY}>{hdt("details.cost")}</span>
        <div class={H.DETAILS_VALUE}>
          <span>{conversationCostText(c())}<Show when={estimated()}>{" "}{pt("est")}</Show></span>
          <Show when={estimated()}><p class={H.DETAILS_NOTE}>{pt("est.title")}</p></Show>
        </div>
      </div>
      <div class={H.DETAILS_KV} data-details="context">
        <span class={H.DETAILS_KEY}>{hdt("details.context")}</span>
        <div class={H.DETAILS_VALUE}>
          <Show when={use()} fallback={<p class={H.DETAILS_NOTE}>{hdt("details.noContext")}</p>}>
            {(u) => (
              <>
                <Show when={u().percent} fallback={<span>{hdt("details.tokens", { tokens: exact(u().tokens) })}</span>}>
                  {(p) => (
                    <>
                      <span>{hdt("details.share", { share: formatShare(p()), tokens: exact(u().tokens), window: exact(u().window ?? 0) })}</span>
                      <Progress
                        label={hdt("details.contextBar")}
                        progress={{ value: Math.min(u().tokens, u().window ?? u().tokens), max: u().window ?? u().tokens }}
                        tone={TONE[usageTone(p())]}
                        valueText={formatShare(p())}
                      />
                    </>
                  )}
                </Show>
                <div class={H.DETAILS_ROW}>
                  <span class={H.DETAILS_NOTE}>{hdt("details.after")}</span>
                  <Button
                    class={H.DETAILS_END}
                    icon="shrink"
                    disabled={compactNo() !== null || compacting(c().id)}
                    title={compactNo() ?? undefined}
                    data-action="details-compact"
                    onPress={() => { void runCompaction(c().id); }}
                  >
                    {compacting(c().id) ? hdt("details.compacting") : hdt("details.compact")}
                  </Button>
                </div>
                <Show when={compactNo()}>{(why) => <p class={H.DETAILS_NOTE}>{why()}</p>}</Show>
              </>
            )}
          </Show>
        </div>
      </div>
      <Show when={ran()}>
        {(r) => (
          <div class={H.DETAILS_KV} data-details="model">
            <span class={H.DETAILS_KEY}>{hdt("details.model")}</span>
            <div class={H.DETAILS_VALUE}><span data-run="model">{r()}</span></div>
          </div>
        )}
      </Show>
      <h3 class={H.DETAILS_SEC}>{hdt("details.tags")}</h3>
      <div class={H.DETAILS_ROW} data-details="tags">
        <Show when={c().tags.length > 0} fallback={<span class={H.DETAILS_NOTE}>{hdt("details.noTags")}</span>}>
          <TagList class={H.DETAILS_ROW} conversation={c()} />
        </Show>
        <Button
          class={H.DETAILS_END}
          emphasis="low"
          disabled={tagsNo() !== null}
          title={tagsNo() ?? undefined}
          aria-haspopup="dialog"
          data-action="details-edit-tags"
          onPress={() => { props.onEditTags(); }}
        >
          {hdt("details.editTags")}
        </Button>
      </div>
      <Show when={(c().meta?.length ?? 0) > 0}>
        <h3 class={H.DETAILS_SEC}>{hdt("details.plugins")}</h3>
        <MetaPills class={H.DETAILS_ROW} conversation={c()} />
      </Show>
    </div>
  );
}
