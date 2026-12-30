// What follows an install or an Undo (wiki: Installing from a folder or a zip; Plugin updates):
// a toast saying what is installed now, with **Undo** when a version was replaced and kept; and,
// where the plugin is added, what the new version asks for beyond the grant there, confirmed
// with `plugin.grantNew` as after a Reload (GrantNewDialog, mounted by InstallGrantsHost).
//
// Kept here, not in the install view: the toast outlives the view (the person lands on the store
// page), and its Undo can ask for grants of its own.

import type { PluginInstallResult } from "@bindings/PluginInstallResult";
import { createSignal } from "solid-js";
import { installRefusalOf } from "../api/installErrorData";
import { messageOf, workspaces } from "./client";
import type { AddOutcome } from "./installAdd";
import { heldBackText, installedText, refusalText, undoable, withSentence } from "./installStrings";
import { undoInstall } from "./pluginInstall";
import { newGrantsOfResult, type NewGrant } from "./pluginReload";
import { six } from "./sourceInstallStrings";
import { toasts } from "./toasts";

/** The owner of the install toasts; each plugin's replaces its last. */
const OWNER = {};

const [grants, setGrants] = createSignal<readonly NewGrant[]>([]);
const [asking, setAsking] = createSignal(false);
/** Names by plugin id, for the grant confirmation's sentences. */
const names = new Map<string, string>();

/** What the last install or Undo asks for beyond the grants, not granted yet. */
export const installGrants = grants;
/** The grant confirmation is open. */
export const askingGrants = asking;

/** The name the grant confirmation uses for `plugin`. */
export function rememberName(plugin: string, name: string): void {
  names.set(plugin, name);
}

export function installedName(plugin: string): string {
  return names.get(plugin) ?? plugin;
}

/** The confirmation closed: what is left is what it did not grant. */
export function grantsAnswered(left: readonly NewGrant[]): void {
  setGrants(left);
  setAsking(false);
}

function workspaceName(slug: string): string {
  return workspaces.list.find((w) => w.slug === slug)?.name ?? slug;
}

/** Asks for what `result` says is new, after what is still waiting from earlier (Update all too). */
export function askFor(result: PluginInstallResult): void {
  const fresh = newGrantsOfResult(result);
  if (fresh.length === 0) return;
  setGrants([...grants().filter((g) => g.plugin !== result.plugin), ...fresh]);
  setAsking(true);
}

/** What the toast after an install says beyond the install itself. */
export interface AfterInstall {
  /** Install and add (D6): the workspace's name and how the add went; null: Install alone. */
  add?: { workspaceName: string; outcome: AddOutcome } | null;
  /** "Open its page" on a new install's toast (an install from a source); left out: none. */
  openPage?: () => void;
}

/** The toast's text: the install, then the add when one was asked. */
function toastText(result: PluginInstallResult, name: string, replaced: string | null, add: AfterInstall["add"]): { text: string; tone: "success" | "danger"; cause?: string } {
  const workspace = add?.workspaceName ?? "";
  switch (add?.outcome.kind) {
    case "added":
      return { text: six("toast.added", { name, version: result.version, workspace }), tone: "success" };
    case "failed":
      return { text: six("toast.addFailed", { name, version: result.version, workspace, message: add.outcome.message }), tone: "danger", cause: add.outcome.message };
    case "ask":
      // The Add dialog asks next: no "add it from its page".
      return { text: six("toast.installedAsk", { name, version: result.version }), tone: "success" };
    default:
      return { text: installedText(name, result.version, result.kind, replaced), tone: "success" };
  }
}

/**
 * `plugin.install` answered: say so, with Undo when it replaced a version (`replaced`), else
 * "Open its page" when asked, and ask for any new permissions where the plugin is added.
 */
export function afterInstall(result: PluginInstallResult, name: string, replaced: string | null, more: AfterInstall = {}): void {
  rememberName(result.plugin, name);
  askFor(result);
  const shown = toastText(result, name, replaced, more.add);
  const text = withSentence(shown.text, heldBackText(result.heldBack, workspaceName));
  const tone = shown.tone;
  const undo = undoable(result.kind) ? () => { void undoLast(result.plugin, name); } : null;
  const open = more.openPage;
  const action = undo ? { label: "Undo", run: undo } : toastOpen(open);
  toasts.pushView(OWNER, result.plugin, name, action ? { text, tone, action: { label: action.label } } : { text, tone }, action?.run ?? null);
}

/** The toast's "Open its page" action, when a page was offered. */
function toastOpen(open: (() => void) | undefined): { label: string; run: () => void } | null {
  return open ? { label: six("toast.openPage"), run: open } : null;
}

/** Undo from the toast: the version replaced back, or why not. */
export async function undoLast(plugin: string, name: string): Promise<void> {
  try {
    const result = await undoInstall(plugin);
    askFor(result);
    const text = withSentence(installedText(name, result.version, null, null), heldBackText(result.heldBack, workspaceName));
    toasts.pushView(OWNER, plugin, name, { text, tone: "success" }, null);
  } catch (error: unknown) {
    const refusal = installRefusalOf(error);
    const text = refusal ? refusalText(refusal, { picked: null, nameOf: () => name, workspaceName }) : `Undo failed: ${messageOf(error)}`;
    // A refusal says why itself; any other failure has a cause to look into.
    toasts.pushView(OWNER, plugin, name, refusal ? { text, tone: "danger" } : { text, tone: "danger", cause: messageOf(error) }, null);
  }
}
