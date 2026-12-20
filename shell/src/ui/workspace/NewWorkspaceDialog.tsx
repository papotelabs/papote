// Home's New workspace dialog: a Name (required) and an optional Folder, an existing folder on
// this computer as a full path, typed or chosen with Browse… (Papote's own folder browser, as
// Settings › This workspace › Folder has: wiki, File selector). `workspace.create` derives the
// slug; its refusal (a bad folder) is said as it is, with Investigate. A name left empty is the
// dialog's own check: said without Investigate, and the focus goes to the Name field. On success
// the new workspace opens.

import { Show, createEffect, createSignal, on } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { createWorkspace, messageOf } from "../../state/client";
import { shellBrowser } from "../../state/fs";
import { navigate, workspaceHref } from "../../state/router";
import { HOST_OS } from "../../state/unusable";
import { folderPlaceholder } from "../../state/workspaceFolder";
import { submitCreate } from "../../state/workspaceMenu";
import { wt } from "../../state/workspaceStrings";
import { Button, Dialog, PathField, TextField } from "../lib";
import { FORM_ERROR } from "../look";
import { DIALOG_ACTIONS, DIALOG_NOTE } from "./look";

export function NewWorkspaceDialog(props: { open: boolean; onClose: () => void }) {
  const [name, setName] = createSignal("");
  const [folder, setFolder] = createSignal("");
  const [error, setError] = createSignal<string | null>(null);
  /** The error is the server's answer, which Investigate can look into; not the dialog's own check of a field. */
  const [answered, setAnswered] = createSignal(false);
  const [creating, setCreating] = createSignal(false);
  const browser = shellBrowser();
  let nameField: HTMLInputElement | undefined;
  // Each opening starts empty.
  createEffect(on(() => props.open, (open) => {
    if (!open) return;
    setName("");
    setFolder("");
    setError(null);
  }));
  const create = async () => {
    if (creating()) return;
    setCreating(true);
    const outcome = await submitCreate(name(), folder(), createWorkspace, messageOf);
    setCreating(false);
    if (outcome.kind !== "done") {
      setAnswered(outcome.kind === "failed");
      setError(outcome.error);
      // A name the dialog itself refused: the focus goes where it is typed.
      if (outcome.kind === "invalid") nameField?.focus();
      return;
    }
    props.onClose();
    navigate(workspaceHref(outcome.value.slug));
  };
  return (
    <Dialog open={props.open} title={wt("new.title")} data-dialog="new-workspace" onClose={() => { if (!creating()) props.onClose(); }}>
      <form class="flex flex-col gap-3" novalidate onSubmit={(e) => { e.preventDefault(); void create(); }}>
        <TextField
          label={wt("new.name")}
          value={name()}
          name="name"
          autofocus
          required
          autocomplete="off"
          aria-invalid={error() !== null ? "true" : undefined}
          data-field="workspace-name"
          ref={(el: HTMLInputElement) => { nameField = el; }}
          onInput={(value) => { setName(value); setError(null); }}
        />
        <PathField
          label={wt("new.folder")}
          mode="folder"
          browser={browser}
          verify={false}
          name="folder"
          data-field="workspace-folder"
          placeholder={folderPlaceholder(HOST_OS)}
          aria-describedby="ws-new-folder-hint"
          value={folder()}
          onInput={(text) => { setFolder(text); setError(null); }}
          onChange={(pick) => { if (pick.kind !== null) { setFolder(pick.path); setError(null); } }}
        />
        <p class={DIALOG_NOTE} id="ws-new-folder-hint">{wt("new.folderHint")}</p>
        <Show when={error()}>{(m) => <><p class={FORM_ERROR} role="alert" data-form-error="">{m()}</p><Show when={answered()}><InvestigateError surface="workspace" area="New workspace dialog" message={m()} /></Show></>}</Show>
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
