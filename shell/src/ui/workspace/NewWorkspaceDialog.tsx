// The New workspace dialog (Home, and the top bar's workspace switcher): a Name (required) and an
// optional Folder, an existing folder on this computer as a full path, typed or chosen with Browse…
// (Papote's own folder browser, as Settings › This workspace › Folder has: wiki, File selector),
// which opens at the folder last chosen, else the home folder. A name left empty is the dialog's
// own check: said under the Name field, which takes the focus, without Investigate.
// `workspace.create` derives the slug; its refusal is said as it is at the bottom, with
// Investigate: its code does not say which field it is about, so neither field is marked. On
// success the new workspace opens.

import { Show, createEffect, createSignal, createUniqueId, on } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { createWorkspace, messageOf } from "../../state/client";
import { pickerStarts, rememberPickedFolder, shellBrowser } from "../../state/fs";
import { startGeneral } from "../../state/generalSettings";
import { navigate, workspaceHref } from "../../state/router";
import { submitCreate } from "../../state/workspaceMenu";
import { wt } from "../../state/workspaceStrings";
import { Button, Dialog, PathField, TextField } from "../lib";
import { FieldNote } from "../lib/FieldNote";
import { FORM_ERROR } from "../look";
import { DIALOG_ACTIONS, DIALOG_NOTE } from "./look";

export function NewWorkspaceDialog(props: { open: boolean; onClose: () => void }) {
  const [name, setName] = createSignal("");
  const [folder, setFolder] = createSignal("");
  /** The dialog's own check of the Name field, said under it. */
  const [nameError, setNameError] = createSignal<string | null>(null);
  /** The server's refusal, which Investigate can look into. */
  const [error, setError] = createSignal<string | null>(null);
  const [creating, setCreating] = createSignal(false);
  const browser = shellBrowser();
  const id = createUniqueId();
  const nameErrorId = `ws-new-name-error-${id}`;
  const folderHintId = `ws-new-folder-hint-${id}`;
  let nameField: HTMLInputElement | undefined;
  const clearErrors = () => { setNameError(null); setError(null); };
  // Each opening starts empty; the settings say where the home folder is, for Browse….
  createEffect(on(() => props.open, (open) => {
    if (!open) return;
    startGeneral();
    setName("");
    setFolder("");
    clearErrors();
  }));
  const create = async () => {
    if (creating()) return;
    setCreating(true);
    const outcome = await submitCreate(name(), folder(), createWorkspace, messageOf);
    setCreating(false);
    if (outcome.kind === "invalid") {
      // A name the dialog itself refused: said at the field, and the focus goes where it is typed.
      setError(null);
      setNameError(outcome.error);
      nameField?.focus();
      return;
    }
    if (outcome.kind === "failed") {
      setNameError(null);
      setError(outcome.error);
      return;
    }
    props.onClose();
    navigate(workspaceHref(outcome.value.slug));
  };
  return (
    <Dialog open={props.open} title={wt("new.title")} data-dialog="new-workspace" onClose={() => { if (!creating()) props.onClose(); }}>
      <form class="flex flex-col gap-3" novalidate onSubmit={(e) => { e.preventDefault(); void create(); }}>
        <div class="flex flex-col gap-1">
          <TextField
            label={wt("new.name")}
            value={name()}
            name="name"
            placeholder={wt("new.namePlaceholder")}
            autofocus
            required
            autocomplete="off"
            aria-invalid={nameError() !== null ? "true" : undefined}
            aria-describedby={nameError() !== null ? nameErrorId : undefined}
            data-field="workspace-name"
            ref={(el: HTMLInputElement) => { nameField = el; }}
            onInput={(value) => { setName(value); clearErrors(); }}
          />
          <FieldNote id={nameErrorId} error={nameError() ?? undefined} />
        </div>
        <PathField
          label={wt("new.folder")}
          // The placeholder is a hint, in the words' font: in the path's own it reads as a value.
          class="[&_.ui-text-field::placeholder]:font-sans"
          mode="folder"
          browser={browser}
          start={pickerStarts()}
          verify={false}
          name="folder"
          data-field="workspace-folder"
          placeholder={wt("new.folderPlaceholder")}
          aria-describedby={folderHintId}
          value={folder()}
          onInput={(text) => { setFolder(text); clearErrors(); }}
          onChange={(pick) => {
            if (pick.kind === null) return;
            setFolder(pick.path);
            clearErrors();
            rememberPickedFolder(pick.path);
          }}
        />
        <p class={DIALOG_NOTE} id={folderHintId}>{wt("new.folderHint")}</p>
        <Show when={error()}>{(m) => <><p class={FORM_ERROR} role="alert" data-form-error="">{m()}</p><InvestigateError surface="workspace" area="New workspace dialog" message={m()} /></>}</Show>
        <div class={DIALOG_ACTIONS}>
          <Button size="large" disabled={creating()} data-action="cancel-new-workspace" onPress={() => { props.onClose(); }}>{wt("cancel")}</Button>
          <Button size="large" type="submit" tone="primary" disabled={creating()} data-action="create-workspace">
            {creating() ? wt("new.creating") : wt("new.create")}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
