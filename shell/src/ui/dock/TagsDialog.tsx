// The tags dialog of a conversation (Edit tags… in its ⋯ menu, its header's and its row's
// right-click menu): its tags as chips in one field (TagInput), the rename dialog's frame. Each tag
// is normalised as it is added (lower case, a space as `-`) and the field stops at 12; Save sends
// the whole list to `conversation.setTags`, whose refusal is said under the field (in place of
// its hint) as the server words it (state/conversationTags.ts). The list and header update from the server's patch.
// The tags as edited are kept under the conversation until saved or cancelled (ConversationMenu.tsx opens it again).

import type { Conversation } from "@bindings/Conversation";
import { createEffect, createSignal, on, onCleanup } from "solid-js";
import { messageOf, setConversationTags } from "../../state/client";
import { TAGS_MAX, TAG_MAX_LENGTH, normaliseTags, submitConversationTags } from "../../state/conversationTags";
import { dmt } from "../../state/dockMenuStrings";
import { keptStore } from "../../state/kept";
import { Button, Dialog, DialogFooter } from "../lib";
import { TagInput } from "../lib/TagInput";

/** The tags being edited in a conversation's tags dialog, unsaved; null: none changed. */
export const tagsDrafts = keptStore<string[] | null>(
  "dock.dialog.tags",
  null,
  (v) => (v === null ? null : Array.isArray(v) && v.length <= TAGS_MAX && v.every((t) => typeof t === "string" && t.length <= TAG_MAX_LENGTH) ? (v as string[]) : undefined),
  { scope: "conversation" },
);

export function TagsDialog(props: {
  open: boolean;
  conversation: Pick<Conversation, "id" | "tags">;
  onClose: () => void;
}) {
  const [tags, setTags] = createSignal<string[]>([]);
  const [error, setError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  /** The conversation the open dialog was opened for. */
  let openedFor: string | null = null;
  // Each opening starts from the tags kept (only a dialog open when the page went away has them),
  // else the tags it has now. Closing is a cancel, whoever closes it: the draft goes.
  createEffect(on(() => props.open, (open) => {
    if (!open) {
      if (openedFor !== null) tagsDrafts.forget(openedFor);
      openedFor = null;
      return;
    }
    openedFor = props.conversation.id;
    setTags([...(tagsDrafts.get(openedFor) ?? props.conversation.tags)]);
    setError(null);
  }));
  // Taken off while open (its menu or view gone, a route change): a cancel too. A page that goes
  // away runs no cleanup, so a dialog open then keeps its tags for the next start.
  onCleanup(() => { if (openedFor !== null) tagsDrafts.forget(openedFor); });
  /** Cancelled, or saved: the draft goes. */
  const close = () => {
    tagsDrafts.forget(props.conversation.id);
    props.onClose();
  };
  const save = async () => {
    if (saving()) return;
    setSaving(true);
    const outcome = await submitConversationTags(props.conversation.id, tags(), setConversationTags, messageOf);
    setSaving(false);
    if (outcome.kind === "done") close();
    else setError(outcome.error);
  };
  return (
    <Dialog open={props.open} title={dmt("tags.title")} size="small" data-dialog="conversation-tags" onClose={() => { if (!saving()) close(); }}>
      <form class="flex flex-col gap-3" novalidate onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <TagInput
          label={dmt("tags.label")}
          value={tags()}
          maxTags={TAGS_MAX}
          maxLength={TAG_MAX_LENGTH}
          removeLabel={dmt("tags.removeOne")}
          hint={dmt("tags.hint", { max: TAGS_MAX, length: TAG_MAX_LENGTH })}
          error={error() ?? undefined}
          disabled={saving()}
          data-field="conversation-tags"
          onChange={(next) => { const t = normaliseTags(next); setTags(t); setError(null); tagsDrafts.set(props.conversation.id, t); }}
        />
        <DialogFooter>
          <Button data-action="cancel-tags" onPress={close}>{dmt("tags.cancel")}</Button>
          <Button type="submit" tone="primary" disabled={saving()} data-action="confirm-tags">
            {saving() ? dmt("tags.saving") : dmt("tags.save")}
          </Button>
        </DialogFooter>
      </form>
    </Dialog>
  );
}
