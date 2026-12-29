// A plugin's granted programs in a workspace (wiki: Plugin sandbox › As built: Detect again):
// `plugin.detectPrograms` finds them again on PATH and checks each version, and the answer is
// kept here, so the store page's list and the missing-program toast's Detect again show the same.
// Pure helpers say how a program stands.

import type { ProgramCheck } from "@bindings/ProgramCheck";
import type { ProgramPermissions } from "@bindings/ProgramPermissions";
import type { ProgramState } from "@bindings/ProgramState";
import { createStore } from "solid-js/store";
import { bg } from "./backgroundStrings";
import { trackBackground } from "./backgroundTrack";
import { connection } from "./client";
import { pl, type PluginLifeKey } from "./pluginLifeStrings";

interface Detected {
  checks: ProgramCheck[];
  /** When, in ms since the epoch. */
  at: number;
}

const [detected, setDetected] = createStore<Record<string, Detected | undefined>>({});

const keyOf = (workspace: string, plugin: string) => `${workspace}\n${plugin}`;

/** Detect again: answers the programs as found now, and keeps them for the page. */
export async function detectPrograms(workspace: string, plugin: string): Promise<ProgramCheck[]> {
  // Each program is run for its version: told in the status bar's tray while it lasts.
  const result = await trackBackground(bg("own.detectPrograms"), () => connection.request("plugin.detectPrograms", { workspace, plugin }), { workspace });
  setDetected(keyOf(workspace, plugin), { checks: result.programs, at: Date.now() });
  return result.programs;
}

/** The last Detect again of this plugin in this workspace, this session; undefined if none. */
export function lastDetected(workspace: string, plugin: string): Detected | undefined {
  return detected[keyOf(workspace, plugin)];
}

/** How a state reads: its badge, its tone, and the line under the path. */
export interface ProgramLook {
  badge: string;
  tone: "success" | "danger" | "warning" | "neutral";
  /** The row's frame: `bad` (missing), `warn` (wrong version), none. */
  frame: "bad" | "warn" | null;
  /** Said after the path and version; null when nothing more is to be said. */
  note: string | null;
}

const LOOKS: Record<ProgramState, { badge: PluginLifeKey; tone: ProgramLook["tone"]; frame: ProgramLook["frame"]; note: PluginLifeKey | null }> = {
  found: { badge: "prog.found", tone: "success", frame: null, note: null },
  missing: { badge: "prog.missing", tone: "danger", frame: "bad", note: "prog.missingMeta" },
  "too-old": { badge: "prog.tooOld", tone: "warning", frame: "warn", note: "prog.tooOldMeta" },
  "too-new": { badge: "prog.tooNew", tone: "warning", frame: "warn", note: "prog.tooNewMeta" },
  "unknown-version": { badge: "prog.unknownVersion", tone: "neutral", frame: null, note: "prog.unknownMeta" },
};

/** The name of a manifest entry such as `git>=2.38`: what comes before any of `<>=^~`. */
export function programName(entry: string): string {
  const at = entry.search(/[<>=^~]/);
  return (at < 0 ? entry : entry.slice(0, at)).trim();
}

/** The optional programs: those under `detect` and not under `always`, by name. */
export function optionalPrograms(programs: Pick<ProgramPermissions, "always" | "detect"> | undefined): string[] {
  if (!programs) return [];
  const always = new Set(programs.always.map(programName));
  return programs.detect.map(programName).filter((n) => n !== "" && !always.has(n));
}

/** `optional`: a missing program the plugin works without is not an error. */
export function programLook(state: ProgramState, optional = false): ProgramLook {
  if (optional && state === "missing") {
    return { badge: pl("prog.notInstalled"), tone: "neutral", frame: null, note: pl("prog.optionalMeta") };
  }
  const l = LOOKS[state];
  return { badge: pl(l.badge), tone: l.tone, frame: l.frame, note: l.note === null ? null : pl(l.note) };
}
