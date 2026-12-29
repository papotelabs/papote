// The shell's own background activities: what it does for more than a moment that no screen shows
// (a download, a detection, an install) is declared here, and the tray at the end of the status
// bar tells the person (ui/frame/BackgroundTray.tsx). Declaring never breaks the work: a refused
// or failed declaration shows nothing, and nothing here throws (api/backgroundTracker.ts).
//
//   const programs = await trackBackground(bg("own.detectPrograms"), () => request(…), { workspace });
//
//   const download = beginBackground(label, { part: "app", progress: 0 });
//   download.update({ progress: 0.4 });
//   download.end();
//
// Declare only what the server does not declare itself (a plugin compiled or started, a clone, a
// source check, a plugin download, the browser starting, a compaction, an automation's run), or
// the tray lists it twice.

import type { BackgroundBeginParams } from "@bindings/BackgroundBeginParams";
import type { BackgroundClientPart } from "@bindings/BackgroundClientPart";
import type { BackgroundEstimate } from "@bindings/BackgroundEstimate";
import { BackgroundTracker, type BackgroundHandle } from "../api/backgroundTracker";
import { connection } from "./client";

export type { BackgroundChange, BackgroundHandle } from "../api/backgroundTracker";

/** What is known of one of the shell's activities as it begins. */
export interface OwnBackground {
  /** The workspace it belongs to: shown only there. Absent or null: shown in every workspace. */
  workspace?: string | null;
  /** `app` for the desktop app's own work (its update downloading); the shell's otherwise. */
  part?: BackgroundClientPart;
  detail?: string;
  estimate?: BackgroundEstimate;
  /** From 0 to 1. */
  progress?: number;
}

/** The tracker of everything this window declares: the shell's own and its plugin views'. */
export const backgroundTracker = new BackgroundTracker({
  begin: (params) => connection.request("background.begin", params),
  update: (params) => connection.request("background.update", params),
  end: (params) => connection.request("background.end", params),
});

function paramsOf(label: string, options: OwnBackground): BackgroundBeginParams {
  const { workspace, part, detail, estimate, progress } = options;
  return {
    label,
    ...(typeof workspace === "string" ? { workspace } : {}),
    ...(part === undefined ? {} : { part }),
    ...(detail === undefined ? {} : { detail }),
    ...(estimate === undefined ? {} : { estimate }),
    ...(progress === undefined ? {} : { progress }),
  };
}

/** Declares an activity of the shell's; it shows until the handle's `end()`. Never throws. */
export function beginBackground(label: string, options: OwnBackground = {}): BackgroundHandle {
  return backgroundTracker.begin(paramsOf(label, options));
}

/**
 * Runs `work` with the activity declared while it runs, ended when it settles, whichever way; its
 * result or its error is passed on untouched.
 */
export function trackBackground<T>(label: string, work: (handle: BackgroundHandle) => Promise<T> | T, options: OwnBackground = {}): Promise<T> {
  return backgroundTracker.track(paramsOf(label, options), work);
}
