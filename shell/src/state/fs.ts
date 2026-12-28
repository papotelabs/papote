// The file selector's browsers (wiki: File selector, "In the shell's library"): `fs.list` and
// `fs.stat` over the connection, for the library's FileDialog and PathField, which never see it.
// The shell's own use lists the whole machine the server runs on; a plugin's lists only its
// granted folders, the server scoping the call by the workspace and plugin given here, never by
// anything a view sends.

import type { FsErrorData } from "@bindings/FsErrorData";
import type { FsErrorReason } from "@bindings/FsErrorReason";
import { isRecord } from "../api/patch";
import { RpcFailure, codes } from "../api/rpc";
import { BrowseError, dirName, type FileBrowser } from "../ui/lib/fileBrowse";
import { readStored, writeStored } from "./browserStorage";
import { connection, messageOf } from "./client";
import { generalLoad, generalView } from "./generalSettings";

const REASONS: readonly FsErrorReason[] = ["denied", "not-found", "not-a-folder", "outside-grant", "no-roots", "unreadable"];

/** A `-32007`'s data when it reads as `FsErrorData`; null for anything else. */
export function fsErrorDataOf(data: unknown): FsErrorData | null {
  if (!isRecord(data)) return null;
  const reason = REASONS.find((r) => r === data.reason);
  if (reason === undefined) return null;
  return typeof data.message === "string" ? { reason, message: data.message } : { reason };
}

/** A failed call as the library reads it: the refusal's reason, or the failure in words. */
export function browseErrorOf(error: unknown): BrowseError {
  if (error instanceof RpcFailure && error.code === codes.fsRefused) {
    const data = fsErrorDataOf(error.data);
    if (data) return new BrowseError(data.reason, data.message ?? error.message);
  }
  return new BrowseError(null, messageOf(error));
}

/** Rejects with a BrowseError. */
async function wrapped<T>(call: Promise<T>): Promise<T> {
  try {
    return await call;
  } catch (e) {
    throw browseErrorOf(e);
  }
}

/** The shell's own browser: the whole machine (Settings › This workspace › Folder). */
export function shellBrowser(): FileBrowser {
  return {
    scoped: false,
    list: (path, { hidden }) => wrapped(connection.request("fs.list", { ...(path === "" ? {} : { path }), hidden })),
    stat: (path) => wrapped(connection.request("fs.stat", { path })),
  };
}

/** localStorage: the folder last chosen in one of the shell's own pickers, on this computer. */
export const PICKER_FOLDER_KEY = "papote.picker.folder";

/** A path worth keeping or opening at: some text, of a sane length. */
const keptPath = (path: string | null): path is string => path !== null && path.trim() !== "" && path.length <= 4096;

/**
 * The person's home folder: no call gives it, but the default folder for new workspaces is
 * `<home>/Papote` (`general.get`), so it is that folder's parent. Null until the settings are read
 * (`startGeneral`), or when the server knows no home folder.
 */
export function homeFolderOf(defaultNewWorkspacesFolder: string | null | undefined): string | null {
  const folder = defaultNewWorkspacesFolder ?? null;
  return keptPath(folder) ? dirName(folder) : null;
}

/**
 * Where a picker of the shell's own opens when it has no value (`start` of PathField and
 * FileDialog): the folder last chosen, then the home folder; the dialog falls back to the top when
 * neither lists. For `shellBrowser` only: a plugin's scoped picker is never given these.
 */
export function pickerStarts(): string[] {
  return [readStored(PICKER_FOLDER_KEY), homeFolderOf(generalView()?.defaultNewWorkspacesFolder)].filter(keptPath);
}

/**
 * Whether `pickerStarts` may still change: the settings that say where the home folder is are
 * being read (`startGeneral`). A picker opened meanwhile waits (`startPending`) until they are read
 * or could not be. Reactive.
 */
export function pickerStartsPending(): boolean {
  return generalLoad().status === "loading";
}

/** Keeps the folder chosen in a picker of the shell's own, for the next one to open at. */
export function rememberPickedFolder(path: string): void {
  if (keptPath(path)) writeStored(PICKER_FOLDER_KEY, path);
}

/** A plugin's browser: only the folders its grant in `workspace` gives it. */
export function pluginBrowser(workspace: string, plugin: string): FileBrowser {
  return {
    scoped: true,
    list: (path, { hidden }) => wrapped(connection.request("fs.list", { ...(path === "" ? {} : { path }), workspace, plugin, hidden })),
    stat: (path) => wrapped(connection.request("fs.stat", { path, workspace, plugin })),
  };
}
