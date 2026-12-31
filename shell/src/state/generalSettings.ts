// Settings › General's "New workspaces go in", "Auto title" and "Automations" (wiki: Updates and
// distribution › Settings › General): `general.get` read when a card first shows and after a reconnect,
// `general.changed` (to every window, the sender included) followed live. The pure parts (what a save
// sends, what the field shows; state/autoTitle.ts for the auto title's) are apart from the store so
// the tests reach them. The server checks what is set; its words show.

import type { AgentModel } from "@bindings/AgentModel";
import type { GeneralSetParams } from "@bindings/GeneralSetParams";
import type { GeneralSettingsView } from "@bindings/GeneralSettingsView";
import { createSignal, untrack } from "solid-js";
import type { CountRange } from "../api/generalWire";
import { connection, messageOf } from "./client";
import { latestAnswer } from "./latest";

export type GeneralLoad = { status: "loading" } | { status: "ready"; view: GeneralSettingsView } | { status: "error"; message: string };

export type NewWorkspacesOutcome =
  | { kind: "invalid"; error: string }
  | { kind: "unchanged" }
  | { kind: "saved"; folder: string | null }
  | { kind: "failed"; message: string };

/**
 * The folder a commit sends for what is typed (`draft` null: untouched, so the saved folder): the
 * trimmed path, `null` when it is the saved one (nothing to send), or an error for a blank field.
 */
export function folderToSave(draft: string | null, saved: string | null): { ok: true; folder: string | null } | { ok: false; error: string } {
  const path = (draft ?? saved ?? "").trim();
  if (path === "") return { ok: false, error: "Enter the folder's full path, or use the default." };
  return { ok: true, folder: path === saved ? null : path };
}

/** The field's text: what was committed and refused, else the saved folder; empty (the placeholder shows the default) when none. */
export function fieldText(draft: string | null, saved: string | null): string {
  return draft ?? saved ?? "";
}

/** The field's placeholder: the default folder, or a hint when the server does not know the home folder. */
export function defaultPlaceholder(view: GeneralSettingsView | null): string {
  return view?.defaultNewWorkspacesFolder ?? "~/Papote";
}

/** Use default: unavailable while the default is already in force. */
export function canUseDefault(saved: string | null): boolean {
  return saved !== null;
}

/** Sends `general.set` once: the typed path, or `null` when `useDefault`. A refusal is returned as the server said it. */
export async function saveNewWorkspaces(
  draft: string | null,
  saved: string | null,
  useDefault: boolean,
  request: (newWorkspacesFolder: string | null) => Promise<unknown>,
): Promise<NewWorkspacesOutcome> {
  let folder: string | null;
  if (useDefault) {
    if (saved === null) return { kind: "unchanged" };
    folder = null;
  } else {
    const check = folderToSave(draft, saved);
    if (!check.ok) return { kind: "invalid", error: check.error };
    if (check.folder === null) return { kind: "unchanged" };
    folder = check.folder;
  }
  try {
    await request(folder);
    return { kind: "saved", folder };
  } catch (error: unknown) {
    return { kind: "failed", message: messageOf(error) };
  }
}

const [load, setLoad] = createSignal<GeneralLoad>({ status: "loading" });
export { load as generalLoad };

/** The settings as the server holds them now, or null until read. */
export const generalView = (): GeneralSettingsView | null => {
  const l = load();
  return l.status === "ready" ? l.view : null;
};

/** Each read, save and notification: an older answer never replaces a newer one. */
const generalAnswer = latestAnswer();

export async function loadGeneral(): Promise<void> {
  await generalAnswer.run(
    () => connection.request("general.get", {}),
    (view) => { setLoad({ status: "ready", view }); },
    (error) => { if (untrack(load).status !== "ready") setLoad({ status: "error", message: messageOf(error) }); },
  );
}

/** The `general.set` calls, in the order made: each is sent once the one before has answered. */
let setQueue: Promise<unknown> = Promise.resolve();

/**
 * `general.set` through the connection, with the fields to change alone (the others keep their
 * value). The view comes back as `general.changed` too. A refusal rejects and nothing changes.
 * Sent one at a time, so each answer's complete view holds every change made before it, and an
 * older one never replaces it.
 */
function setGeneral(patch: GeneralSetParams): Promise<GeneralSettingsView> {
  const run = setQueue.then(async () => {
    const view = await connection.request("general.set", patch);
    generalAnswer.supersede();
    setLoad({ status: "ready", view });
    return view;
  });
  setQueue = run.catch(() => undefined);
  return run;
}

/** "New workspaces go in"; `null` puts the default folder back. */
export function setNewWorkspacesFolder(newWorkspacesFolder: string | null): Promise<GeneralSettingsView> {
  return setGeneral({ newWorkspacesFolder });
}

/** Whether a model names new conversations, or null until the settings are read. */
export const autoTitle = (): boolean | null => generalView()?.autoTitle ?? null;

/** The model that writes the title, or null until the settings are read. */
export const autoTitleModel = (): AgentModel | null => generalView()?.autoTitleModel ?? null;

/** Turns the auto title on or off; `null` puts the default back (on). */
export function setAutoTitle(on: boolean | null): Promise<GeneralSettingsView> {
  return setGeneral({ autoTitle: on });
}

/** The model that writes the title: a tier or an exact model; `null` puts the default back (the `fast` tier). */
export function setAutoTitleModel(model: AgentModel | null): Promise<GeneralSettingsView> {
  return setGeneral({ autoTitleModel: model });
}

/** How many automated runs go on at once across Papote, 1 to 8; `null` puts the default back (2). */
export function setAutomationConcurrency(automationConcurrency: number | null): Promise<GeneralSettingsView> {
  return setGeneral({ automationConcurrency });
}

/** How many runs are kept of each automation, 1 to 50; `null` puts the default back (5). */
export function setAutomationRunsKept(automationRunsKept: number | null): Promise<GeneralSettingsView> {
  return setGeneral({ automationRunsKept });
}

/** The count a field's text names when it is a whole number of `range` (digits alone, spaces around them dropped); else null. */
export function countToSave(text: string, range: CountRange): number | null {
  const t = text.trim();
  if (!/^\d{1,9}$/.test(t)) return null;
  const n = Number(t);
  return n >= range.min && n <= range.max ? n : null;
}

let started = false;

/** Follows `general.changed` and reads again after a reconnect; reads now. Safe to call again (the card's mount). */
export function startGeneral(): void {
  if (!started) {
    started = true;
    connection.onGeneralChanged((view) => {
      generalAnswer.supersede();
      setLoad({ status: "ready", view });
    });
    connection.onReady(readAgain);
  }
  if (untrack(load).status !== "ready") void loadGeneral();
}

function readAgain(): void {
  void loadGeneral();
}
