// Explain, on a card or a tool call of a conversation: its "?" button (ExplainButton.tsx), inside the
// card's or step's row, asks the server for the thing in plain words (state/explain.ts), and the
// collapsible block here shows it in place, right under the card or step: a loader while it runs,
// Markdown when done, and on failure the message with Try again and Investigate. Open after the first
// press; hiding it keeps the cached answer, so showing it again asks nothing.

import { Match, Show, Switch } from "solid-js";
import { explains, type ExplainState } from "../state/explain";
import { exs } from "../state/explainStrings";
import { areaContext, conversationRef, type ErrorContext } from "../state/investigate";
import { MessageMarkdown } from "./dock/MessageMarkdown";
import type { ExplainControl } from "./ExplainButton";
import { InvestigateButton } from "./InvestigateButton";
import { Button, Spinner } from "./lib";

/** The context Investigate gets for an explanation that failed: the card or call it was for, and its conversation. */
export function explainFailureContext(conversation: string, area: string, message: string, key: string): ErrorContext {
  return {
    ...areaContext("explain", area, message, { details: { Explained: key } }),
    conversation: conversationRef(conversation),
  };
}

/** The block under the button: what the cache holds for the entry. */
export function ExplainBlock(props: {
  conversation: string;
  /** The cache key of the card or call. */
  id: string;
  /** What the failure's Investigate calls the place (`Explain: question card`). */
  area: string;
  /** The Markdown sent, built when asked. */
  text: () => string;
  onHide: () => void;
  /** The element's id, which its button's `aria-controls` names. */
  domId?: string;
}) {
  const entry = (): ExplainState | undefined => explains.get(props.conversation, props.id);
  return (
    <div id={props.domId} class="mt-1 rounded-md border border-border-strong bg-surface-2 px-3 py-2 text-sm" data-explain-block="" data-explain-state={entry()?.state ?? "none"}>
      <Switch>
        <Match when={entry()?.state === "loading" || entry() === undefined}>
          <Spinner label={exs("block.loading")} />
        </Match>
        <Match when={(() => { const e = entry(); return e?.state === "done" ? e : null; })()}>
          {(e) => <MessageMarkdown text={e().text} />}
        </Match>
        <Match when={(() => { const e = entry(); return e?.state === "failed" ? e : null; })()}>
          {(e) => (
            <div class="flex flex-col gap-2">
              <p class="text-bad-text" role="alert">{exs("block.failed", { message: e().message })}</p>
              <div class="flex flex-wrap items-center gap-2">
                <Button size="small" emphasis="low" icon="rotate-cw" data-action="explain-retry" onPress={() => void explains.retry(props.conversation, props.id, props.text)}>
                  {exs("block.retry")}
                </Button>
                <InvestigateButton context={() => explainFailureContext(props.conversation, props.area, e().message, props.id)} />
              </div>
            </div>
          )}
        </Match>
      </Switch>
      <div class="mt-1">
        <Button size="small" emphasis="low" icon="chevron-down" data-action="explain-hide" onPress={props.onHide}>{exs("block.hide")}</Button>
      </div>
    </div>
  );
}

/** The block of `control` while it is open, under the card or step whose row holds its button. */
export function ExplainOpen(props: { control: ExplainControl; conversation: string; id: string; area: string; text: () => string }) {
  return (
    <Show when={props.control.open()}>
      <ExplainBlock
        domId={props.control.blockId}
        conversation={props.conversation}
        id={props.id}
        area={props.area}
        text={props.text}
        onHide={() => { props.control.hide(); }}
      />
    </Show>
  );
}
