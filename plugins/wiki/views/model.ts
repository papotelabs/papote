// The Wiki views' logic, apart from drawing (wiki: Wiki plugin › The tab): what the tab's address
// names, the folder tree the pages are filed in, a page found by id or name, and how a source is
// named.

import type { DocSummary, Source } from "../shared/types.ts";
import { headingSlug } from "./slug.ts";

/**
 * What the tab's address names (`/w/<ws>/wiki/…`, the part after the tab, decoded): the listing of
 * the top level or of a folder (`~folder/<a>/<b>`), or a page by id or name and maybe a heading.
 */
export type WikiRoute = { kind: "listing"; folder: string } | { kind: "page"; ref: string; heading: string | null };

/** The first segment of a folder's address. Only a page named exactly `~folder` is shadowed. */
export const FOLDER_PART = "~folder";

export function routeOf(path: readonly string[]): WikiRoute {
  const [first, ...rest] = path;
  if (first === undefined || first.trim() === "") return { kind: "listing", folder: "" };
  if (first === FOLDER_PART) return { kind: "listing", folder: rest.filter((s) => s !== "").join("/") };
  const heading = rest.join("/").trim();
  return { kind: "page", ref: first, heading: heading === "" ? null : heading };
}

/** The tab's path for the listing of `folder` (`a/b`), the top level when empty. */
export function folderPath(folder: string): string[] {
  return folder === "" ? [] : [FOLDER_PART, ...folder.split("/")];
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

/** A folder of the listing: the pages filed directly in it, and its subfolders by name. */
export interface Folder {
  name: string;
  path: string;
  docs: DocSummary[];
  folders: Folder[];
}

/**
 * The folders the pages are filed in, as a tree. A folder exists while a page is in it or in one
 * of its subfolders. Pages keep their listing order; folders go by name, in `locale`.
 */
export function folderTree(docs: readonly DocSummary[], locale = "en"): Folder {
  const root: Folder = { name: "", path: "", docs: [], folders: [] };
  for (const doc of docs) {
    let folder = root;
    for (const name of doc.dir === "" ? [] : doc.dir.split("/")) {
      let child = folder.folders.find((each) => each.name === name);
      if (child === undefined) {
        child = { name, path: folder.path === "" ? name : `${folder.path}/${name}`, docs: [], folders: [] };
        folder.folders.push(child);
      }
      folder = child;
    }
    folder.docs.push(doc);
  }
  const collator = new Intl.Collator(locale);
  const sort = (folder: Folder): void => {
    folder.folders.sort((a, b) => collator.compare(a.name, b.name));
    folder.folders.forEach(sort);
  };
  sort(root);
  return root;
}

/** The folder at `path` (`a/b`) under `root`, or undefined when no page is filed in or under it. */
export function findFolder(root: Folder, path: string): Folder | undefined {
  let folder: Folder | undefined = root;
  for (const name of path === "" ? [] : path.split("/")) {
    folder = folder.folders.find((each) => each.name === name);
    if (folder === undefined) return undefined;
  }
  return folder;
}

/** How many pages a folder holds, its subfolders' included. */
export function countDocs(folder: Folder): number {
  return folder.docs.length + folder.folders.reduce((sum, each) => sum + countDocs(each), 0);
}

/** Every folder in use, `a`, `a/b`…, in tree order: what the Folder fields offer. */
export function allFolders(root: Folder): string[] {
  return root.folders.flatMap((folder) => [folder.path, ...allFolders(folder)]);
}

/** The folders from the top down to `path`: `a/b` gives `[a, a/b]`, for a breadcrumb. */
export function crumbs(path: string): { name: string; path: string }[] {
  const names = path === "" ? [] : path.split("/");
  return names.map((name, i) => ({ name, path: names.slice(0, i + 1).join("/") }));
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
    const marker = /^ {0,3}(`{3,}|~{3,})/.exec(line)?.[1];
    if (marker !== undefined) {
      if (fence === null) fence = marker;
      else if (marker.startsWith(fence[0] as string) && marker.length >= fence.length) fence = null;
      continue;
    }
    if (fence !== null) continue;
    const heading = atxHeading(line);
    if (!heading) continue;
    out.push({ ...heading, anchor: headingSlug(heading.text, seen) });
  }
  return out;
}
