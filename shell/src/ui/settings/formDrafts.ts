// Settings' forms half typed, kept as drafts (state/kept.ts): each form's text fields, by a name
// of the form, in the workspace the form is about or on this machine. A field is kept as typed and
// the draft removed at once when the form is saved or cancelled. A form keeps only the fields it
// names: a secret field (a password, a token, a client secret, a header value) is never one of
// them, and comes back empty. A field holding an address with a credential in it (keepableAddress)
// is held in memory only, while the app runs: it comes back empty, or as its default, after a reload.

import { createStore, reconcile } from "solid-js/store";
import { isRecord } from "../../api/patch";
import { keptStore } from "../../state/kept";

/** A form's kept fields, by field name. */
export type FormFields = Record<string, string>;

const MAX_FIELDS = 24;
const MAX_FIELD_CHARS = 20_000;

/** Reads a kept form: at most {@link MAX_FIELDS} text fields; undefined for anything else. */
export function readFormFields(v: unknown): FormFields | undefined {
  if (!isRecord(v)) return undefined;
  const entries = Object.entries(v);
  if (entries.length > MAX_FIELDS) return undefined;
  const out: FormFields = {};
  for (const [k, value] of entries) {
    if (typeof value !== "string" || value.length > MAX_FIELD_CHARS || k.length > 64) return undefined;
    out[k] = value;
  }
  return out;
}

const SCHEME_CHAR = /[a-z0-9+.-]/i;
const LETTER = /[a-z]/i;
const SPACE = /\s/;

/** Whether the URL whose `://` is at `at` (up to `end`) carries user info, a query or a fragment. */
function carriesCredential(text: string, at: number, end: number): boolean {
  let inAuthority = true;
  for (let i = at + 3; i < end; i++) {
    const c = text.charAt(i);
    if (SPACE.test(c)) return false;
    if (c === "?" || c === "#") return true;
    if (c === "/") inAuthority = false;
    else if (c === "@" && inAuthority) return true;
  }
  return false;
}

/**
 * Whether a text as typed may be kept in a draft: not when it holds, anywhere, a URL (a scheme
 * then `://`) with user info (`token@`, `user:pw@`), a query (`?`) or a fragment (`#`), where people
 * paste credentials. A folder path (a Windows one may hold `#`), `git@host:repo` and half-typed
 * text are fine. Linear in the text's length: it runs at each keystroke on fields of 20,000 chars.
 */
export function keepableAddress(text: string): boolean {
  let at = text.indexOf("://");
  while (at >= 0) {
    const next = text.indexOf("://", at + 3);
    // Back over the scheme: it never crosses an earlier `://`, whose `/` is no scheme character.
    let start = at;
    while (start > 0 && SCHEME_CHAR.test(text.charAt(start - 1))) start--;
    while (start < at && !LETTER.test(text.charAt(start))) start++;
    if (start < at && carriesCredential(text, at, next < 0 ? text.length : next)) return false;
    at = next;
  }
  return true;
}

const onMachine = keptStore<FormFields | null>("settings.form", null, readFormFields, { scope: "window", max: 100, draft: true });
const inWorkspace = keptStore<FormFields | null>("settings.form.ws", null, readFormFields, { scope: "workspace", draft: true });
/** The fields not keepable, by form: held while the app runs, never written. */
const [inMemory, setInMemory] = createStore<Record<string, FormFields | undefined>>({});

/** Where a form's draft belongs: the workspace it is about (null: this machine), and the form's name there. */
export interface FormPlace {
  workspace: string | null;
  form: string;
}

/** One form's kept fields, over the defaults it opens with. */
export interface FormDraft<K extends string> {
  /** The field as typed, else its default. Tracked. */
  get(field: K): string;
  /** Sets one field; the draft goes when every field is back to its default. */
  set(field: K, value: string): void;
  /** Whether anything differs from the defaults. Tracked. */
  held(): boolean;
  /** Drops the draft at once (saved or cancelled). */
  clear(): void;
}

const storeOf = (place: FormPlace) => (place.workspace === null ? onMachine : inWorkspace);
const idOf = (place: FormPlace) => (place.workspace === null ? place.form : `${place.workspace}/${place.form}`);
const memoryKey = (place: FormPlace) => `${place.workspace === null ? "m" : "w"}:${idOf(place)}`;

/** Sets or drops (null) a form's fields held in memory: a store property set to undefined is removed. */
function setMemory(key: string, fields: FormFields | null): void {
  // reconcile: a new record replaces the old one whole (a plain object would be merged into it).
  setInMemory(key, fields === null ? undefined : reconcile(fields));
}

/** Drops every field held in memory only, as a reload does. For tests. */
export function resetHeldFields(): void {
  for (const k of Object.keys(inMemory)) setInMemory(k, undefined);
}

/** Drops the draft of the form at `place`: the item it was about is gone. */
export function forgetForm(place: FormPlace): void {
  setMemory(memoryKey(place), null);
  storeOf(place).forget(idOf(place));
}

/**
 * The draft of the form at `place()` (read each time: a form about another workspace, or another
 * item, has its own), its fields `defaults` when nothing is kept. Only the fields of `defaults`
 * are read back or written; a field not keepable (keepableAddress) is held in memory only.
 */
export function formDraft<K extends string>(place: () => FormPlace, defaults: Readonly<Record<K, string>>): FormDraft<K> {
  const fields = Object.keys(defaults) as K[];
  const get = (field: K): string => {
    const p = place();
    return inMemory[memoryKey(p)]?.[field] ?? storeOf(p).get(idOf(p))?.[field] ?? defaults[field];
  };
  return {
    get,
    set(field, value) {
      const p = place();
      const written: FormFields = {};
      const held: FormFields = {};
      for (const f of fields) {
        const v = f === field ? value : get(f);
        if (v === defaults[f]) continue;
        if (keepableAddress(v)) written[f] = v;
        else held[f] = v;
      }
      setMemory(memoryKey(p), Object.keys(held).length === 0 ? null : held);
      if (Object.keys(written).length === 0) storeOf(p).forget(idOf(p));
      else storeOf(p).set(idOf(p), written);
    },
    held: () => fields.some((f) => get(f) !== defaults[f]),
    clear() { forgetForm(place()); },
  };
}
