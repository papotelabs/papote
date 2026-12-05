// The rename dialog of a conversation (its ⋯ menu, its header's and its row's right-click menu):
// one field of at most 60 characters. A refusal of the server is said under it as it is
// (state/conversationRename.ts), as the workspace's Rename… does (ui/workspace/WorkspaceDialogs.tsx).

import type { Conversation } from "@bindings/Conversation";
import { Show, createEffect, createSignal, on } from "solid-js";
import { messageOf, renameConversation } from "../../state/client";
import { TITLE_MAX, submitConversationRename } from "../../state/conversationRename";
import { Button, Dialog, TextField } from "../lib";
import { FORM_ERROR } from "../look";

export function RenameConversationDialog(props: { open: boolean; conversation: Conversation; onClose: () => void }) {
  const [text, setText] = createSignal("");
  const [error, setError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  // Each opening starts from the title it has now.
  createEffect(on(() => props.open, (open) => {
    if (!open) return;
    setText(props.conversation.title);
    setError(null);
  }));
  const save = async () => {
    if (saving()) return;
    setSaving(true);
    const outcome = await submitConversationRename(props.conversation.id, text(), renameConversation, messageOf);
    setSaving(false);
    if (outcome.kind === "done") props.onClose();
    else setError(outcome.error);
  };
  return (
    <Dialog open={props.open} title="Rename conversation" size="small" data-dialog="rename-conversation" onClose={() => { if (!saving()) props.onClose(); }}>
      <form class="flex flex-col gap-3" novalidate onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <TextField
          label="Title"
          value={text()}
          name="title"
          autofocus
          required
          maxLength={TITLE_MAX}
          autocomplete="off"
          aria-invalid={error() !== null ? "true" : undefined}
          data-field="conversation-title"
          onInput={(value) => { setText(value); setError(null); }}
        />
        <Show when={error()}>{(m) => <p class={FORM_ERROR} role="alert" data-form-error="">{m()}</p>}</Show>
        <div class="flex items-center justify-end gap-2">
          <Button size="large" data-action="cancel-rename" onPress={() => { props.onClose(); }}>Cancel</Button>
          <Button size="large" type="submit" tone="primary" disabled={saving()} data-action="confirm-rename">
            {saving() ? "Renaming…" : "Rename"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
