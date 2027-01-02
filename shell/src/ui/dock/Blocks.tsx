// One block of a reply: its text as Markdown, a tool call's step, its thinking. Drawn by MessageView,
// and by ToolGroup for the calls it folds. A command result (`papote.run_trimmed`, with `command`)
// turns its call's step into a CommandStep. A step holds its Explain "?" in its own line, the
// explanation opening under it.

import type { Block } from "@bindings/Block";
import type { CommandMeta } from "@bindings/CommandMeta";
import { Match, Switch } from "solid-js";
import type { ToolResult } from "../../state/command";
import { toolName } from "../../state/format";
import { useToolWords } from "./toolNames";
import { CommandStep } from "./CommandStep";
import { MessageMarkdown } from "./MessageMarkdown";
import { ToolStep } from "./ToolStep";
import { RunningStep, type TurnView } from "./TurnLines";
import * as L from "./look";
import { ExplainOpen } from "../ExplainBlock";
import { createExplain } from "../ExplainButton";
import { buildToolCallText, toolCallKey } from "../../state/explain";

/** A command result with what ran, or null for any other result (or none yet). */
function commandRun(result: ToolResult | undefined): { result: ToolResult; command: CommandMeta } | null {
  return result?.command ? { result, command: result.command } : null;
}

/**
 * `last`: the block text streams into, which carries the caret at its end. `keep`: the name a text
 * block keeps its folds and diagrams' zoom under, in its conversation (MessageMarkdown.tsx).
 */
export function BlockView(props: { block: Block; last: boolean; conversation: string; resultOf: (call: string) => ToolResult | undefined; turn: TurnView; keep?: string }) {
  const toolWords = useToolWords();
  return (
    <Switch>
      <Match when={props.block.type === "text" && props.block}>
        {(b) => (
          // The block text streams into is Markdown too, with the caret after its last block.
          <MessageMarkdown text={b().text} streaming={props.last} conversation={props.conversation} keep={props.keep} />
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
            <Switch fallback={<ToolStep callId={b().id} tool={b().name} input={b().input} result={props.resultOf(b().id)} conversation={props.conversation} />}>
              <Match when={running()}><RunningStep tool={b().name} name={toolWords(b().name)} since={b().startedAt ?? null} /></Match>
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

export { STEP_GLYPH, STEP_WORDS, stepState } from "./ToolStep";
