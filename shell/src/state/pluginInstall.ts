// Installing a plugin from a folder or a zip (wiki: Updates and distribution › Installing from a
// folder or a zip): the plan being shown, and the calls. Views read these; none sees the socket.
//
// The plan is kept here, in memory, while the install view shows it: its id is "never stored,
// never in a URL" (InstallPlanId), so the view's address names no plan and a reload of the page
// asks to pick again. One plan at a time: picking again replaces it. The path picked is kept
// (`installPick`), so the view opened again reads its plan again.

import type { InstallRefusalData } from "@bindings/InstallRefusalData";
import type { PluginInstallPlanResult } from "@bindings/PluginInstallPlanResult";
import type { PluginInstallResult } from "@bindings/PluginInstallResult";
import type { PluginUninstallResult } from "@bindings/PluginUninstallResult";
import { createSignal } from "solid-js";
import { installRefusalOf } from "../api/installErrorData";
import { isRecord } from "../api/patch";
import { keptSignal } from "./kept";
import { bg } from "./backgroundStrings";
import { trackBackground } from "./backgroundTrack";
import { connection, messageOf, topics } from "./client";
import { forgetAssets } from "./pluginDetails";
import { bumpInstall } from "./reloadCount";
import type { Picked } from "./installStrings";

export type InstallState =
  | { status: "idle" }
  | { status: "planning"; path: string; picked: Picked }
  | { status: "ready"; path: string; picked: Picked; result: PluginInstallPlanResult; readAt: number }
  /** `refusal`: the server's reason when it gave one in full; else `message` says what failed. */
  | { status: "refused"; path: string; picked: Picked; refusal: InstallRefusalData | null; message: string };

const [state, setState] = createSignal<InstallState>({ status: "idle" });
/** Bumped by each pick, so an older plan's late answer never replaces a newer one. */
let ticket = 0;

/** The plan the install view shows. */
export const installState = state;

/** A folder or zip picked: where, and which. */
export interface InstallPick { path: string; picked: Picked }

function readPick(v: unknown): InstallPick | undefined {
  if (!isRecord(v) || typeof v.path !== "string" || v.path === "" || v.path.length > 4000) return undefined;
  return v.picked === "zip" || v.picked === "folder" ? { path: v.path, picked: v.picked } : undefined;
}
/**
 * The last folder or zip picked, kept on this machine (state/kept.ts) until it is installed or
 * given up: the view opened again reads its plan again. Never the plan, whose id is never stored.
 */
const [keptPick, setKeptPick] = keptSignal<InstallPick | null>("settings.install.picked", null, readPick);
export const installPick = keptPick;

/** The pick is done with: installed, or the person went back from it. */
export function dropInstallPick(): void {
  setKeptPick(null);
}

/**
 * Reads the folder or zip at `path` and keeps the plan, or why it was refused. A folder is
 * installed as a copy: "Use this folder while I develop it" is not built.
 */
export async function prepareInstall(path: string, picked: Picked): Promise<void> {
  ticket += 1;
  const mine = ticket;
  setKeptPick({ path, picked });
  setState({ status: "planning", path, picked });
  try {
    const result = await connection.request("plugin.installPlan", { path, mode: "copy" });
    if (mine === ticket) setState({ status: "ready", path, picked, result, readAt: Date.now() });
  } catch (error: unknown) {
    if (mine === ticket) setState({ status: "refused", path, picked, refusal: installRefusalOf(error), message: messageOf(error) });
  }
}

/** The plan shown has expired (its time passed, or the server said `plan-expired`). */
export function expireInstall(): void {
  const s = state();
  if (s.status !== "ready" && s.status !== "planning") return;
  ticket += 1;
  setState({ status: "refused", path: s.path, picked: s.picked, refusal: { reason: "plan-expired" }, message: "" });
}

/** The plan is done with (installed, or the view left). */
export function forgetInstall(): void {
  ticket += 1;
  setState({ status: "idle" });
}

/** Installs exactly the plan shown; told in the status bar's tray while it lasts (Update all goes on after its dialog closed). */
export function installPlan(planId: string): Promise<PluginInstallResult> {
  return trackBackground(bg("own.install"), () => connection.request("plugin.install", { planId }));
}

/** Puts back the version the last install replaced. */
export function undoInstall(plugin: string): Promise<PluginInstallResult> {
  return connection.request("plugin.undoInstall", { plugin });
}

/** Removes an installed plugin from disk; refused `in-use` while workspaces have it added. */
export function uninstallPlugin(plugin: string): Promise<PluginUninstallResult> {
  return connection.request("plugin.uninstall", { plugin });
}

/** A workspace's plugins topic, `workspace/<slug>/plugins`. */
export const PLUGINS_TOPIC = /^workspace\/[^/]+\/plugins$/;

/**
 * An installed plugin changed, in this window or another: every plugins snapshot is read again
 * (a plugin no workspace has added gets no patch), and its store page and images too.
 */
export function installedChanged(plugin: string): void {
  topics.refresh((topic) => PLUGINS_TOPIC.test(topic));
  forgetAssets(plugin);
  bumpInstall(plugin);
}
connection.onPluginInstalledChanged(({ plugin }) => { installedChanged(plugin); });
