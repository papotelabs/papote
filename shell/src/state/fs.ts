// The file selector's browsers (wiki: File selector, "In the shell's library"): `fs.list` and
// `fs.stat` over the connection, for the library's FileDialog and PathField, which never see it.
// The shell's own use lists the whole machine the server runs on; a plugin's lists only its
// granted folders, the server scoping the call by the workspace and plugin given here, never by
// anything a view sends.

import type { FsErrorData } from "@bindings/FsErrorData";
import type { FsErrorReason } from "@bindings/FsErrorReason";
import { isRecord } from "../api/patch";
import { RpcFailure, codes } from "../api/rpc";
import { BrowseError, type FileBrowser } from "../ui/lib/fileBrowse";
import { connection, messageOf } from "./client";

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

/** A plugin's browser: only the folders its grant in `workspace` gives it. */
export function pluginBrowser(workspace: string, plugin: string): FileBrowser {
  return {
    scoped: true,
    list: (path, { hidden }) => wrapped(connection.request("fs.list", { ...(path === "" ? {} : { path }), workspace, plugin, hidden })),
    stat: (path) => wrapped(connection.request("fs.stat", { path, workspace, plugin })),
  };
}
