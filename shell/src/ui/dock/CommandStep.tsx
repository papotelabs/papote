// A command the agent ran with `papote.run_trimmed`, in place of the plain tool step: the command
// line as it ran, its real exit code, whether the model got its output compacted (the result's
// first line, as a tooltip), and Full output, which opens the saved output (OutputViewer). A
// non-zero exit is not a failure of the call; a call that did not run (not granted, a timeout) is.
// A right-click on it offers Copy command, Copy output | Show output (dockMenuDecls.ts). A call
// that did not run offers Investigate. Explain's "?" ends the line.

import type { CommandMeta } from "@bindings/CommandMeta";
import { Show, createSignal } from "solid-js";
import { COMPACTION_WORDS, commandLine, compactionOf, exitOf, type ToolResult } from "../../state/command";
import { CMD_LINE, CMD_STEP, COMPACT_CHIP, EXIT_CHIP } from "./commandLook";
import { OutputViewer } from "./OutputViewer";
import { Button } from "../lib";
import { commandMenu } from "./dockMenuDecls";
import { InvestigateButton } from "../InvestigateButton";
import { EXPLAIN_IN_LINE, ExplainButton, type ExplainControl } from "../ExplainButton";
import { toolCallContext } from "../../state/investigate";

export function CommandStep(props: {
  conversation: string;
  name: string;
  tool: string;
  input: unknown;
  result: ToolResult;
  command: CommandMeta;
  /** Its Explain, whose "?" ends the line (the caller draws the block under it). */
  explain?: ExplainControl;
}) {
  const [open, setOpen] = createSignal(false);
  const line = () => commandLine(props.command.argv);
  const exit = () => exitOf(props.command.exitCode);
  const compaction = () => compactionOf(props.result.content);
  let button: HTMLButtonElement | undefined;
  // The viewer is dropped when closed: focus goes back to the button that opened it.
  const close = () => {
    setOpen(false);
    button?.focus();
  };
  return (
    <div
      ref={(el) => {
        commandMenu(el, () => ({ conversation: props.conversation, output: props.command.output, argv: props.command.argv, open: open() }), () => {
          if (open()) close();
          else setOpen(true);
        });
      }}
      class={CMD_STEP}
      data-tool={props.name} data-command={props.command.output} data-exit={props.command.exitCode ?? "none"}>
      <span class={props.result.isError ? "text-bad-text" : "text-ok-text"} aria-hidden="true">{props.result.isError ? "✕" : "✓"}</span>
      <span class="sr-only">{props.result.isError ? "Command failed to run:" : "Command ran:"}</span>
      <code class={CMD_LINE} title={line()}>$ {line()}</code>
      <span class={EXIT_CHIP[exit().tone]} data-exit-chip="">{exit().text}</span>
      <Show when={COMPACTION_WORDS[compaction().kind]}>
        {(w) => <span class={COMPACT_CHIP} title={compaction().detail} data-compaction={compaction().kind}>{w()}</span>}
      </Show>
      <Button ref={button} emphasis="low" tone="primary" data-action="open-output" onPress={() => setOpen(true)}>
        Full output
      </Button>
      <Show when={props.result.isError}>
        <InvestigateButton context={() => toolCallContext("command", props.conversation, props.tool, props.input, props.result)} />
      </Show>
      <Show when={props.explain}>{(e) => <ExplainButton control={e()} class={EXPLAIN_IN_LINE} />}</Show>
      <Show when={open()}>
        <OutputViewer
          conversation={props.conversation}
          output={props.command.output}
          argv={props.command.argv}
          onClose={close}
        />
      </Show>
    </div>
  );
}
