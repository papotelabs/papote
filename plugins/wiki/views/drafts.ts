// The Wiki tab's dialog drafts (views/kept.ts keeps them): what a dialog left open holds, read
// back from the kept state, turned into a form again, and the `keep` names of a page. Pure: no worker.

import { emptySource, pageForm, settingsForm, type PageForm, type SettingsForm, type SourceForm } from "./forms.ts";

/** The longest text a draft keeps in one field: the whole value stays under the store's 16 KiB. */
const FIELD_CHARS = 12_000;

/** A dialog left open, with what was typed in it. */
export type FormDraft =
  | { kind: "new"; name: string; dir: string; description: string }
  | { kind: "settings"; id: string; name: string; dir: string; description: string }
  | { kind: "source"; page: string; source: SourceForm["kind"]; path: string; url: string; title: string; text: string };

const str = (v: unknown): v is string => typeof v === "string" && v.length <= FIELD_CHARS;

/** A draft as kept, or undefined for anything else. */
export function readFormDraft(v: unknown): FormDraft | undefined {
  const d = v as Record<string, unknown> | null;
  if (typeof d !== "object" || d === null) return undefined;
  if (d.kind === "new" && str(d.name) && str(d.dir) && str(d.description)) return { kind: "new", name: d.name, dir: d.dir, description: d.description };
  if (d.kind === "settings" && str(d.id) && d.id !== "" && str(d.name) && str(d.dir) && str(d.description)) {
    return { kind: "settings", id: d.id, name: d.name, dir: d.dir, description: d.description };
  }
  const kinds: unknown[] = ["file", "url", "text"];
  if (d.kind === "source" && str(d.page) && d.page !== "" && kinds.includes(d.source) && str(d.path) && str(d.url) && str(d.title) && str(d.text)) {
    return { kind: "source", page: d.page, source: d.source as SourceForm["kind"], path: d.path, url: d.url, title: d.title, text: d.text };
  }
  return undefined;
}

/** The forms open now (one at a time), as a draft; null when none is. */
export function draftOf(forms: { newForm: PageForm | null; settings: SettingsForm | null; source: SourceForm | null; page: string | null }): FormDraft | null {
  const { newForm, settings, source } = forms;
  if (settings) return { kind: "settings", id: settings.id, name: settings.name, dir: settings.dir, description: settings.description };
  if (newForm) return { kind: "new", name: newForm.name, dir: newForm.dir, description: newForm.description };
  if (source && forms.page !== null) return { kind: "source", page: forms.page, source: source.kind, path: source.path, url: source.url, title: source.title, text: source.text };
  return null;
}

/** The form a draft opens again: a page's Settings only while the page is listed, Add source only on its page. */
export function formOf(
  draft: FormDraft,
  docs: readonly { id: string; name: string; description: string; dir: string }[],
  page: string | null,
): { newForm?: PageForm; settings?: SettingsForm; source?: SourceForm } | null {
  if (draft.kind === "new") return { newForm: { ...pageForm(draft.dir), name: draft.name, description: draft.description } };
  if (draft.kind === "settings") {
    const doc = docs.find((d) => d.id === draft.id);
    return doc ? { settings: { ...settingsForm(doc), name: draft.name, dir: draft.dir, description: draft.description } } : null;
  }
  if (draft.page !== page) return null;
  return { source: { ...emptySource(), kind: draft.source, path: draft.path, url: draft.url, title: draft.title, text: draft.text } };
}

/** A `keep` name for what is shown of the page `id`: at most 200 characters, none a control character. */
export function keepOf(prefix: string, id: string): string {
  const name = prefix + id;
  if (name.length <= 200 && !/\p{Cc}/u.test(name)) return name;
  let hash = 0x811c9dc5;
  for (let i = 0; i < id.length; i++) hash = Math.imul(hash ^ id.charCodeAt(i), 0x01000193);
  return `${prefix}#${(hash >>> 0).toString(36)}`;
}
