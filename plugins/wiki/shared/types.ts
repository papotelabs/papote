// What the Wiki's backend answers the views (backend/src/plugin.rs), and checks of each answer: a
// view draws only what it has checked, so an older or broken answer shows as a failure, never
// as a half-drawn page.

export type Source = { kind: "file"; path: string } | { kind: "url"; url: string; title?: string } | { kind: "text"; text: string };

/** A page as a listing sends it: whether it is written, not its text. `page` is its file, relative to the workspace folder. */
export interface DocSummary {
  id: string;
  name: string;
  description: string;
  dir: string;
  sources: Source[];
  page: string;
  written: boolean;
}

/** A page on its own, with its Markdown. */
export interface DocRecord extends DocSummary {
  documentation: string;
}

/** A Markdown file in the wiki's folder that no entry lists. `page`: relative to the workspace folder; `path`: as `adopt` and `deleteOrphan` name it. */
export interface Orphan {
  page: string;
  path: string;
  title: string;
}

/** `rewriteLinks`: whether a rename rewrites the `[[links]]` to the page (the setting; true when the backend does not say). */
export type Listing = { state: "ok"; folder: string; file: string; docs: DocSummary[]; orphans: Orphan[]; rewriteLinks: boolean } | { state: "no-folder" };

export interface SearchHit {
  id: string;
  name: string;
  dir: string;
  field: "name" | "description" | "text" | "source";
  excerpt: string;
}

export interface SearchResults {
  query: string;
  total: number;
  hits: SearchHit[];
}

type Obj = Record<string, unknown>;

function isObj(v: unknown): v is Obj {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

const isString = (v: unknown): v is string => typeof v === "string";

export function asSource(v: unknown): Source | null {
  if (!isObj(v)) return null;
  if (v.kind === "file" && isString(v.path)) return { kind: "file", path: v.path };
  if (v.kind === "url" && isString(v.url)) return isString(v.title) && v.title !== "" ? { kind: "url", url: v.url, title: v.title } : { kind: "url", url: v.url };
  if (v.kind === "text" && isString(v.text)) return { kind: "text", text: v.text };
  return null;
}

export function asSummary(v: unknown): DocSummary | null {
  if (!isObj(v) || !isString(v.id) || !isString(v.name) || !isString(v.description) || !isString(v.dir) || !isString(v.page) || typeof v.written !== "boolean" || !Array.isArray(v.sources)) return null;
  const sources = v.sources.map(asSource);
  if (sources.includes(null)) return null;
  return { id: v.id, name: v.name, description: v.description, dir: v.dir, sources: sources as Source[], page: v.page, written: v.written };
}

export function asRecord(v: unknown): DocRecord | null {
  const summary = asSummary(v);
  if (!summary || !isObj(v) || !isString(v.documentation)) return null;
  return { ...summary, documentation: v.documentation };
}

function asOrphan(v: unknown): Orphan | null {
  return isObj(v) && isString(v.page) && isString(v.path) && isString(v.title) ? { page: v.page, path: v.path, title: v.title } : null;
}

export function asListing(v: unknown): Listing | null {
  if (!isObj(v)) return null;
  if (v.state === "no-folder") return { state: "no-folder" };
  if (v.state !== "ok" || !isString(v.folder) || !isString(v.file) || !Array.isArray(v.docs) || !Array.isArray(v.orphans)) return null;
  const docs = v.docs.map(asSummary);
  const orphans = v.orphans.map(asOrphan);
  if (docs.includes(null) || orphans.includes(null)) return null;
  return { state: "ok", folder: v.folder, file: v.file, docs: docs as DocSummary[], orphans: orphans as Orphan[], rewriteLinks: v.rewriteLinks !== false };
}

const FIELDS = ["name", "description", "text", "source"] as const;

export function asSearchResults(v: unknown): SearchResults | null {
  if (!isObj(v) || !isString(v.query) || typeof v.total !== "number" || !Array.isArray(v.hits)) return null;
  const hits: SearchHit[] = [];
  for (const h of v.hits) {
    if (!isObj(h) || !isString(h.id) || !isString(h.name) || !isString(h.dir) || !isString(h.excerpt) || !(FIELDS as readonly unknown[]).includes(h.field)) return null;
    hits.push({ id: h.id, name: h.name, dir: h.dir, field: h.field as SearchHit["field"], excerpt: h.excerpt });
  }
  return { query: v.query, total: v.total, hits };
}
