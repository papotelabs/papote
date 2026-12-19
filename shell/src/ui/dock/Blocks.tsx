// One block of a reply: its text as Markdown, a tool call's step, its thinking. Drawn by MessageView,
// and by ToolGroup for the calls it folds. A command result (`papote.run_trimmed`, with `command`)
// turns its call's step into a CommandStep. A step holds its Explain "?" in its own line, the
// explanation opening under it.

import type { Block } from "@bindings/Block";
import type { CommandMeta } from "@bindings/CommandMeta";
import { Match, Show, Switch } from "solid-js";
import type { ToolResult } from "../../state/command";
import { toolName } from "../../state/format";
import { tt } from "../../state/turnStrings";
import { LockedLine } from "../secrets/LockedLine";
import { CommandStep } from "./CommandStep";
import { MessageMarkdown } from "./MessageMarkdown";
import { RunningStep, type TurnView } from "./TurnLines";
import * as L from "./look";
import { InvestigateButton } from "../InvestigateButton";
import { ExplainOpen } from "../ExplainBlock";
import { EXPLAIN_IN_LINE, ExplainButton, createExplain } from "../ExplainButton";
import { buildToolCallText, toolCallKey } from "../../state/explain";
import { toolCallContext } from "../../state/investigate";

/** A command result with what ran, or null for any other result (or none yet). */
function commandRun(result: ToolResult | undefined): { result: ToolResult; command: CommandMeta } | null {
  return result?.command ? { result, command: result.command } : null;
}

/** `last`: the block text streams into, which carries the caret at its end. */
export function BlockView(props: { block: Block; last: boolean; conversation: string; resultOf: (call: string) => ToolResult | undefined; turn: TurnView }) {
  return (
    <Switch>
      <Match when={props.block.type === "text" && props.block}>
        {(b) => (
          // The block text streams into is Markdown too, with the caret after its last block.
          <MessageMarkdown text={b().text} streaming={props.last} />
        )}
      </Match>
      <Match when={props.block.type === "toolCall" && props.block}>
        {(b) => {
          const ran = () => commandRun(props.resultOf(b().id));
          const running = () => {
            const l = props.turn.live();
            return l.kind === "tool" && l.call === b().id;
          };
          return (
            <Switch fallback={<FinishedStep callId={b().id} tool={b().name} input={b().input} result={props.resultOf(b().id)} conversation={props.conversation} />}>
              <Match when={running()}><RunningStep tool={b().name} name={toolName(b().name)} since={b().startedAt ?? null} /></Match>
              <Match when={ran()}>
                {(r) => {
                  const text = () => buildToolCallText(b().name, b().input, r().result);
                  const explain = createExplain(() => props.conversation, () => toolCallKey(b().id), text);
                  return (
                    <>
                      <CommandStep conversation={props.conversation} name={toolName(b().name)} tool={b().name} input={b().input} result={r().result} command={r().command} explain={explain} />
                      <ExplainOpen control={explain} conversation={props.conversation} id={toolCallKey(b().id)} area="Explain: command" text={text} />
                    </>
                  );
                }}
              </Match>
            </Switch>
          );
        }}
      </Match>
      <Match when={props.block.type === "thinking" && props.block}>
        {(b) => (
          <details class={L.THINKING}>
            <summary class={L.THINKING_SUMMARY}>Thinking</summary>
            <p class={L.THINKING_TEXT}>{b().text}</p>
          </details>
        )}
      </Match>
    </Switch>
  );
}

/** How a call that is not running ended: answered, failed, or never answered (ToolGroup counts them too). */
export function stepState(result: ToolResult | undefined): "done" | "failed" | "waiting" {
  if (result === undefined) return "waiting";
  return result.isError ? "failed" : "done";
}

/** Each mark's glyph and words; `partial` is a group's alone (some of its calls failed). */
export const STEP_GLYPH = { done: "✓", failed: "✕", waiting: "·", partial: "⚠" } as const;
export const STEP_WORDS = { done: "tool.done", failed: "tool.failed", waiting: "tool.waiting", partial: "tool.partial" } as const;

/** A tool call that is not running: ✓ once answered, ✕ when its result is a failure, a dot when never answered. */
function FinishedStep(props: { callId: string; tool: string; input: unknown; result: ToolResult | undefined; conversation: string }) {
  const state = () => stepState(props.result);
  // A call refused because the secret store was locked gets the locked line, with Unlock….
  const locked = () => props.result?.isError === true && props.result.failure === "secretStoreLocked";
  const failed = () => (props.result?.isError === true ? props.result : null);
  const text = () => buildToolCallText(props.tool, props.input, props.result);
  const explain = createExplain(() => props.conversation, () => toolCallKey(props.callId), text);
  return (
    <>
      <div class={L.STEP} data-tool={props.tool} data-step={state()}>
        <span class={L.STEP_MARK[state()]} aria-hidden="true">{STEP_GLYPH[state()]}</span>
        <span class="sr-only">{tt(STEP_WORDS[state()])}</span> {toolName(props.tool)}
        <Show when={failed()}>
          {(r) => <InvestigateButton context={() => toolCallContext("tool-call", props.conversation, props.tool, props.input, r())} />}
        </Show>
        <ExplainButton control={explain} class={EXPLAIN_IN_LINE} />
      </div>
      <Show when={locked()}>
        <LockedLine tool={props.tool} />
      </Show>
      <ExplainOpen control={explain} conversation={props.conversation} id={toolCallKey(props.callId)} area="Explain: tool call" text={text} />
    </>
  );
}
