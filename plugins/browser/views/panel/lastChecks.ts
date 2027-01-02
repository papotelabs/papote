// The URL check panel's last results, kept in the views' own store (`viewState`, per plugin and
// workspace) so a panel mounted again (the person left the Dashboard and came back) shows its
// address's last result, with when it was checked, while it checks again (QA
// f_01MB9SSWYY82Q3FFTEKTH05CYY). One key for every panel, the few addresses checked last, newest
// first: a key per address would eat into the store's 200 keys. Read back untrusted, every field
// checked; a result is only ever shown for the address it was checked for. Two panels writing at
// once may lose one entry: it is a cache, and the next check writes it again.

import { VIEW_STATE_VALUE_MAX_BYTES, viewState } from "@papote/plugin/view";
import { asChecked, type Checked, type Failure, type FailureKind } from "./urlModel.ts";

export const KEPT_KEY = "urlcheck.last";
/** The addresses kept, at most. */
export const KEPT_MAX = 8;
/** The longest page title and failure message kept, in characters: the rest is cut. */
const TITLE_MAX = 300;
const MESSAGE_MAX = 1000;

/** One address's last check: its answer or its failure, and when it came. */
export interface Kept {
  url: string;
  at: number;
  checked: Checked | null;
  failure: Failure | null;
}

/** The failures kept: "busy" is tried again, never a result. */
const KINDS: readonly FailureKind[] = ["host", "timeout", "failed", "unreadable"];

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

function readFailure(v: unknown): Failure | null {
  if (!isObject(v) || typeof v.message !== "string") return null;
  const kind = KINDS.find((k) => k === v.kind);
  return kind === undefined ? null : { kind, message: v.message };
}

/** One entry, checked; `null` when it is not one, or says it came later than now. */
function readEntry(v: unknown, now: number): Kept | null {
  if (!isObject(v) || typeof v.url !== "string" || typeof v.at !== "number" || !Number.isFinite(v.at) || v.at <= 0 || v.at > now) return null;
  const checked = v.checked === null ? null : asChecked(v.checked);
  const failure = v.failure === null ? null : readFailure(v.failure);
  if ((checked === null) === (failure === null)) return null;
  if ((checked === null && v.checked !== null) || (failure === null && v.failure !== null)) return null;
  return { url: v.url, at: v.at, checked, failure };
}

function entries(value: unknown, now: number): Kept[] {
  if (!isObject(value) || !Array.isArray(value.entries)) return [];
  return value.entries.map((e) => readEntry(e, now)).filter((e): e is Kept => e !== null);
}

/** `url`'s last check in the store's `value`, or `null`. Its picture is not kept: the next check brings it. */
export function keptFor(value: unknown, url: string, now = Date.now()): Kept | null {
  const found = entries(value, now).find((e) => e.url === url);
  return found === undefined ? null : { ...found, checked: found.checked === null ? null : { ...found.checked, thumbnail: null } };
}

const cut = (s: string, max: number) => (s.length > max ? s.slice(0, max) : s);
const bytes = (v: unknown) => new TextEncoder().encode(JSON.stringify(v)).length;

/** The store's value with `entry` first, in place of its address's older one, within the store's limit. */
export function keptWith(value: unknown, entry: Kept): { entries: Kept[] } {
  const small: Kept = {
    url: entry.url,
    at: entry.at,
    checked: entry.checked === null ? null : { ...entry.checked, title: cut(entry.checked.title, TITLE_MAX), thumbnail: null },
    failure: entry.failure === null ? null : { kind: entry.failure.kind, message: cut(entry.failure.message, MESSAGE_MAX) },
  };
  const kept = [small, ...entries(value, Number.POSITIVE_INFINITY).filter((e) => e.url !== entry.url)].slice(0, KEPT_MAX);
  while (kept.length > 1 && bytes({ entries: kept }) > VIEW_STATE_VALUE_MAX_BYTES) kept.pop();
  return { entries: kept };
}

/** Reads `url`'s last check from the store; `null` when none is kept or the store cannot be read. */
export async function readKept(url: string): Promise<Kept | null> {
  try {
    return keptFor(await viewState.get(KEPT_KEY), url);
  } catch (e) {
    console.warn("browser: the URL check's last result was not read", e);
    return null;
  }
}

let writes: Promise<void> = Promise.resolve();

/** Keeps `entry` in the store, one write after the other; a failure is logged, and the next check writes again. */
export function keep(entry: Kept): Promise<void> {
  writes = writes.then(async () => {
    const value: unknown = await viewState.get(KEPT_KEY);
    await viewState.set(KEPT_KEY, keptWith(value, entry));
  }).catch((e: unknown) => { console.warn("browser: the URL check's last result was not kept", e); });
  return writes;
}
