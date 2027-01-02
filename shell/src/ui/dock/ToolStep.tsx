// A tool call that is not running, drawn by BlockView: its mark (✓ answered, ✕ failed, – declined,
// a dot never answered), its name in words (the raw id in its tooltip), and, on a failure, the
// reason in one line with Investigate. The row is a disclosure: opened, it shows the raw id, the
// input as indented JSON and the result's text, each cut to a readable length with "Show all" for
// the rest. A `papote.confirm` the approval level let through, which raised no card, gets a settled
// line under it naming the action. Explain's "?" ends the row, its explanation opening under it.

import { Show, createSignal, createUniqueId } from "solid-js";
import { SCROLL_FOCUS } from "../lib/scrollFocus";
import type { ToolResult } from "../../state/command";
import { toolName } from "../../state/format";
import { useToolWords } from "./toolNames";
import { buildToolCallText, toolCallKey } from "../../state/explain";
import { toolCallContext } from "../../state/investigate";
import { capText, failureReason, inputText, wentAheadAction } from "../../state/toolSteps";
import { tt, ttAround } from "../../state/turnStrings";
import { SETTLED_TONE } from "../cards/look";
import { ExplainOpen } from "../ExplainBlock";
import { EXPLAIN_IN_LINE, ExplainButton, createExplain } from "../ExplainButton";
import { InvestigateButton } from "../InvestigateButton";
import { Button } from "../lib";
import { LockedLine } from "../secrets/LockedLine";
import { useDeclined } from "./declinedContext";
import * as L from "./look";
import * as S from "./toolStepLook";

/** How a call that is not running ended: answered, failed, declined, or never answered (ToolGroup counts them too). */
export function stepState(result: ToolResult | undefined, declined = false): "done" | "failed" | "waiting" | "declined" {
  if (declined) return "declined";
  if (result === undefined) return "waiting";
  return result.isError ? "failed" : "done";
}

/** Each mark's glyph and words; `partial` is a group's alone (some of its calls failed). */
export const STEP_GLYPH = { done: "✓", failed: "✕", waiting: "·", declined: "–", partial: "⚠" } as const;
export const STEP_WORDS = { done: "tool.done", failed: "tool.failed", waiting: "tool.waiting", declined: "tool.declined", partial: "tool.partial" } as const;

export function ToolStep(props: { callId: string; tool: string; input: unknown; result: ToolResult | undefined; conversation: string }) {
  const declined = useDeclined();
  const toolWords = useToolWords();
  const state = () => stepState(props.result, declined(props.callId));
  // A call refused because the secret store was locked gets the locked line, with Unlock….
  const locked = () => props.result?.isError === true && props.result.failure === "secretStoreLocked";
  // A declined call is not a failure: no reason in the bad tone, no Investigate.
  const failed = () => (state() === "failed" ? props.result ?? null : null);
  const reason = () => (failed() && !locked() ? failureReason(props.result) : null);
  const wentAhead = () => wentAheadAction(props.tool, props.input, props.result);
  const text = () => buildToolCallText(props.tool, props.input, props.result);
  const explain = createExplain(() => props.conversation, () => toolCallKey(props.callId), text);
  const [open, setOpen] = createSignal(false);
  const detailsId = createUniqueId();
  return (
    <>
      <div class={S.STEP_ROW} data-tool={props.tool} data-step={state()}>
        <Button
          emphasis="low"
          class={S.STEP_TOGGLE}
          aria-expanded={open()}
          aria-controls={detailsId}
          title={toolName(props.tool)}
          data-action="tool-details"
          onPress={() => setOpen(!open())}
        >
          <span class={S.STEP_CHEVRON} aria-hidden="true">›</span>
          <span class={L.STEP_MARK[state()]} aria-hidden="true">{STEP_GLYPH[state()]}</span>
          <span class="sr-only">{tt(STEP_WORDS[state()])}</span>
          <span class={S.STEP_NAME} data-tool-name="">{toolWords(props.tool)}</span>
        </Button>
        <Show when={reason()}>{(r) => <span class={S.STEP_WHY} title={r()} data-step-why="">{r()}</span>}</Show>
        <Show when={failed()}>
          {(r) => <InvestigateButton context={() => toolCallContext("tool-call", props.conversation, props.tool, props.input, r())} />}
        </Show>
        <ExplainButton control={explain} class={EXPLAIN_IN_LINE} />
      </div>
      <Show when={open()}>
        <div class={S.STEP_DETAILS} id={detailsId} data-step-details="">
          <p class={S.STEP_PART_HEAD}>{tt("tool.id")} <code class={S.STEP_ID}>{toolName(props.tool)}</code></p>
          <CappedText label={tt("tool.input")} text={inputText(props.input)} empty={tt("tool.noInput")} part="input" />
          <CappedText label={tt("tool.result")} text={props.result?.content ?? ""} empty={tt("tool.noResult")} part="result" />
        </div>
      </Show>
      <Show when={wentAhead()}>{(action) => <WentAhead action={action()} />}</Show>
      <Show when={locked()}>
        <LockedLine tool={props.tool} />
      </Show>
      <ExplainOpen control={explain} conversation={props.conversation} id={toolCallKey(props.callId)} area="Explain: tool call" text={text} />
    </>
  );
}

/** An input or a result: its label, then its text cut to CAP_CHARS or CAP_LINES, "Show all" for the rest. */
function CappedText(props: { label: string; text: string; empty: string; part: string }) {
  const [all, setAll] = createSignal(false);
  const capped = () => capText(props.text);
  const labelId = createUniqueId();
  return (
    <div class={S.STEP_PART} data-step-part={props.part}>
      <p class={S.STEP_PART_HEAD} id={labelId}>{props.label}</p>
      <Show when={props.text !== ""} fallback={<p class={S.STEP_EMPTY}>{props.empty}</p>}>
        {/* Focusable, so the keyboard can scroll a long text; a group, so the name it is given counts (a bare `pre` may carry none). */}
        <pre class={S.STEP_TEXT} role="group" {...SCROLL_FOCUS} aria-labelledby={labelId}>{all() ? props.text : capped().head}</pre>
        <Show when={capped().cut}>
          <Button emphasis="low" tone="primary" class="self-start" data-action="show-all" aria-expanded={all()} onPress={() => setAll(!all())}>
            {all() ? tt("tool.showLess") : tt("tool.showAll", { count: capped().total })}
          </Button>
        </Show>
      </Show>
    </div>
  );
}

/** A `papote.confirm` the approval level let through: the action it went ahead with, settled, in the ok tone. */
function WentAhead(props: { action: string }) {
  const [before, after] = ttAround("tool.wentAhead", "action");
  return (
    <output class={SETTLED_TONE.ok} data-went-ahead="">
      <span>✓ {before}<b>{props.action}</b>{after}</span>
    </output>
  );
}
