// Explain, on a card or a tool call of a conversation: a small button that asks the server for the
// thing in plain words (state/explain.ts), and the collapsible block that shows it in place, right
// under it: a loader while it runs, Markdown when done, and on failure the message with Retry and
// Investigate. Open after the first press; hiding it keeps the cached answer, so showing it again
// asks nothing.

import { Match, Show, Switch, createSignal } from "solid-js";
import { explains, type ExplainState } from "../state/explain";
import { exs } from "../state/explainStrings";
import { areaContext, conversationRef, type ErrorContext } from "../state/investigate";
import { MessageMarkdown } from "./dock/MessageMarkdown";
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
}) {
  const entry = (): ExplainState | undefined => explains.get(props.conversation, props.id);
  return (
    <div class="mt-1 rounded-md border border-border-strong bg-surface-2 px-3 py-2 text-sm" data-explain-block="" data-explain-state={entry()?.state ?? "none"}>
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

/**
 * The Explain button with its block under it. `id` is the cache key (state/explain.ts `cardKey`,
 * `toolCallKey`); `text` builds the Markdown sent, only when the server is asked.
 */
export function Explain(props: { conversation: string; id: string; area: string; text: () => string; class?: string }) {
  const [open, setOpen] = createSignal(false);
  const press = () => {
    if (open()) {
      setOpen(false);
      return;
    }
    setOpen(true);
    void explains.explain(props.conversation, props.id, props.text);
  };
  return (
    <div class={props.class ?? "flex flex-col items-start"} data-explain="">
      <Button
        size="small"
        emphasis="low"
        icon="circle-help"
        title={exs("button.title")}
        aria-expanded={open()}
        data-action="explain"
        onPress={press}
      >
        {open() ? exs("button.hide") : exs("button")}
      </Button>
      <Show when={open()}>
        <div class="w-full">
          <ExplainBlock conversation={props.conversation} id={props.id} area={props.area} text={props.text} onHide={() => setOpen(false)} />
        </div>
      </Show>
    </div>
  );
}
