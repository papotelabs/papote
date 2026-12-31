// The open conversation's head, after the chip: what it cost and how full its context is
// (ConversationView.tsx's meta line).

import type { Conversation } from "@bindings/Conversation";
import { Show } from "solid-js";
import { formatTokens } from "../../state/format";
import { conversationCostText } from "../../state/planCost";
import { CostEstimate } from "./ProviderNotes";
import * as L from "./look";

/**
 * "12% context": the context's size after the latest model call as a share of the model's
 * window; "84k tokens" while no provider has reported the window; nothing before the first call.
 */
function ContextSize(props: { tokens: number; window: number | undefined }) {
  const exact = () => props.tokens.toLocaleString("en-US");
  return (
    <Show
      when={props.window}
      fallback={
        <span class={L.CONTEXT_SIZE} data-context-tokens={props.tokens} title={`Context: ${exact()} tokens after the latest model call`}>
          {formatTokens(props.tokens)} tokens
        </span>
      }
    >
      {(w) => (
        <span
          class={L.CONTEXT_SIZE}
          data-context-tokens={props.tokens}
          data-context-window={w()}
          title={`Context: ${exact()} of ${w().toLocaleString("en-US")} tokens after the latest model call`}
        >
          {formatShare(props.tokens, w())} context
        </span>
      )}
    </Show>
  );
}

/** "<1%", "8%", "100%": whole percents, never 0% for a context that holds something. */
function formatShare(tokens: number, window: number): string {
  const share = (tokens / window) * 100;
  return share < 1 ? "<1%" : `${Math.round(share)}%`;
}

/**
 * "· <cost> · <context>", after the chip: "est." after an outside agent's cost, then the
 * context's size once a model call has reported it.
 */
export function CostAndContext(props: { conversation: Conversation }) {
  return (
    <>
      · {conversationCostText(props.conversation)}<CostEstimate conversation={props.conversation} />
      <Show when={props.conversation.contextTokens}>
        {(tokens) => <>{" "}· <ContextSize tokens={tokens()} window={props.conversation.contextWindow} /></>}
      </Show>
    </>
  );
}
