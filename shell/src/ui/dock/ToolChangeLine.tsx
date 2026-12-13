// A change of the conversation's tools, as a quiet line between the messages (wiki: Conversations
// and agents › Tools of a conversation): "You added `papote.read_conversation` · 14:03",
// "Assistant added `x`: reason · 14:03". Pressing a line with more to say shows it.

import type { ToolChange } from "@bindings/ToolChange";
import { For, Show } from "solid-js";
import { changeDetails, changeLine } from "../../state/conversationTools";

const LINE = "self-center max-inline-full text-center text-xs text-muted";

export function ToolChangeLine(props: { change: ToolChange; agentName: (agent: string) => string }) {
  const l = () => changeLine(props.change, props.agentName);
  const details = () => changeDetails(props.change);
  const words = () => (
    <>
      {l().who} {l().verb} <code class="font-mono">{l().tool}</code>
      <Show when={l().reason}>{(r) => <>: <em class="whitespace-pre-wrap">{r()}</em></>}</Show>
      {" · "}{l().time}
    </>
  );
  return (
    <div class={LINE} data-tool-change={props.change.action} data-tool-change-tool={props.change.tool}>
      <Show when={details().length > 0} fallback={<span>{words()}</span>}>
        <details>
          <summary class="cursor-pointer">{words()}</summary>
          <For each={details()}>{(d) => <p class="m-0 mbs-1">{d}</p>}</For>
        </details>
      </Show>
    </div>
  );
}
