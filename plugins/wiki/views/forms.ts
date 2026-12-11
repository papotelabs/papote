// The tab's forms (wiki: Wiki plugin › The tab): New page (at the top of the
// listing), a page's Settings (a dialog: title, excerpt, folder) and Add source
// (a dialog: a kind, then its fields). Each keeps what is typed in its state object, so a redraw
// keeps it; Escape cancels; a refusal keeps the form open with the backend's reason.

import { el, type ElementNode } from "@papote/plugin/view";
import type { Source } from "../shared/types.ts";
import type { Words } from "./strings.ts";

export interface PageForm {
  name: string;
  dir: string;
  description: string;
  error: string | null;
}

export interface SettingsForm extends PageForm {
  id: string;
  /** The page's name when the dialog opened: a rename says what its links become. */
  original: string;
}

export interface SourceForm {
  kind: "file" | "url" | "text";
  path: string;
  url: string;
  title: string;
  text: string;
  error: string | null;
}

/** The source a filled form adds. */
export function sourceOf(form: SourceForm): Source {
  if (form.kind === "file") return { kind: "file", path: form.path };
  if (form.kind === "url") return { kind: "url", url: form.url, title: form.title };
  return { kind: "text", text: form.text };
}

export function emptySource(): SourceForm {
  return { kind: "file", path: "", url: "", title: "", text: "", error: null };
}

interface FormActions {
  submit: () => unknown;
  cancel: () => unknown;
}

/** What a text field or area bound to `form[key]` does: what is typed is kept there, Enter submits. */
function bound<F extends object>(form: F, key: keyof F & string, on: FormActions) {
  return {
    input: ({ value }: { value: string }) => {
      (form as Record<string, unknown>)[key] = value;
    },
    submit: () => on.submit(),
  };
}

/** The current text of `form[key]`, for a field's value. */
function valueOf<F extends object>(form: F, key: keyof F & string): string {
  const value = form[key];
  return typeof value === "string" ? value : "";
}

function field<F extends object>(form: F, key: keyof F & string, label: string, on: FormActions, extra: { placeholder?: string; hint?: string } = {}): ElementNode<"ui-text-field"> {
  return el("ui-text-field", { label, value: valueOf(form, key), ...(extra.placeholder ? { placeholder: extra.placeholder } : {}), ...(extra.hint ? { hint: extra.hint } : {}) }, [], bound(form, key, on));
}

function area<F extends object>(form: F, key: keyof F & string, label: string, on: FormActions): ElementNode<"ui-text-area"> {
  return el("ui-text-area", { label, value: valueOf(form, key), rows: 3 }, [], bound(form, key, on));
}

/** The Folder field: free text, with the folders in use offered as options that narrow as one types. */
function folderField(w: Words, form: PageForm, folders: readonly string[], on: FormActions): ElementNode<"ui-combobox"> {
  return el(
    "ui-combobox",
    { label: w.t("folder"), value: form.dir, options: folders.map((value) => ({ value, icon: "folder" })), hint: w.t("folderHint") },
    [],
    bound(form, "dir", on),
  );
}

function errorLine(error: string | null): ElementNode[] {
  return error === null ? [] : [el("ui-text", { tone: "danger" }, [error])];
}

function buttons(w: Words, confirm: string, on: FormActions): ElementNode {
  return el("ui-row", { gap: 2, wrap: true }, [el("ui-button", { tone: "primary" }, [confirm], { press: () => on.submit() }), el("ui-button", {}, [w.t("cancel")], { press: () => on.cancel() })]);
}

/** New page: Name, Folder, Description, Add page and Cancel; the text is written in Files. */
export function newPageForm(w: Words, form: PageForm, folders: readonly string[], on: FormActions): ElementNode {
  return el("ui-panel", { label: w.t("newPage") }, [
    el("ui-page-header", { title: w.t("newPage"), icon: "file-plus" }),
    el(
      "ui-stack",
      { gap: 2, pad: 3, keys: ["Escape"] },
      [
        field(form, "name", w.t("name"), on),
        folderField(w, form, folders, on),
        area(form, "description", w.t("description"), on),
        ...errorLine(form.error),
        buttons(w, w.t("addPage"), on),
        el("ui-text", { emphasis: "low", size: "small" }, [w.t("newPageHint")]),
      ],
      { key: () => on.cancel() },
    ),
  ]);
}

/** A page's Settings: Title, Excerpt, Folder; a rename says what its links become. */
export function settingsDialog(w: Words, form: SettingsForm, folders: readonly string[], rewriteLinks: boolean, on: FormActions): ElementNode {
  const renamed = form.name.trim() !== "" && form.name.trim() !== form.original;
  const hint = rewriteLinks && renamed ? w.t("renameHint", { from: form.original, to: form.name.trim() }) : undefined;
  return el(
    "ui-form-dialog",
    { open: true, title: w.t("settingsOf", { name: form.original }), submitLabel: w.t("save"), cancelLabel: w.t("cancel"), ...(form.error === null ? {} : { error: form.error }) },
    [el("ui-stack", { gap: 2 }, [field(form, "name", w.t("title"), on, { hint }), area(form, "description", w.t("excerpt"), on), folderField(w, form, folders, on)])],
    { submit: () => on.submit(), close: () => on.cancel() },
  );
}

/** Add source: a kind, then its fields. */
export function sourceDialog(w: Words, form: SourceForm, on: FormActions & { kind: (kind: SourceForm["kind"]) => unknown }): ElementNode {
  let fields: ElementNode[];
  if (form.kind === "file") fields = [field(form, "path", w.t("sourcePath"), on, { placeholder: "src/main.rs" })];
  else if (form.kind === "url") fields = [field(form, "url", w.t("sourceUrl"), on, { placeholder: "https://" }), field(form, "title", w.t("sourceTitle"), on)];
  else fields = [area(form, "text", w.t("sourceText"), on)];
  const options = [
    { value: "file", label: w.t("kindFile") },
    { value: "url", label: w.t("kindUrl") },
    { value: "text", label: w.t("kindText") },
  ];
  return el(
    "ui-form-dialog",
    { open: true, title: w.t("addSource"), submitLabel: w.t("add"), cancelLabel: w.t("cancel"), ...(form.error === null ? {} : { error: form.error }) },
    [
      el("ui-stack", { gap: 2 }, [
        el("ui-segmented", { label: w.t("sourceKind"), value: form.kind, options }, [], { change: ({ value }) => on.kind(value as SourceForm["kind"]) }),
        ...fields,
      ]),
    ],
    { submit: () => on.submit(), close: () => on.cancel() },
  );
}
