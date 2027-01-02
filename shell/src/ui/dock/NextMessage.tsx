// The next message the provider suggested (Claude Code's `prompt_suggestion`, saved on the
// conversation as `nextMessage` when a turn ends well): a chip above the composer's box while it is
// the person's turn and the box is empty. Pressing it puts the text in the box, to edit or send;
// it never sends by itself. × hides it until the next suggestion; the server drops it on send.

import type { Conversation } from "@bindings/Conversation";
import { Show } from "solid-js";
import { keptRead, keptStore } from "../../state/kept";
import { Chip, IconButton } from "../lib";
import * as L from "./look";
import { offeredSuggestion } from "./suggestion";

/** The suggestion hidden per conversation, by its text, kept across reloads: a new one shows again. */
const hidden = keptStore<string | null>("dock.next.hidden", null, (v) => (v === null ? null : keptRead.text(20_000)(v)), { scope: "conversation" });

export function NextMessage(props: { conversation: Conversation; draft: string; onTake: (text: string) => void }) {
  const offered = () => offeredSuggestion(props.conversation, props.draft, hidden.get(props.conversation.id) ?? undefined);
  return (
    <Show when={offered()}>
      {(text) => (
        <div class={L.NEXT_MESSAGE} data-next-message>
          <span class={L.NEXT_MESSAGE_LEAD} aria-hidden="true">Next</span>
          <Chip
            icon="message-square"
            label={text()}
            title={text()}
            aria-label={`Use the suggested message: ${text()}`}
            class="min-inline-0"
            data-action="take-next-message"
            onPress={() => { props.onTake(text()); }}
          />
          <IconButton
            icon="x"
            size="small"
            label="Hide the suggestion"
            data-action="hide-next-message"
            onPress={() => { hidden.set(props.conversation.id, text()); }}
          />
        </div>
      )}
    </Show>
  );
}
