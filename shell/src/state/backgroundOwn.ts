// What the shell declares in the background tray by itself, from boot (main.tsx): the desktop
// app's update while it downloads, with how far it is. The other activities of the shell are
// declared where the work is done, with `trackBackground` (state/backgroundTrack.ts): detecting the
// providers, looking for a plugin's programs, installing a plugin. This module also declares again,
// on each new connection, what still runs: the server ends a connection's activities when it closes.

import type { UpdateState } from "@bindings/UpdateState";
import { createEffect, createRoot, untrack } from "solid-js";
import { bg } from "./backgroundStrings";
import { backgroundTracker, beginBackground, type BackgroundHandle, type OwnBackground } from "./backgroundTrack";
import { connection } from "./client";
import { updates } from "./updateClient";
import { sizeText } from "./updates";

/** What the tray shows of an update being downloaded. */
export interface DownloadActivity {
  version: string;
  label: string;
  /** `38 of 92 MB`, or `38 MB` when the size is not known. */
  detail: string;
  /** From 0 to 1; null when the size is not known. */
  progress: number | null;
}

/** The download the app's update state tells of; null when it downloads nothing. */
export function downloadActivity(state: UpdateState | undefined): DownloadActivity | null {
  if (state?.kind !== "downloading") return null;
  const total = state.total !== null && state.total > 0 ? state.total : null;
  const done = Math.max(0, state.done);
  return {
    version: state.version,
    label: bg("own.download", { version: state.version }),
    detail: sizeText(done, total),
    progress: total === null ? null : Math.min(1, done / total),
  };
}

/**
 * Keeps one activity in the tray while `state()` says an update downloads: begun with the
 * download, changed as it advances, ended when it ends (ready, cancelled, failed) or when another
 * version's begins. Reactive on `state`; for the calling owner's life.
 */
export function followDownload(
  state: () => UpdateState | undefined,
  begin: (label: string, options: OwnBackground) => BackgroundHandle = beginBackground,
): void {
  let handle: BackgroundHandle | null = null;
  let version: string | null = null;
  createEffect(() => {
    const next = downloadActivity(state());
    untrack(() => {
      if (next === null || next.version !== version) {
        handle?.end();
        handle = null;
        version = null;
      }
      if (next === null) return;
      if (handle === null) {
        version = next.version;
        handle = begin(next.label, { part: "app", detail: next.detail, ...(next.progress === null ? {} : { progress: next.progress }) });
        return;
      }
      handle.update({ detail: next.detail, progress: next.progress });
    });
  });
}

let started = false;

/** Starts the shell's own declarations; called once by main.tsx, before the connection opens. */
export function startOwnBackground(): void {
  if (started) return;
  started = true;
  connection.onReady(() => { backgroundTracker.redeclare(); });
  createRoot(() => {
    followDownload(() => updates.state.status?.state);
  });
}
