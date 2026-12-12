// "Use this folder while I develop it" (wiki: Updates and distribution › Installing from a folder or
// a zip; build step 14): the picked folder becomes a saved Local folder source, so its plugins run
// from where they are and Reload on its row reads them again. No install plan is made: that is
// `plugin.sourceAdd { kind: "local-folder" }`, not `plugin.installPlan { mode: "develop" }`.

import { addSource, type AddOutcome } from "./sourceAddCalls";
import { sourcesState } from "./pluginSources";
import { toasts } from "./toasts";

const OWNER = {};

/** The folder's own name, the source's: its last segment, whichever slash the path uses. */
export function folderName(path: string): string {
  const parts = path.split(/[\\/]+/).filter((p) => p !== "");
  return parts.at(-1) ?? path;
}

/** Adds `path` as a saved local-folder source named after the folder; no badge. */
export function developFolder(path: string): Promise<AddOutcome> {
  const nameOf = (id: string) => sourcesState.sources.find((s) => s.id === id)?.name ?? id;
  return addSource({ kind: "local-folder", name: folderName(path), address: path }, nameOf);
}

/** The words of what adding came to, and its tone. */
export function developText(outcome: AddOutcome): { text: string; tone: "success" | "danger" } {
  switch (outcome.kind) {
    case "added":
      return { text: `${outcome.view.name} is now a Local folder source: its plugins run from the folder, and Reload reads them again.`, tone: "success" };
    case "refused":
      return { text: "text" in outcome.placed ? outcome.placed.text : "The folder was not added.", tone: "danger" };
    case "failed":
      return { text: outcome.text, tone: "danger" };
  }
}

/** Adds the folder and tells the person what came of it. */
export async function developFolderAndTell(path: string): Promise<AddOutcome> {
  const outcome = await developFolder(path);
  const { text, tone } = developText(outcome);
  toasts.pushView(OWNER, "develop-folder", "Plugins", { text, tone }, null);
  return outcome;
}
