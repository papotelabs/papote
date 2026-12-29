// The New workspace dialog (Home, and the top bar's workspace switcher): a Name (required) and an
// optional Folder, an existing folder on this computer as a full path, typed or chosen with Browse…
// (Papote's own folder browser, as Settings › This workspace › Folder has: wiki, File selector),
// which opens at the folder last chosen, else the home folder: pressed before the settings that say
// where that is are read, it waits for them in its loading state. A name left empty is the
// dialog's own check: said under the Name field, which takes the focus, without Investigate.
// `workspace.create` derives the slug. Its refusal of one field (`data.field`, name or folder) is
// the person's input too: said under that field (the folder's through PathField's `error`), which
// is marked invalid and takes the focus, without Investigate. A refusal that names no field is
// said as it is at the bottom, with Investigate. On success the new workspace opens.

import type { WorkspaceCreateField } from "@bindings/WorkspaceCreateField";
import { Show, createEffect, createSignal, createUniqueId, on } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { createWorkspace, messageOf } from "../../state/client";
import { pickerStarts, pickerStartsPending, rememberPickedFolder, shellBrowser } from "../../state/fs";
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
  /** What is wrong with the Name (the dialog's own check, or the server's), said under it. */
  const [nameError, setNameError] = createSignal<string | null>(null);
  /** The server's refusal of the Folder, said under it. */
  const [folderError, setFolderError] = createSignal<string | null>(null);
  /** The server's refusal of no field in particular, which Investigate can look into. */
  const [error, setError] = createSignal<string | null>(null);
  const [creating, setCreating] = createSignal(false);
  const browser = shellBrowser();
  const id = createUniqueId();
  const nameErrorId = `ws-new-name-error-${id}`;
  const folderHintId = `ws-new-folder-hint-${id}`;
  let nameField: HTMLInputElement | undefined;
  let folderField: HTMLInputElement | undefined;
  const clearErrors = () => { setNameError(null); setFolderError(null); setError(null); };
  // Each opening starts empty; the settings say where the home folder is, for Browse….
  createEffect(on(() => props.open, (open) => {
    if (!open) return;
    startGeneral();
    setName("");
    setFolder("");
    clearErrors();
  }));
  /** Says `message` under `field`, which takes the focus to be corrected. */
  const fieldRefused = (field: WorkspaceCreateField, message: string) => {
    clearErrors();
    if (field === "name") setNameError(message);
    else setFolderError(message);
    (field === "name" ? nameField : folderField)?.focus();
  };
  const create = async () => {
    if (creating()) return;
    setCreating(true);
    const outcome = await submitCreate(name(), folder(), createWorkspace, messageOf);
    setCreating(false);
    // A name the dialog itself refused: said at the field, and the focus goes where it is typed.
    if (outcome.kind === "invalid") fieldRefused("name", outcome.error);
    else if (outcome.kind === "refused") fieldRefused(outcome.field, outcome.error);
    else if (outcome.kind === "failed") {
      clearErrors();
      setError(outcome.error);
    } else {
      props.onClose();
      navigate(workspaceHref(outcome.value.slug));
    }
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
          startPending={pickerStartsPending()}
          verify={false}
          name="folder"
          data-field="workspace-folder"
          placeholder={wt("new.folderPlaceholder")}
          aria-describedby={folderHintId}
          error={folderError()}
          ref={(el: HTMLInputElement) => { folderField = el; }}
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
