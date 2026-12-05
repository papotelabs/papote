// The tab's dialogs: New mockup (a name, a folder, a kind; the backend writes a starter the person
// or the agent then fills) and Rename or move. Each keeps what is typed in its state object, so a
// redraw keeps it; Escape cancels; a refusal keeps it open with the backend's reason.

import { el, send, setProp, type ElementNode } from "@papote/plugin/view";
import { KINDS, type Kind } from "../shared/format.ts";
import type { Words } from "./strings.ts";

/** At most this many folders in use are offered as chips under the Folder field. */
const MAX_FOLDER_CHIPS = 12;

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

function field<F extends { name: string; dir: string }>(form: F, key: "name" | "dir", label: string, on: FormActions, placeholder?: string): ElementNode<"ui-text-field"> {
  return el("ui-text-field", { label, value: form[key], ...(placeholder ? { placeholder } : {}) }, [], {
    input: ({ value }) => {
      form[key] = value;
    },
    submit: () => on.submit(),
  });
}

function folderField<F extends { name: string; dir: string }>(w: Words, form: F, folders: readonly string[], on: FormActions): ElementNode[] {
  const input = field(form, "dir", w.t("folder"), on, w.t("folderPlaceholder"));
  const chips = folders
    .filter((f) => f !== "")
    .slice(0, MAX_FOLDER_CHIPS)
    .map((folder) =>
      el("ui-chip", { icon: "folder", selected: form.dir === folder }, [folder], {
        press: () => {
          form.dir = folder;
          send(setProp(input, "value", folder));
        },
      }),
    );
  return chips.length === 0 ? [input] : [input, el("ui-row", { gap: 1, wrap: true }, chips)];
}

function tail(w: Words, error: string | null, confirm: string, on: FormActions): ElementNode[] {
  return [
    ...(error === null ? [] : [el("ui-text", { tone: "danger" }, [error])]),
    el("ui-row", { gap: 2, wrap: true }, [el("ui-button", { tone: "primary" }, [confirm], { press: () => on.submit() }), el("ui-button", {}, [w.t("cancel")], { press: () => on.cancel() })]),
  ];
}

export function newDialog(w: Words, form: NewForm, folders: readonly string[], on: FormActions & { kind: (kind: Kind) => unknown }): ElementNode {
  const options = KINDS.map((kind) => ({ value: kind, label: w.kind(kind), detail: w.kindDetail(kind) }));
  return el("ui-dialog", { open: true, title: w.t("newTitle") }, [
    el("ui-stack", { gap: 2 }, [
      field(form, "name", w.t("name"), on),
      ...folderField(w, form, folders, on),
      el("ui-radio-group", { label: w.t("kind"), value: form.kind, options }, [], { change: ({ value }) => on.kind(value as Kind) }),
      ...tail(w, form.error, w.t("create"), on),
    ]),
  ], { close: () => on.cancel() });
}

export function moveDialog(w: Words, form: MoveForm, folders: readonly string[], on: FormActions): ElementNode {
  return el("ui-dialog", { open: true, title: w.t("moveTitle", { name: form.original }) }, [
    el("ui-stack", { gap: 2 }, [field(form, "name", w.t("name"), on), ...folderField(w, form, folders, on), ...tail(w, form.error, w.t("save"), on)]),
  ], { close: () => on.cancel() });
}
