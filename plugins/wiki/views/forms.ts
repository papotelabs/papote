// The tab's forms (wiki: Wiki plugin › The tab), each a `ui-form-dialog`: New page (name, folder,
// description), a page's Settings (the same fields) and Add source (a type, then its fields). Each
// keeps what is typed in its state object, so a redraw keeps it; Escape cancels. A value that will
// not do is said under its field, as what to do, and goes once the field is edited; a refusal of
// the backend after a valid submit is the dialog's `error`, with the backend's words as its `cause`;
// the dialog stays open with what was typed, and is `busy` while the write runs.

import { el, type ElementNode } from "@papote/plugin/view";
import type { Source } from "../shared/types.ts";
import type { Words } from "./strings.ts";

/** What a dialog shows besides its fields: each field's error, the last refusal, and whether a write runs. */
export interface FormStatus {
  errors: Record<string, string>;
  failure: { text: string; cause: string } | null;
  busy: boolean;
}

export interface PageForm extends FormStatus {
  name: string;
  dir: string;
  description: string;
}

export interface SettingsForm extends PageForm {
  id: string;
  /** The page's name when the dialog opened: a rename says what its links become. */
  original: string;
}

export interface SourceForm extends FormStatus {
  kind: "file" | "url" | "text";
  path: string;
  url: string;
  title: string;
  text: string;
}

const fresh = (): FormStatus => ({ errors: {}, failure: null, busy: false });

export function pageForm(dir: string): PageForm {
  return { ...fresh(), name: "", dir, description: "" };
}

export function settingsForm(doc: { id: string; name: string; description: string; dir: string }): SettingsForm {
  return { ...fresh(), id: doc.id, original: doc.name, name: doc.name, description: doc.description, dir: doc.dir };
}

/** The source a filled form adds. */
export function sourceOf(form: SourceForm): Source {
  if (form.kind === "file") return { kind: "file", path: form.path.trim() };
  if (form.kind === "url") return { kind: "url", url: form.url.trim(), title: form.title };
  return { kind: "text", text: form.text };
}

export function emptySource(): SourceForm {
  return { ...fresh(), kind: "file", path: "", url: "", title: "", text: "" };
}

/** The field of a source form that must not be empty, and what to do when it is; null when it is filled. */
export function sourceProblem(w: Words, form: SourceForm): { field: "path" | "url" | "text"; error: string } | null {
  if (form.kind === "file") return form.path.trim() === "" ? { field: "path", error: w.t("pathRequired") } : null;
  if (form.kind === "url") return form.url.trim() === "" ? { field: "url", error: w.t("urlRequired") } : null;
  return form.text.trim() === "" ? { field: "text", error: w.t("textRequired") } : null;
}

export interface FormActions {
  submit: () => unknown;
  cancel: () => unknown;
  /** Draws again: a field's error went with an edit. */
  redraw: () => unknown;
  /** A field's text changed: the dialog is kept as a draft (views/kept.ts). */
  typed?: () => unknown;
}

/** What a field bound to `form[key]` does: what is typed is kept there, its error goes, Enter submits. */
function bound<F extends FormStatus>(form: F, key: keyof F & string, on: FormActions) {
  return {
    input: ({ value }: { value: string }) => {
      (form as Record<string, unknown>)[key] = value;
      on.typed?.();
      if (form.errors[key] === undefined) return;
      delete form.errors[key];
      on.redraw();
    },
    submit: () => on.submit(),
  };
}

/** The current text of `form[key]`, for a field's value. */
function valueOf<F extends object>(form: F, key: keyof F & string): string {
  const value = form[key];
  return typeof value === "string" ? value : "";
}

/** A field's `hint` and `error`, when it has them. */
function notes(form: FormStatus, key: string, hint?: string): { hint?: string; error?: string } {
  const error = form.errors[key];
  return { ...(hint ? { hint } : {}), ...(error === undefined ? {} : { error }) };
}

