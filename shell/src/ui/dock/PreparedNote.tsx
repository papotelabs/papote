// The note above a prepared conversation's composer (wiki: Prepared conversations, step 4): each
// setup field the preset named and the workspace lacked, with the value the conversation got
// instead, read live from the conversation. It stays until the person sends or dismisses it.

import type { Conversation } from "@bindings/Conversation";
import { For, Show } from "solid-js";
import type { SetupField } from "@bindings/SetupField";
import { agentsOf, choices } from "../../state/choices";
import { dropNote, noteOf } from "../../state/preparedNotes";
import { prt } from "../../state/preparedStrings";
import { IconButton } from "../lib";
import * as L from "./look";

type ProviderOption = NonNullable<typeof choices.options>["providers"][number];

/** The display name of what the conversation got for `field`, when the options list it. */
function displayLabel(field: SetupField, c: Conversation, provider: ProviderOption | undefined): string | undefined {
  if (field === "agent") return agentsOf(c.workspace)?.find((a) => a.name === c.agent)?.label;
  if (field === "provider") return provider?.label;
  return provider?.models.find((m) => m.id === c.model)?.label;
}

export function PreparedNote(props: { conversation: Conversation }) {
  const note = () => noteOf(props.conversation.id);
  /** What the conversation got instead, by its display name when the options list it. */
  const used = (field: SetupField): string => {
    const c = props.conversation;
    const provider = choices.options?.providers.find((p) => p.id === c.provider);
    return displayLabel(field, c, provider) ?? c[field];
  };
  return (
    <Show when={note().length > 0}>
      <div class={L.PREPARED_NOTE} role="note" aria-label={prt("note.label")} data-prepared-note>
        <ul class={L.PREPARED_NOTE_LINES}>
          <For each={note()}>
            {(r) => <li>{prt(`note.${r.field}`, { wanted: r.value, used: used(r.field) })}</li>}
          </For>
        </ul>
        <IconButton
          icon="x"
          size="small"
          label={prt("note.dismiss")}
          data-action="dismiss-prepared-note"
          onPress={() => { dropNote(props.conversation.id); }}
        />
      </div>
    </Show>
  );
}
