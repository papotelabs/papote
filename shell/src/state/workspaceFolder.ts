// Settings › This workspace › Folder: what the folder field sends (wiki: Plugin sandbox › The
// workspace folder and the data folders). Pure: the view and the tests share it; the request is
// passed in. The server checks the path (absolute, an existing folder) and its refusal is shown
// as it says; the new folder comes back as the workspace topic's patch, never from here.

import type { SettingsPatch } from "@bindings/SettingsPatch";
import type { HostOs } from "./unusable";

export type FolderOutcome =
  | { kind: "invalid"; error: string }
  | { kind: "unchanged" }
  | { kind: "saved"; folder: string | null }
  | { kind: "failed"; error: unknown };

/**
 * The patch for what the person typed (`draft` null: the field untouched, showing `saved`):
 * `{ folder: path }`, or null (nothing to send) when it is the saved folder, or an error when
 * the field is blank, untouched with no folder saved included.
 */
export function folderPatch(
  draft: string | null,
  saved: string | null,
): { ok: true; patch: SettingsPatch | null } | { ok: false; error: string } {
  const path = (draft ?? saved ?? "").trim();
  if (path === "") {
    const error = saved === null
      ? "Enter the folder's full path."
      : "Enter the folder's full path, or use Clear to remove it.";
    return { ok: false, error };
  }
  return { ok: true, patch: path === saved ? null : { folder: path } };
}

/**
 * What the field shows after a save until the topic's patch brings it: the folder just sent
 * (`""` once cleared), or undefined (show the snapshot) when the snapshot already has it.
 */
export function pendingAfterSave(folder: string | null, saved: string | null): string | undefined {
  return folder === saved ? undefined : (folder ?? "");
}

/** The field's text: what is typed, else the folder just saved, else the snapshot's. */
export function folderFieldText(draft: string | null, pending: string | undefined, saved: string | null): string {
  return draft ?? pending ?? saved ?? "";
}

/**
 * "Current folder": the folder just saved while the topic's patch is on its way (`""`, cleared:
 * null, shown as None), else the snapshot's.
 */
export function shownFolder(pending: string | undefined, saved: string | null): string | null {
  if (pending === undefined) return saved;
  return pending === "" ? null : pending;
}

/**
 * Clear: hidden while no folder is shown, disabled while a save waits for its patch (the
 * snapshot's folder is about to change: clearing it again would send a stale request).
 */
export function clearButton(pending: string | undefined, saved: string | null): "hidden" | "disabled" | "enabled" {
  if (shownFolder(pending, saved) === null) return "hidden";
  return pending === undefined ? "enabled" : "disabled";
}

/** Sends `settings.set` once, with the typed path or with `null` when `clear` is set. */
export async function saveFolder(
  workspace: string,
  draft: string | null,
  saved: string | null,
  clear: boolean,
  request: (workspace: string, patch: SettingsPatch) => Promise<unknown>,
): Promise<FolderOutcome> {
  let patch: SettingsPatch | null;
  if (clear) {
    patch = saved === null ? null : { folder: null };
  } else {
    const check = folderPatch(draft, saved);
    if (!check.ok) return { kind: "invalid", error: check.error };
    patch = check.patch;
  }
  if (patch === null) return { kind: "unchanged" };
  try {
    await request(workspace, patch);
    return { kind: "saved", folder: patch.folder ?? null };
  } catch (error) {
    return { kind: "failed", error };
  }
}

/** The folder field's example path, for the OS the shell runs on; a Unix one when it is not known. */
export function folderPlaceholder(os: HostOs | null): string {
  switch (os) {
    case "Windows":
      return String.raw`C:\Users\you\Projects\my-project`;
    case "macOS":
      return "/Users/you/projects/my-project";
    default:
      return "/home/you/projects/my-project";
  }
}