function field<F extends FormStatus>(form: F, key: keyof F & string, label: string, on: FormActions, extra: { placeholder?: string; hint?: string } = {}): ElementNode<"ui-text-field"> {
  return el("ui-text-field", { label, value: valueOf(form, key), ...(extra.placeholder ? { placeholder: extra.placeholder } : {}), ...notes(form, key, extra.hint) }, [], bound(form, key, on));
}

function area<F extends FormStatus>(form: F, key: keyof F & string, label: string, on: FormActions): ElementNode<"ui-text-area"> {
  return el("ui-text-area", { label, value: valueOf(form, key), rows: 3, ...notes(form, key) }, [], bound(form, key, on));
}

/** The Folder field: free text, with the folders in use offered as options that narrow as one types. */
function folderField(w: Words, form: PageForm, folders: readonly string[], on: FormActions): ElementNode<"ui-combobox"> {
  return el("ui-combobox", { label: w.t("folder"), value: form.dir, options: folders.map((value) => ({ value, icon: "folder" })), ...notes(form, "dir", w.t("folderHint")) }, [], bound(form, "dir", on));
}

/** A form dialog: the fields, the refusal of the last try, and the buttons the library draws. */
function dialog(w: Words, form: FormStatus, title: string, submitLabel: string, fields: ElementNode[], on: FormActions): ElementNode {
  const failure = form.failure ? { error: form.failure.text, cause: form.failure.cause } : {};
  return el(
    "ui-form-dialog",
    { open: true, title, submitLabel, cancelLabel: w.t("cancel"), busy: form.busy, ...failure },
    [el("ui-stack", { gap: 2 }, fields)],
    { submit: () => on.submit(), close: () => on.cancel() },
  );
}

/** New page: Name, Folder, Description; the text is written in Files once the page is made. */
export function newPageDialog(w: Words, form: PageForm, folders: readonly string[], on: FormActions): ElementNode {
  return dialog(w, form, w.t("newPage"), w.t("createPage"), [field(form, "name", w.t("name"), on), folderField(w, form, folders, on), area(form, "description", w.t("description"), on)], on);
}

/** A page's Settings: the fields of New page; a rename says what its links become. */
export function settingsDialog(w: Words, form: SettingsForm, folders: readonly string[], rewriteLinks: boolean, on: FormActions): ElementNode {
  const renamed = form.name.trim() !== "" && form.name.trim() !== form.original;
  const hint = rewriteLinks && renamed ? w.t("renameHint", { from: form.original, to: form.name.trim() }) : undefined;
  const fields = [field(form, "name", w.t("name"), on, hint === undefined ? {} : { hint }), folderField(w, form, folders, on), area(form, "description", w.t("description"), on)];
  return dialog(w, form, w.t("settingsOf", { name: form.original }), w.t("save"), fields, on);
}

/** Add source: a type, then its fields. */
export function sourceDialog(w: Words, form: SourceForm, on: FormActions & { kind: (kind: SourceForm["kind"]) => unknown }): ElementNode {
  let fields: ElementNode[];
  if (form.kind === "file") fields = [field(form, "path", w.t("sourcePath"), on, { hint: w.t("sourcePathHint") })];
  else if (form.kind === "url") fields = [field(form, "url", w.t("sourceUrl"), on, { placeholder: "https://" }), field(form, "title", w.t("sourceTitle"), on)];
  else fields = [area(form, "text", w.t("sourceText"), on)];
  const options = [
    { value: "file", label: w.t("kindFile") },
    { value: "url", label: w.t("kindUrl") },
    { value: "text", label: w.t("kindText") },
  ];
  const kind = el("ui-segmented", { label: w.t("sourceKind"), value: form.kind, options }, [], { change: ({ value }) => on.kind(value as SourceForm["kind"]) });
  return dialog(w, form, w.t("addSource"), w.t("addSource"), [kind, ...fields], on);
}
