// The tags dialog of a conversation (Edit tags… in its ⋯ menu, its header's and its row's
// right-click menu): its tags as chips in one field (TagInput), the rename dialog's frame. Each tag
// is normalised as it is added (lower case, a space as `-`) and the field stops at 12; Save sends
// the whole list to `conversation.setTags`, whose refusal is said under the field (in place of
// its hint) as the server words it (state/conversationTags.ts). The list and header update from the server's patch.

import type { Conversation } from "@bindings/Conversation";
import { createEffect, createSignal, on } from "solid-js";
import { messageOf, setConversationTags } from "../../state/client";
import { TAGS_MAX, TAG_MAX_LENGTH, normaliseTags, submitConversationTags } from "../../state/conversationTags";
import { dmt } from "../../state/dockMenuStrings";
import { Button, Dialog } from "../lib";
import { TagInput } from "../lib/TagInput";

export function TagsDialog(props: {
  open: boolean;
  conversation: Pick<Conversation, "id" | "tags">;
  onClose: () => void;
}) {
  const [tags, setTags] = createSignal<string[]>([]);
  const [error, setError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  // Each opening starts from the tags it has now.
  createEffect(on(() => props.open, (open) => {
    if (!open) return;
    setTags([...props.conversation.tags]);
    setError(null);
  }));
  const save = async () => {
    if (saving()) return;
    setSaving(true);
    const outcome = await submitConversationTags(props.conversation.id, tags(), setConversationTags, messageOf);
    setSaving(false);
    if (outcome.kind === "done") props.onClose();
    else setError(outcome.error);
  };
  return (
    <Dialog open={props.open} title={dmt("tags.title")} size="small" data-dialog="conversation-tags" onClose={() => { if (!saving()) props.onClose(); }}>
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
          onChange={(next) => { setTags(normaliseTags(next)); setError(null); }}
        />
        <div class="flex items-center justify-end gap-2">
          <Button size="large" data-action="cancel-tags" onPress={() => { props.onClose(); }}>{dmt("tags.cancel")}</Button>
          <Button size="large" type="submit" tone="primary" disabled={saving()} data-action="confirm-tags">
            {saving() ? dmt("tags.saving") : dmt("tags.save")}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
