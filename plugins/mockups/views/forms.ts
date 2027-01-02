// The tab's dialogs: New mockup (a name, a folder, a kind; the backend writes a starter the person
// or the agent then fills) and Rename or move. Each keeps what is typed in its state object, so a
// redraw keeps it; Escape cancels. A name that will not do (empty, too long, taken in its folder) is
// said under its field, as what to do, and goes once the field is edited; a refusal of the backend
// after a valid submit is the dialog's `error`, with the backend's words as its `cause`; the dialog
// stays open with what was typed, and is `busy` while the write runs.

import { el, type ElementNode } from "@papote/plugin/view";
import { KINDS, type Kind } from "../shared/format.ts";
import type { Words } from "./strings.ts";

/** What a dialog shows besides its fields: the name's error, the last refusal, and whether a write runs. */
interface FormStatus {
  nameError: string | null;
  failure: { text: string; cause: string } | null;
  busy: boolean;
}

export interface NewForm extends FormStatus {
  name: string;
  dir: string;
  kind: Kind;
}

export interface MoveForm extends FormStatus {
  id: string;
  original: string;
  name: string;
  dir: string;
}

const fresh = (): FormStatus => ({ nameError: null, failure: null, busy: false });

export function newForm(dir: string): NewForm {
  return { ...fresh(), name: "", dir, kind: "ui" };
}

export function moveForm(m: { id: string; name: string; dir: string }): MoveForm {
  return { ...fresh(), id: m.id, original: m.name, name: m.name, dir: m.dir };
}

interface FormActions {
  submit: () => unknown;
  cancel: () => unknown;
  /** Draws again: the name's error went with an edit. */
  redraw: () => unknown;
  /** A field's text changed: the dialog is kept as a draft (views/kept.ts). */
  typed?: () => unknown;
}

/** The Name field, with its error; an edit drops the error. */
function nameField(w: Words, form: NewForm | MoveForm, on: FormActions): ElementNode<"ui-text-field"> {
  return el("ui-text-field", { label: w.t("name"), value: form.name, ...(form.nameError === null ? {} : { error: form.nameError }) }, [], {
    input: ({ value }) => {
      form.name = value;
      on.typed?.();
      if (form.nameError === null) return;
      form.nameError = null;
      on.redraw();
    },
    submit: () => on.submit(),
  });
}

/** The Folder field: free text, with the folders in use offered as options that narrow as one types. */
function folderField(w: Words, form: NewForm | MoveForm, folders: readonly string[], on: FormActions): ElementNode<"ui-combobox"> {
  return el(
    "ui-combobox",
    { label: w.t("folder"), value: form.dir, hint: w.t("folderHint"), options: folders.filter((f) => f !== "").map((value) => ({ value, icon: "folder" })) },
    [],
    {
      input: ({ value }) => {
        form.dir = value;
        on.typed?.();
      },
      submit: () => on.submit(),
    },
  );
}

/** A form dialog: the fields, the refusal of the last try, and the buttons the library draws. */
function formDialog(w: Words, form: FormStatus, title: string, submitLabel: string, fields: ElementNode[], on: FormActions): ElementNode {
  const failure = form.failure ? { error: form.failure.text, cause: form.failure.cause } : {};
  return el(
    "ui-form-dialog",
    { open: true, title, submitLabel, cancelLabel: w.t("cancel"), busy: form.busy, ...failure },
    [el("ui-stack", { gap: 2 }, fields)],
    { submit: () => on.submit(), close: () => on.cancel() },
  );
}

export function newDialog(w: Words, form: NewForm, folders: readonly string[], on: FormActions & { kind: (kind: Kind) => unknown }): ElementNode {
  const options = KINDS.map((kind) => ({ value: kind, label: w.kind(kind), detail: w.kindDetail(kind) }));
  return formDialog(w, form, w.t("newTitle"), w.t("create"), [
    nameField(w, form, on),
    folderField(w, form, folders, on),
    el("ui-radio-group", { label: w.t("kind"), value: form.kind, options }, [], { change: ({ value }) => on.kind(value as Kind) }),
  ], on);
}

export function moveDialog(w: Words, form: MoveForm, folders: readonly string[], on: FormActions): ElementNode {
  return formDialog(w, form, w.t("moveTitle", { name: form.original }), w.t("save"), [nameField(w, form, on), folderField(w, form, folders, on)], on);
}
