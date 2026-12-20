// What the file dialog (FileDialog.tsx) says of what it holds, apart from its drawing: an entry's
// icon, its title by what it picks, a failed listing and why Choose is off, in the person's words
// (fileStrings.ts). Pure.

import type { FsEntry } from "@bindings/FsEntry";
import { BrowseError, type ChooseWhy } from "./fileBrowse";
import { ft } from "./fileStrings";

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
