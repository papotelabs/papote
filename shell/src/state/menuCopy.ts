// A `shell.menu` item with `copy` (wiki: Plugin manifest, "shell.menu"): it puts one of the
// place's facts on the clipboard, in the person's click, with no backend. `absolute` joins a
// workspace-relative `/` path to the workspace's folder, in the folder's own separators.

import type { MenuCopy } from "@bindings/MenuCopy";
import { copyWithGrant, type CopyFailure, type TextClipboard } from "../ui/lib/copy/copyModel";

/** `rel` (a `/` path inside the workspace) joined to `folder`, with the folder's separator. */
export function joinToFolder(folder: string, rel: string): string {
  const sep = folder.includes("\\") ? "\\" : "/";
  let end = folder.length;
  while (end > 0 && (folder[end - 1] === "/" || folder[end - 1] === "\\")) end--;
  const base = folder.slice(0, end);
  const tail = rel.split("/").filter((p) => p !== "").join(sep);
  if (tail === "") return base === "" ? folder : base;
  return `${base}${sep}${tail}`;
}

/**
 * The text a `copy` item puts on the clipboard from `context`, or why none: the fact missing or
 * not a string, or an absolute path asked of a workspace with no folder.
 */
export function menuCopyText(copy: MenuCopy, context: Readonly<Record<string, unknown>>, folder: string | null | undefined): { text: string } | { missing: string } {
  const value = context[copy.fact];
  if (typeof value !== "string") return { missing: `This item has no ${copy.fact} to copy.` };
  if (copy.absolute !== true) return { text: value };
  if (folder === null || folder === undefined || folder === "") return { missing: "This workspace has no folder: there is no full path to copy." };
  return { text: joinToFolder(folder, value) };
}

/**
 * Copies a `copy` item's fact, with the plugin's grant (`host`). Starts the write in the call, so
 * it must be called inside the person's click. Answers null when done, else why not.
 */
export async function runMenuCopy(
  copy: MenuCopy,
  context: Readonly<Record<string, unknown>>,
  folder: string | null | undefined,
  host: readonly string[] | undefined,
  clipboard: TextClipboard | undefined,
): Promise<CopyFailure | { code: "missing"; message: string } | null> {
  const got = menuCopyText(copy, context, folder);
  if ("missing" in got) return { code: "missing", message: got.missing };
  return copyWithGrant(host, got.text, clipboard);
}
