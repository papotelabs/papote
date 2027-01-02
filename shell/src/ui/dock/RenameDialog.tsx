// The rename dialog of a conversation (its ⋯ menu, its header's and its row's right-click menu):
// one field of at most 60 characters. A refusal of the server is said under it as it is
// (state/conversationRename.ts), as the workspace's Rename… does (ui/workspace/WorkspaceDialogs.tsx).
// The title as typed is a draft kept under the conversation (state/kept.ts): the dialog comes back
// with it (ConversationMenu.tsx opens it again), and it goes once renamed or cancelled.

import type { Conversation } from "@bindings/Conversation";
import { Show, createEffect, createSignal, on, onCleanup } from "solid-js";
import { messageOf, renameConversation } from "../../state/client";
import { TITLE_MAX, submitConversationRename } from "../../state/conversationRename";
import { keptRead, keptStore } from "../../state/kept";
import { Button, Dialog, DialogFooter, TextField } from "../lib";
import { FORM_ERROR } from "../look";

/** The title being typed in a conversation's rename dialog; null: none typed. */
export const renameDrafts = keptStore<string | null>(
  "dock.dialog.rename",
  null,
  (v) => (v === null ? null : keptRead.text(TITLE_MAX * 4)(v)),
  { scope: "conversation", draft: true },
);

export function RenameConversationDialog(props: { open: boolean; conversation: Conversation; onClose: () => void }) {
  const [text, setText] = createSignal("");
  const [error, setError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  /** The conversation the open dialog was opened for. */
  let openedFor: string | null = null;
  // Each opening starts from the title kept (only a dialog open when the page went away has one),
  // else the one it has now. Closing is a cancel, whoever closes it: the draft goes.
  createEffect(on(() => props.open, (open) => {
    if (!open) {
      if (openedFor !== null) renameDrafts.forget(openedFor);
      openedFor = null;
      return;
    }
    openedFor = props.conversation.id;
    setText(renameDrafts.get(openedFor) ?? props.conversation.title);
    setError(null);
  }));
  // Taken off while open (its menu or view gone, a route change): a cancel too. A page that goes
  // away runs no cleanup, so a dialog open then keeps its text for the next start.
  onCleanup(() => { if (openedFor !== null) renameDrafts.forget(openedFor); });
  /** Cancelled, or renamed: the draft goes. */
  const close = () => {
    renameDrafts.forget(props.conversation.id);
    props.onClose();
  };
  const save = async () => {
    if (saving()) return;
    setSaving(true);
    const outcome = await submitConversationRename(props.conversation.id, text(), renameConversation, messageOf);
    setSaving(false);
    if (outcome.kind === "done") close();
    else setError(outcome.error);
  };
  return (
    <Dialog open={props.open} title="Rename conversation" size="small" data-dialog="rename-conversation" onClose={() => { if (!saving()) close(); }}>
      <form class="flex flex-col gap-3" novalidate onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <TextField
          label="Title"
          value={text()}
          name="title"
          autoFocus
          required
          maxLength={TITLE_MAX}
          autocomplete="off"
          aria-invalid={error() !== null ? "true" : undefined}
          data-field="conversation-title"
          onInput={(value) => { setText(value); setError(null); renameDrafts.set(props.conversation.id, value); }}
        />
        <Show when={error()}>{(m) => <p class={FORM_ERROR} role="alert" data-form-error="">{m()}</p>}</Show>
        <DialogFooter>
          <Button data-action="cancel-rename" onPress={close}>Cancel</Button>
          <Button type="submit" tone="primary" disabled={saving()} data-action="confirm-rename">
            {saving() ? "Renaming…" : "Rename"}
          </Button>
        </DialogFooter>
      </form>
    </Dialog>
  );
}
