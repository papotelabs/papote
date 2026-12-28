// Where the FileDialog opens (FileDialog.tsx's openAt), apart so the walk over its candidates is
// read alone: the caller's `value`, then its `start` folders in order, then the top.

import type { FsListResult } from "@bindings/FsListResult";
import { baseName, dirName, type FileBrowser, type Top } from "./fileBrowse";
import { browseErrorOf } from "./fileDialogWords";

/** What the top holds, for the breadcrumbs: the machine; for a plugin, one granted folder or several. */
export async function topOf(browser: FileBrowser): Promise<Top> {
  if (!browser.scoped) return { kind: "machine" };
  try {
    const r = await browser.list("", { hidden: false });
    return { kind: "roots", roots: r.path === "" ? r.entries.map((e) => e.name) : [r.path] };
  } catch {
    return { kind: "roots", roots: [] };
  }
}

/** What the dialog shows first: a folder listed, a file's folder with the file highlighted, or the top. */
export type OpenPlan =
  | { kind: "listed"; result: FsListResult }
  | { kind: "file"; folder: string; select: string }
  | { kind: "top" };

/**
 * Where a dialog opens: `value` (the choice it opens on) when it lists, or its folder with it
 * highlighted when it is a file; else the first of `starts` that lists, a start that is gone or
 * has become a file being passed over for the next; else the first start that is a file, in its
 * folder, as one start alone always did; else the top. Null once `current` is false: a newer
 * opening, or the person's own browsing, took over meanwhile.
 */
export async function openPlan(browser: FileBrowser, value: string, starts: readonly string[], hidden: boolean, current: () => boolean): Promise<OpenPlan | null> {
  let fileStart: OpenPlan | null = null;
  const candidates = [...(value === "" ? [] : [value]), ...starts.filter((s) => s !== value)];
  for (const [i, path] of candidates.entries()) {
    try {
      const result = await browser.list(path, { hidden });
      return current() ? { kind: "listed", result } : null;
    } catch (e) {
      if (!current()) return null;
      const folder = browseErrorOf(e).reason === "not-a-folder" ? dirName(path) : null;
      if (folder === null) continue;
      const plan: OpenPlan = { kind: "file", folder, select: baseName(path) };
      if (i === 0 && value !== "") return plan;
      fileStart ??= plan;
    }
  }
  return fileStart ?? { kind: "top" };
}
