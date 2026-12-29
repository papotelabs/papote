// What the file dialog (FileDialog.tsx) says of what it holds, apart from its drawing: an entry's
// icon, its title by what it picks, a failed listing and why Choose is off, in the person's words
// (fileStrings.ts). Pure.

import type { FsEntry } from "@bindings/FsEntry";
import { BrowseError, type ChooseWhy, type PickMode } from "./fileBrowse";
import { fcount, ft } from "./fileStrings";

/**
 * What the folder at `path` holds, in a few words: its folders alone when a folder is picked
 * ("12 folders"), else the kinds it has ("3 folders, 2 files", "2 files"). Nothing at the top (the
 * drives, the granted folders), nor for a kind it has none of.
 */
export function countsText(path: string, entries: readonly FsEntry[], mode: PickMode): string {
  if (path === "") return "";
  const folders = entries.filter((e) => e.kind === "folder").length;
  const files = mode === "folder" ? 0 : entries.length - folders;
  if (folders > 0 && files > 0) return ft("dialog.counts", { folders: fcount("dialog.folders", folders), files: fcount("dialog.files", files) });
  if (folders > 0) return fcount("dialog.folders", folders);
  return files > 0 ? fcount("dialog.files", files) : "";
}

/** The candidates a dialog opens at, after its value: `start` as a list, the empty ones left out. */
export function startsOf(start: string | readonly string[] | undefined): string[] {
  return (typeof start === "string" ? [start] : [...(start ?? [])]).filter((p) => p !== "");
}

/** The icon of a listed entry: a link wins over its kind. */
export function entryIcon(e: FsEntry): string {
  if (e.link === true) return "link";
  return e.kind === "folder" ? "folder" : "file";
}

/** The title key of a dialog for what it picks. */
export function titleKey(mode: string): "dialog.folder" | "dialog.file" | "dialog.any" {
  if (mode === "folder") return "dialog.folder";
  return mode === "file" ? "dialog.file" : "dialog.any";
}

/** A failure as the browser gives it, or anything else in words. */
export function browseErrorOf(error: unknown): BrowseError {
  if (error instanceof BrowseError) return error;
  return new BrowseError(null, error instanceof Error ? error.message : String(error));
}

/** Why a folder could not be listed, in the person's words. */
export function folderMessage(error: BrowseError): string {
  const r = error.reason;
  return r === null || r === "unreadable" ? error.message : ft(`error.${r}`);
}

/** Why Choose is off, in the person's words; null when there is nothing to say (no folder listed yet). */
export function whyText(why: ChooseWhy): string | null {
  if (typeof why === "object") return why.custom;
  switch (why) {
    case "read-only": return ft("dialog.readOnly");
    case "cannot": return ft("dialog.cannotChoose");
    case "need-file": return ft("dialog.needFile");
    case "need-entry": return ft("dialog.needEntry");
    case "none": return null;
  }
}
