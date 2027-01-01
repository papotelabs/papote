// Settings › Approval levels, kept as the person left it (state/kept.ts): the level shown is the
// address's (`?level=<id>`, none for the default level), brought back by keptPlace.ts when the page
// opens again, per scope: a workspace's levels, or the template's (this machine's).

import { keptRead, keptSignal, keptStore } from "../../state/kept";
import type { FormPlace } from "./formDrafts";
import type { KeptById } from "./keptPlace";

/** The address parameter naming the level shown. */
export const LEVEL_PARAM = "level";

const shownInWorkspace = keptStore("settings.levels.shown", "", keptRead.text(200), { scope: "workspace" });
const [shownInTemplate, setShownInTemplate] = keptSignal("settings.levels.shown.template", "", keptRead.text(200));

/** The level shown per scope, by {@link scopeId}: "" for the template, else the workspace's slug. */
export const levelShown: KeptById<string> = {
  get: (id) => (id === "" ? shownInTemplate() : shownInWorkspace.get(id)),
  set: (id, value) => { if (id === "") setShownInTemplate(value); else shownInWorkspace.set(id, value); },
};

/** The id of a level scope in {@link levelShown}: the workspace, or "" for the template. */
export const scopeId = (workspace: string | null): string => workspace ?? "";

/** Where a form of a level scope keeps its draft: in the workspace, or on this machine for the template. */
export const levelForm = (workspace: string | null, form: string): FormPlace => ({ workspace, form: `levels/${workspace === null ? "template/" : ""}${form}` });
