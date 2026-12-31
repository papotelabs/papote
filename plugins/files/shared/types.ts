// What the Files tab's handlers answer (backend/src/browse.rs), and the checks the view runs on
// each answer: a backend of another version may answer another shape.

import { IMAGE_MIME_TYPES, MAX_IMAGE_BYTES, MAX_PDF_BYTES, type ImageMime } from "@papote/plugin";
import { isObject } from "../views/util.ts";
import { COMMANDS, MENU_ITEMS } from "./ids.ts";

/** Why an entry is dimmed: one of the `exclude` globs, or a `.gitignore` (decision 12). */
export type Excluded = "exclude" | "gitignore";

/** One entry of a folder. `size` in bytes, for files only. */
export interface Entry {
  name: string;
  dir: boolean;
  size?: number;
  excluded?: Excluded;
}

/** `tree.list { path }`: a folder's entries, folders first; `more` were left out. */
export interface Listing {
  path: string;
  entries: Entry[];
  more?: number;
}

/** `file.info { path }`: what the tab needs before it opens a file. */
export interface FileInfo {
  path: string;
  size: number;
  binary: boolean;
  /** What a binary file is (`PNG image`), from its first bytes. */
  type?: string;
  /** The editor's size limit in megabytes (a file over it is not shown). */
  maxOpenMB: number;
  /** An image `ui-image` draws, from its first bytes (an SVG too, which is text): `file.image` gives its bytes. */
  image?: boolean;
  /** The image's type; only with `image`. */
  mime?: ImageMime;
  /**
   * The file's version (as `editor.version`), given for an image within `MAX_IMAGE_BYTES` and a PDF
   * within `MAX_PDF_BYTES`: `ui-image`'s or `ui-pdf`'s `rev`.
   */
  version?: string;
  /** A PDF document `ui-pdf` draws, from its first bytes (`%PDF-`): `file.pdf` gives its bytes. */
  pdf?: boolean;
}

/** The handler `ui-image` calls with `{ path }`: `{ path, mime, data, size, version, width?, height? }`. */
export const IMAGE_SOURCE = "file.image";

/** The handler `ui-pdf` calls with `{ path, offset, length }`: `{ data, size }`, a slice of the file. */
export const PDF_SOURCE = "file.pdf";

/** `file.info` of a folder (a `file:` link may name one). */
export interface FolderInfo {
  path: string;
  dir: true;
}

/** The handler prefix `ui-code-editor` calls: `editor.open`, `editor.read`, `editor.save`. */
export const EDITOR_SOURCE = "editor";

/** `files.find { query, limit?, fresh? }`: the best names first; `line` from a `name:12` query. */
export interface Found {
  files: { path: string; line?: number }[];
  total: number;
}

/** One file of `search.run`: its matching lines counted. */
export interface SearchCount {
  path: string;
  count: number;
}

/** `search.run { query, regex?, caseSensitive? }`: counts per file first (the agent's search). */
export interface SearchRun {
  files: SearchCount[];
  matches: number;
  moreFiles?: number;
  /** The search stopped at its time limit: what was found until then. */
  partial?: boolean;
  /** What searched: `"rg"`, or `"files (without rg: <why>)"`. */
  searchedWith?: string;
}

/** A UTF-16 range of a text, `from` included and `to` excluded. */
export type TextRange = [number, number];

/** A line of `search.file`. */
export interface SearchLine {
  line: number;
  text: string;
  /** Its matches as UTF-16 columns of `text`, in order; none when absent (an older backend). */
  ranges?: TextRange[];
}

/** `search.file { path, query, … }`: the matching lines of one file; `more` not listed. */
export interface SearchFile {
  path: string;
  total: number;
  matches: SearchLine[];
  more?: number;
}

/** The items of an editor tab's menu (`files.editor-tab`), by their manifest id. */
export const TAB_ACTIONS = ["tab-close", "tab-close-others", "tab-close-right", "tab-save", "tab-reveal"] as const;
export type TabAction = (typeof TAB_ACTIONS)[number];

/** What the backend's `view.event` `action` asks the tab to do (a menu item, a command). */
export interface Action {
  action: "open" | "new-file" | "new-folder" | "copy" | "paste" | "rename" | "delete" | "quick-open" | "search-files" | "go-to-symbol" | "go-back" | "go-forward" | "format-document" | "rename-symbol" | "quick-fix" | TabAction;
  path?: string;
}

const isCount = (v: unknown): v is number => Number.isInteger(v) && (v as number) >= 0;

export function isEntry(v: unknown): v is Entry {
  return (
    isObject(v) &&
    typeof v.name === "string" &&
    v.name !== "" &&
    !v.name.includes("/") &&
    typeof v.dir === "boolean" &&
    (v.size === undefined || isCount(v.size)) &&
    (v.excluded === undefined || v.excluded === "exclude" || v.excluded === "gitignore")
  );
}

