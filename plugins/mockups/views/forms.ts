// The tab's dialogs: New mockup (a name, a folder, a kind; the backend writes a starter the person
// or the agent then fills) and Rename or move. Each keeps what is typed in its state object, so a
// redraw keeps it; Escape cancels; a refusal keeps it open with the backend's reason.

import { el, type ElementNode } from "@papote/plugin/view";
import { KINDS, type Kind } from "../shared/format.ts";
import type { Words } from "./strings.ts";

export interface NewForm {
  name: string;
  dir: string;
  kind: Kind;
  error: string | null;
}

export interface MoveForm {
  id: string;
  original: string;
  name: string;
  dir: string;
  error: string | null;
}

interface FormActions {
  submit: () => unknown;
  cancel: () => unknown;
}

function field<F extends { name: string; dir: string }>(form: F, key: "name", label: string, on: FormActions): ElementNode<"ui-text-field"> {
  return el("ui-text-field", { label, value: form[key] }, [], {
    input: ({ value }) => {
      form[key] = value;
    },
    submit: () => on.submit(),
  });
}

/** The Folder field: free text, with the folders in use offered as options that narrow as one types. */
function folderField<F extends { name: string; dir: string }>(w: Words, form: F, folders: readonly string[], on: FormActions): ElementNode<"ui-combobox"> {
  return el(
    "ui-combobox",
    {
      label: w.t("folder"),
      value: form.dir,
      hint: w.t("folderPlaceholder"),
      options: folders.filter((f) => f !== "").map((value) => ({ value, icon: "folder" })),
    },
    [],
    {
      input: ({ value }) => {
        form.dir = value;
      },
      submit: () => on.submit(),
    },
  );
}

/** A form dialog: the fields, the error line, and the submit and cancel buttons the library draws. */
function formDialog(w: Words, title: string, form: { error: string | null }, submitLabel: string, fields: ElementNode[], on: FormActions): ElementNode {
  return el(
    "ui-form-dialog",
    { open: true, title, submitLabel, cancelLabel: w.t("cancel"), ...(form.error === null ? {} : { error: form.error }) },
    [el("ui-stack", { gap: 2 }, fields)],
    { submit: () => on.submit(), close: () => on.cancel() },
  );
}

export function newDialog(w: Words, form: NewForm, folders: readonly string[], on: FormActions & { kind: (kind: Kind) => unknown }): ElementNode {
  const options = KINDS.map((kind) => ({ value: kind, label: w.kind(kind), detail: w.kindDetail(kind) }));
  return formDialog(w, w.t("newTitle"), form, w.t("create"), [
    field(form, "name", w.t("name"), on),
    folderField(w, form, folders, on),
    el("ui-radio-group", { label: w.t("kind"), value: form.kind, options }, [], { change: ({ value }) => on.kind(value as Kind) }),
  ], on);
}

export function moveDialog(w: Words, form: MoveForm, folders: readonly string[], on: FormActions): ElementNode {
  return formDialog(w, w.t("moveTitle", { name: form.original }), form, w.t("save"), [field(form, "name", w.t("name"), on), folderField(w, form, folders, on)], on);
}
