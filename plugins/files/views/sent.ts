// A text a reply's model call was sent, shown in the Files tab: the whole instruction set, or one
// instruction file as it was read then. No file of the workspace, and the file it came from may have
// changed since: the shell reads the exact text from Papote, hands it to the backend (`sent.keep`),
// and opens the tab on `/w/<ws>/files?sent=<fingerprint>&name=<file>&at=<ms>` (`name` left out: the
// whole instruction set; `at`: when the reply was made, left out when unknown). Unlike a hint, these
// stay in the address while the document is shown: they are what it is.
//
// In the view such a document is a tab like a file's, under a key no path can be (a path never
// starts with `/`), ending in `.md` so that it is shown as Markdown is: Text | Rendered, here Text
// first, since the exact text is what was asked for. It is read-only, has no path to copy, nothing
// on disk to watch and nothing to save; a reply made before Papote kept these texts says so.

import { call as sdkCall, nameOf } from "@papote/plugin/view";
import type { FileInfo } from "../shared/types.ts";
import { call } from "./root.ts";
import type { Strings } from "./strings.ts";
import { isObject } from "./util.ts";

const PREFIX = "/sent/";
const SUFFIX = ".md";
/** A fingerprint as Papote writes it: 40 lowercase hex digits. */
const FINGERPRINT = /^[0-9a-f]{40}$/;
/** The longest name shown; a longer one is cut. */
const NAME_MAX = 200;

/** The handler prefix `ui-code-editor` calls for such a text: `sent.open`, `sent.read`. */
export const SENT_SOURCE = "sent";

/** What the address says of a text sent. */
export interface SentDoc {
  fingerprint: string;
  /** The instruction file's name (`rules.md`, `.papote/instructions.md`); null for the whole instruction set. */
  name: string | null;
  /** When the reply was made, in milliseconds since 1970; null when the address does not say. */
  at: number | null;
}

/** Whether `path` is the key of a text sent, not a file's path. */
export const isSent = (path: string): boolean => path.startsWith(PREFIX);

/** The tab key of the text of `fingerprint`. */
export const sentKey = (fingerprint: string): string => `${PREFIX}${fingerprint}${SUFFIX}`;

/** The fingerprint a key names. */
export const fingerprintOf = (key: string): string => key.slice(PREFIX.length, key.length - SUFFIX.length);

/** What the addresses said of each text shown this session, by key. */
const docs = new Map<string, SentDoc>();

/** The address's query read as a text sent; null when it names none (or no fingerprint). */
export function readSent(query: Record<string, unknown>): SentDoc | null {
  const fingerprint = query.sent;
  if (typeof fingerprint !== "string" || !FINGERPRINT.test(fingerprint)) return null;
  const name = typeof query.name === "string" ? query.name.replace(/\s+/g, " ").trim().slice(0, NAME_MAX) : "";
  const at = typeof query.at === "string" && /^\d{1,15}$/.test(query.at) ? Number(query.at) : null;
  return { fingerprint, name: name === "" ? null : name, at };
}

/** Keeps what the address said of `doc` and answers its key. */
export function noteSent(doc: SentDoc): string {
  const key = sentKey(doc.fingerprint);
  docs.set(key, doc);
  return key;
}

/** What is known of the text of `key`: at least its fingerprint. */
export function sentDoc(key: string): SentDoc {
  return docs.get(key) ?? { fingerprint: fingerprintOf(key), name: null, at: null };
}

/** The address's query that shows `key` again. */
export function sentQuery(key: string): Record<string, string> {
  const doc = sentDoc(key);
  return { sent: doc.fingerprint, ...(doc.name === null ? {} : { name: doc.name }), ...(doc.at === null ? {} : { at: String(doc.at) }) };
}

/** The title of `key`: "rules.md · sent Dec 20, 2026", "Whole instructions sent". `short`: the file's name without its folder (a tab's label). */
export function sentTitle(key: string, s: Strings, short = false): string {
  const doc = sentDoc(key);
  const date = doc.at === null ? null : s.date(doc.at);
  if (doc.name === null) return date === null ? s.t("sentWhole") : s.t("sentWholeDated", { date });
  const name = short ? nameOf(doc.name) : doc.name;
  return date === null ? s.t("sentFile", { name }) : s.t("sentFileDated", { name, date });
}

/** Why a text sent cannot be shown: Papote kept none for that reply, or Files no longer has it. */
export interface Absent {
  absent: "not-stored" | "unknown";
}

export const isAbsent = (v: unknown): v is Absent => isObject(v) && (v.absent === "not-stored" || v.absent === "unknown");

/** `sent.info` of `key`, as the `file.info` of a text file the pane opens, or why there is none. */
async function sentInfo(key: string): Promise<FileInfo | Absent> {
  const info = await sdkCall<unknown>("sent.info", { fingerprint: fingerprintOf(key) });
  const state = isObject(info) ? info.state : undefined;
  if (state === "not-stored" || state === "unknown") return { absent: state };
  const size = isObject(info) ? info.size : undefined;
  if (state !== "kept" || typeof size !== "number" || !Number.isInteger(size) || size < 0) throw new Error("the backend answered something else");
  return { path: key, size, binary: false, maxOpenMB: 0 };
}

/** What the pane asks before it opens `path`: `file.info` at the root shown, or the same of a text sent. */
export const infoOf = (path: string): Promise<unknown> => (isSent(path) ? sentInfo(path) : call<unknown>("file.info", { path }));

/**
 * The props of the editor showing `key`: the backend's `sent.*` by fingerprint, read-only, none of a
 * file's menus or extensions. Its document is named by the key itself, which no file's document can
 * be (root.ts's `docId`: a path, or `wt:<slug>:<path>`, and neither starts with `/`): the shell keeps
 * the documents of a view by that name, and a file's unsaved edits must never be taken for this text.
 */
export function sentEditorProps(key: string): { doc: string; path: string; source: string; language: string; readOnly: true } {
  return { doc: key, path: fingerprintOf(key), source: SENT_SOURCE, language: "markdown", readOnly: true };
}