/** `file.create`, `folder.create` and `file.copy`'s answer: the path made. */
export const isMade = (v: unknown): v is { path: string } => isObject(v) && typeof v.path === "string" && v.path !== "";

/** `file.rename`'s answer. */
export const isRenamed = (v: unknown): v is { from: string; to: string } => isObject(v) && typeof v.from === "string" && typeof v.to === "string" && v.to !== "";

export function isListing(v: unknown): v is Listing {
  return isObject(v) && typeof v.path === "string" && Array.isArray(v.entries) && v.entries.every(isEntry) && (v.more === undefined || isCount(v.more));
}

const MIMES: ReadonlySet<unknown> = new Set(IMAGE_MIME_TYPES);
/** A version as the backend writes it: hex digits (12 today), never long. */
const VERSION = /^[0-9a-f]{1,64}$/;

export function isFileInfo(v: unknown): v is FileInfo {
  return (
    isObject(v) &&
    typeof v.path === "string" &&
    isCount(v.size) &&
    typeof v.binary === "boolean" &&
    (v.type === undefined || typeof v.type === "string") &&
    isCount(v.maxOpenMB) &&
    (v.image === undefined || typeof v.image === "boolean") &&
    (v.mime === undefined || (v.image === true && MIMES.has(v.mime))) &&
    (v.version === undefined || (typeof v.version === "string" && VERSION.test(v.version))) &&
    (v.pdf === undefined || typeof v.pdf === "boolean")
  );
}

/** A PDF the pane shows: within `MAX_PDF_BYTES`, with its version. */
export type PdfInfo = FileInfo & { pdf: true; version: string };

export function isShownPdf(info: FileInfo): info is PdfInfo {
  return info.pdf === true && info.version !== undefined && info.size <= MAX_PDF_BYTES;
}

/** A PDF too large to show (over `MAX_PDF_BYTES`). */
export const isPdfTooLarge = (info: FileInfo): boolean => info.pdf === true && info.size > MAX_PDF_BYTES;

/** A file the pane previews: an image of a known type within `MAX_IMAGE_BYTES`, with its version. */
export type PreviewInfo = FileInfo & { image: true; mime: ImageMime; version: string };

export function isPreviewable(info: FileInfo): info is PreviewInfo {
  return info.image === true && info.mime !== undefined && info.version !== undefined && info.size <= MAX_IMAGE_BYTES;
}

/** An image too large to preview (over `MAX_IMAGE_BYTES`). */
export const isImageTooLarge = (info: FileInfo): boolean => info.image === true && info.mime !== undefined && info.size > MAX_IMAGE_BYTES;

export function isFolderInfo(v: unknown): v is FolderInfo {
  return isObject(v) && typeof v.path === "string" && v.dir === true;
}

const isRelPath = (v: unknown): v is string => typeof v === "string" && v !== "" && !v.startsWith("/");

export function isFound(v: unknown): v is Found {
  return (
    isObject(v) &&
    isCount(v.total) &&
    Array.isArray(v.files) &&
    v.files.every((f) => isObject(f) && isRelPath(f.path) && (f.line === undefined || isCount(f.line)))
  );
}

export function isSearchRun(v: unknown): v is SearchRun {
  return (
    isObject(v) &&
    isCount(v.matches) &&
    (v.moreFiles === undefined || isCount(v.moreFiles)) &&
    (v.partial === undefined || typeof v.partial === "boolean") &&
    (v.searchedWith === undefined || typeof v.searchedWith === "string") &&
    Array.isArray(v.files) &&
    v.files.every((f) => isObject(f) && isRelPath(f.path) && isCount(f.count))
  );
}

export function isSearchFile(v: unknown): v is SearchFile {
  return (
    isObject(v) &&
    typeof v.path === "string" &&
    isCount(v.total) &&
    (v.more === undefined || isCount(v.more)) &&
    Array.isArray(v.matches) &&
    v.matches.every((m) => isObject(m) && isCount(m.line) && typeof m.text === "string" && (m.ranges === undefined || isRanges(m.ranges)))
  );
}

/** A list of `[from, to]` pairs of counts; their order and bounds are the row's to check (searchLabel.ts). */
function isRanges(v: unknown): v is TextRange[] {
  return Array.isArray(v) && v.every((r) => Array.isArray(r) && r.length === 2 && isCount(r[0]) && isCount(r[1]));
}

const ACTIONS: ReadonlySet<string> = new Set<string>([...MENU_ITEMS, ...COMMANDS]);

export function isAction(v: unknown): v is Action {
  return (
    isObject(v) &&
    typeof v.action === "string" &&
    ACTIONS.has(v.action) &&
    (v.path === undefined || typeof v.path === "string")
  );
}
