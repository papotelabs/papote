// The Wiki views' logic, apart from drawing (wiki: Wiki plugin › The tab): what the tab's address
// names, the folder tree the pages are filed in, a page found by id or name, and how a source is
// named.

import { folderOf, folderTree, type FolderNode } from "@papote/plugin/view";
import type { DocSummary, Source } from "../shared/types.ts";
import { headingSlug } from "./slug.ts";

/**
 * What the tab's address names (`/w/<ws>/wiki/…`, the part after the tab, decoded): the listing of
 * the top level or of a folder (`~folder/<a>/<b>`), or a page by id or name and maybe a heading.
 */
export type WikiRoute = { kind: "listing"; folder: string } | { kind: "page"; ref: string; heading: string | null };

export function routeOf(path: readonly string[]): WikiRoute {
  const [first, ...rest] = path;
  if (first === undefined || first.trim() === "") return { kind: "listing", folder: "" };
  const folder = folderOf(path);
  if (folder !== null) return { kind: "listing", folder };
  const heading = rest.join("/").trim();
  return { kind: "page", ref: first, heading: heading === "" ? null : heading };
}

/** The tab's path for the page `id`, and a heading of it. */
export function pagePath(id: string, heading?: string | null): string[] {
  return heading ? [id, heading] : [id];
}

/** The page `ref` names: the one with that id, else the one with that name, ignoring case and surrounding space. */
export function findDoc<T extends { id: string; name: string }>(docs: readonly T[], ref: string): T | undefined {
  const byId = docs.find((doc) => doc.id === ref);
  if (byId !== undefined) return byId;
  const wanted = ref.trim().toLowerCase();
  return docs.find((doc) => doc.name.trim().toLowerCase() === wanted);
}

/** Whether another page than `except` is named `name`, as the store refuses it. */
export function nameTaken(docs: readonly DocSummary[], name: string, except?: string): DocSummary | undefined {
  const wanted = name.trim().toLowerCase();
  return docs.find((doc) => doc.id !== except && doc.name.trim().toLowerCase() === wanted);
}

/** A folder of the listing: the pages filed directly in it (`items`), and its subfolders by name. */
export type Folder = FolderNode<DocSummary>;

/** The folders the pages are filed in. Pages keep their listing order; folders go by name, in `locale`. */
export function docTree(docs: readonly DocSummary[], locale = "en"): Folder {
  return folderTree(docs, (doc) => doc.dir, { locale });
}

/** What a source is called: a file's path, a URL's title or address, a text's start. */
export function sourceName(source: Source, length = 80): string {
  switch (source.kind) {
    case "file":
      return source.path;
    case "url":
      return source.title !== undefined && source.title !== "" ? source.title : source.url;
    case "text": {
      const flat = source.text.replace(/\s+/g, " ").trim();
      return flat.length > length ? `${flat.slice(0, length)}…` : flat;
    }
  }
}

/** Where a source opens: a file in Files (`file:` link), a URL outside Papote; a text nowhere. */
export function sourceHref(source: Source): string | null {
  switch (source.kind) {
    case "file":
      return `file:${source.path}`;
    case "url":
      return /^https?:\/\//i.test(source.url) ? source.url : null;
    case "text":
      return null;
  }
}

/** The source as text to copy: a path, an address, a note. */
export function sourceText(source: Source): string {
  if (source.kind === "file") return source.path;
  return source.kind === "url" ? source.url : source.text;
}

/** Whether two sources are the same one, as the backend keeps one of each: the same kind and text (and a URL's title). */
export function sameSource(a: Source, b: Source): boolean {
  if (a.kind !== b.kind || sourceText(a) !== sourceText(b)) return false;
  return a.kind !== "url" || b.kind !== "url" || (a.title ?? "") === (b.title ?? "");
}

/** An ATX heading line (`## Title ##`) as its level and text, or null for any other line. */
function atxHeading(line: string): { level: number; text: string } | null {
  const open = /^ {0,3}(#{1,6})\s/.exec(line);
  if (!open?.[1]) return null;
  // The closing `#`s and the spaces around them are not the text: loops, not a regex, so a long run stays linear.
  const start = open[0].length;
  let end = line.length;
  while (end > start && /\s/.test(line[end - 1] as string)) end -= 1;
  while (end > start && line[end - 1] === "#") end -= 1;
  return { level: open[1].length, text: line.slice(start, end).trim() };
}

/** The headings of a Markdown text, outside fenced code, with their GitHub anchors: what `#heading` names. */
export function headings(markdown: string): { level: number; text: string; anchor: string }[] {
  const out: { level: number; text: string; anchor: string }[] = [];
  const seen = new Map<string, number>();
  let fence: string | null = null;
  for (const line of markdown.split("\n")) {
    const found = /^ {0,3}(`{3,}|~{3,})/.exec(line);
    const marker = found?.[1];
    if (marker !== undefined) {
      // A closing fence carries no info string: "```rust" inside a block is its text.
      const bare = line.slice(found?.[0].length).trim() === "";
      if (fence === null) fence = marker;
      else if (bare && marker.startsWith(fence[0] as string) && marker.length >= fence.length) fence = null;
      continue;
    }
    if (fence !== null) continue;
    const heading = atxHeading(line);
    if (!heading) continue;
    out.push({ ...heading, anchor: headingSlug(heading.text, seen) });
  }
  return out;
}
