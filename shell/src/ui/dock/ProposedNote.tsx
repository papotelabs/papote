// The line above the composer of a conversation a plugin proposed (`conversation.propose`, from its
// view or its backend): "Proposed by <plugin> — review the task, then Send", while the task is still
// unsent. The task waits in `nextMessage`; it is put in the empty box once, when the conversation is
// first shown in this window, to read and edit. Nothing is sent by itself: the person presses Send.

import type { Conversation } from "@bindings/Conversation";
import { Show, createEffect, untrack } from "solid-js";
import { cvt } from "../../state/conversationStrings";
import { keptRead, keptStore } from "../../state/kept";
import { nameIn } from "../../state/pluginAdmin";
import { usePlugins } from "../../state/plugins";
import * as L from "./look";
import { proposedTask } from "./suggestion";

/** The conversations whose task was put in the box already, kept across reloads: emptied again, it stays empty. */
const filled = keptStore("dock.proposed.filled", false, keptRead.boolean, { scope: "conversation" });

export function ProposedNote(props: { conversation: Conversation; draft: string; onTake: (text: string) => void }) {
  const proposal = () => proposedTask(props.conversation);
  const plugins = usePlugins(() => (proposal() === null ? null : props.conversation.workspace));
  const name = () => {
    const p = proposal();
    return p === null ? "" : nameIn(plugins().data, p.plugin);
  };
  createEffect(() => {
    const p = proposal();
    const id = props.conversation.id;
    if (p === null || untrack(() => filled.get(id))) return;
    filled.set(id, true);
    if (props.draft.trim() === "") untrack(() => { props.onTake(p.task); });
  });
  return (
    <Show when={proposal()}>
      {(p) => (
        <p class={L.PROPOSED_NOTE} role="note" data-proposed-by={p().plugin}>
          {cvt("composer.proposed", { plugin: name() })}
        </p>
      )}
    </Show>
  );
}
