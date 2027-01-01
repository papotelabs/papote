// The workspace menu's dialogs (WorkspaceMenu.tsx): Rename… (its name only, the slug and address
// stay) and Delete… (its conversations move to "No workspace"; its folder stays on disk unless the
// person ticks moving it to the trash). Each
// says the server's refusal as it is, with Investigate; Delete names the conversations still
// running there. A name left empty is Rename's own check: said without Investigate, and the focus
// goes to the Name field. The calls and their words are in state/workspaceMenu.ts.

import type { Workspace } from "@bindings/Workspace";
import type { ConversationsSnapshot } from "@bindings/ConversationsSnapshot";
import { Show, createEffect, createSignal, on } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { deleteWorkspace, messageOf, readWorkspace, renameWorkspace, useTopic } from "../../state/client";
import { HOST_OS } from "../../state/unusable";
import { conversationName, deleteChecked, deleteFailure, submitRename, trashName, trashOffer } from "../../state/workspaceMenu";
import { cutName } from "../../state/textCut";
import { wt } from "../../state/workspaceStrings";
import { Button, Checkbox, Dialog, TextField } from "../lib";
import { FORM_ERROR } from "../look";
import { DIALOG_ACTIONS, DIALOG_NOTE } from "./look";
import { clearRenameDraft, keepRenameDraft, renameDraftOf } from "./renameDraft";

/** Renames the workspace; `menu` is the id of the menu it opens from, which its draft is kept for (renameDraft.ts); none keeps no draft. */
export function RenameWorkspaceDialog(props: { open: boolean; workspace: Workspace; menu?: string; onClose: () => void }) {
  const [text, setText] = createSignal("");
  const [error, setError] = createSignal<string | null>(null);
  /** The error is the server's answer, which Investigate can look into; not the dialog's own check of the name. */
  const [answered, setAnswered] = createSignal(false);
  const [saving, setSaving] = createSignal(false);
  let nameField: HTMLInputElement | undefined;
  // Each opening starts from the name typed and left, else the name it has now.
  createEffect(on(() => props.open, (open) => {
    if (!open) return;
    const kept = renameDraftOf(props.menu);
    setText(kept?.slug === props.workspace.slug ? kept.text : props.workspace.name);
    setError(null);
  }));
  /** Escape, the ✕ or Cancel: the draft goes. */
  const cancel = () => {
    clearRenameDraft(props.menu);
    props.onClose();
  };
  const save = async () => {
    if (saving()) return;
    setSaving(true);
    const outcome = await submitRename(props.workspace.slug, text(), renameWorkspace, messageOf);
    setSaving(false);
    if (outcome.kind === "done") {
      clearRenameDraft(props.menu);
      props.onClose();
      return;
    }
    setAnswered(outcome.kind === "failed");
    setError(outcome.error);
    // A name the dialog itself refused: the focus goes where it is typed.
    if (outcome.kind === "invalid") nameField?.focus();
  };
  return (
    <Dialog open={props.open} title={wt("rename.title")} size="small" data-dialog="rename-workspace" onClose={() => { if (!saving()) cancel(); }}>
      <form class="flex flex-col gap-3" novalidate onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <TextField
          label={wt("rename.label")}
          value={text()}
          name="name"
          autoFocus
          required
          autocomplete="off"
          aria-invalid={error() !== null ? "true" : undefined}
          aria-describedby="ws-rename-note"
          data-field="workspace-name"
          ref={(el: HTMLInputElement) => { nameField = el; }}
          onInput={(value) => { setText(value); setError(null); keepRenameDraft(props.menu, props.workspace.slug, value, props.workspace.name); }}
        />
        <p class={DIALOG_NOTE} id="ws-rename-note">{wt("rename.note", { slug: props.workspace.slug })}</p>
        <Show when={error()}>{(m) => <><p class={FORM_ERROR} role="alert" data-form-error="">{m()}</p><Show when={answered()}><InvestigateError surface="workspace" area="Workspace dialog" message={m()} /></Show></>}</Show>
        <div class={DIALOG_ACTIONS}>
          <Button size="large" disabled={saving()} data-action="cancel-rename" onPress={cancel}>{wt("cancel")}</Button>
          <Button size="large" type="submit" tone="primary" disabled={saving()} data-action="confirm-rename">
            {saving() ? wt("rename.saving") : wt("rename.save")}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

/** Asks before a workspace is deleted; Delete is not the first focus. `onDeleted` runs on success. */
export function DeleteWorkspaceDialog(props: { open: boolean; workspace: Workspace; onClose: () => void; onDeleted: () => void }) {
  const [refused, setRefused] = createSignal<unknown>(null);
  const [failed, setFailed] = createSignal(false);
  const [deleting, setDeleting] = createSignal(false);
  // Unticked at each opening: the folder goes to the trash only when asked, in this dialog.
  const [trashFolder, setTrashFolder] = createSignal(false);
  const offer = () => trashOffer(props.workspace, HOST_OS);
  const trashing = () => trashFolder() && offer() !== null;
  // The conversations' titles, read only once a refusal names some (Home already holds the topic).
  const conversations = useTopic<ConversationsSnapshot>(() => (failed() ? "conversations" : null));
  const failure = () => {
    if (!failed()) return null;
    const list = conversations().data?.conversations ?? {};
    return deleteFailure(refused(), (id) => conversationName(id, list), messageOf, HOST_OS);
  };
  createEffect(on(() => props.open, (open) => {
    if (!open) return;
    setFailed(false);
    setRefused(null);
    setTrashFolder(false);
  }));
  const confirm = async () => {
    if (deleting()) return;
    setDeleting(true);
    setFailed(false);
    try {
      await deleteChecked(props.workspace, trashing(), readWorkspace, deleteWorkspace);
      props.onDeleted();
    } catch (error) {
      setRefused(error);
      setFailed(true);
    } finally {
      setDeleting(false);
    }
  };
  return (
    <Dialog
      open={props.open}
      title={wt("delete.title", { name: cutName(props.workspace.name) })}
      size="small"
      data-dialog="delete-workspace"
      data-workspace={props.workspace.slug}
      onClose={() => { if (!deleting()) props.onClose(); }}
    >
      <p class="m-0 text-sm" data-delete-body={trashing() ? "trash" : "keep"}>
        {trashing() ? wt("delete.bodyTrash", { trash: trashName(HOST_OS) }) : wt("delete.body")}
      </p>
      <Show when={offer()}>
        {(o) => (
          <Checkbox
            label={o().label}
            detail={o().folder}
            class="[overflow-wrap:anywhere]"
            checked={trashFolder()}
            disabled={deleting()}
            data-field="delete-folder"
            onChange={(on) => { setTrashFolder(on); setFailed(false); }}
          />
        )}
      </Show>
      <Show when={failure()}>{(m) => <><p class={FORM_ERROR} role="alert" data-form-error="">{m()}</p><InvestigateError surface="workspace" area="Workspace dialog" message={m()} /></>}</Show>
      <div class={DIALOG_ACTIONS}>
        <Button size="large" autofocus disabled={deleting()} data-action="cancel-delete" onPress={() => { props.onClose(); }}>{wt("cancel")}</Button>
        <Button size="large" tone="danger" disabled={deleting()} data-action="confirm-delete" onPress={() => void confirm()}>
          {deleting() ? wt("delete.deleting") : wt("delete.confirm")}
        </Button>
      </div>
    </Dialog>
  );
}
