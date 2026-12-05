// What the backend answers the views (backend/src/plugin.rs), and the checks every answer goes
// through before anything is drawn from it: a view trusts no shape it has not checked.

import { isKind, type Kind } from "./format.ts";

/** A mockup as a listing gives it. `id` is its folder and name, `/`-separated (`auth/Sign in`). */
export interface MockupSummary {
  id: string;
  name: string;
  dir: string;
  kind: Kind;
  /** Its file, relative to the workspace folder. */
  path: string;
  bytes: number;
}

/** A mockup with its text. */
export interface MockupRecord extends MockupSummary {
  source: string;
}

export type Listing = { state: "no-folder" } | { state: "ok"; folder: string; mockups: MockupSummary[] };

/** A mockup a card shows: what the tool put in it, fixed once shown. */
export interface CardData {
  id: string;
  name: string;
  kind: Kind;
  path: string;
  source: string;
}

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const isText = (v: unknown): v is string => typeof v === "string";

export function asSummary(v: unknown): MockupSummary | null {
  if (!isObject(v)) return null;
  const { id, name, dir, kind, path, bytes } = v;
  if (!isText(id) || !isText(name) || !isText(dir) || !isKind(kind) || !isText(path)) return null;
  return { id, name, dir, kind, path, bytes: typeof bytes === "number" ? bytes : 0 };
}

export function asRecord(v: unknown): MockupRecord | null {
  const summary = asSummary(v);
  if (!summary || !isObject(v) || !isText(v.source)) return null;
  return { ...summary, source: v.source };
}

export function asListing(v: unknown): Listing | null {
  if (!isObject(v)) return null;
  if (v.state === "no-folder") return { state: "no-folder" };
  if (v.state !== "ok" || !isText(v.folder) || !Array.isArray(v.mockups)) return null;
  const mockups: MockupSummary[] = [];
  for (const m of v.mockups) {
    const summary = asSummary(m);
    if (summary) mockups.push(summary);
  }
  return { state: "ok", folder: v.folder, mockups };
}

export function asCardData(v: unknown): CardData | null {
  if (!isObject(v)) return null;
  const { id, name, kind, path, source } = v;
  if (!isText(id) || !isText(name) || !isKind(kind) || !isText(path) || !isText(source)) return null;
  return { id, name, kind, path, source };
}
