// The words of Settings › Workspace's own cards (ThisWorkspace.tsx, TurnCap.tsx,
// WorkspaceFolder.tsx, OwnFolderByDefault.tsx), as the other `*Strings.ts`: the shell's English catalogue for them, values
// put in by name, numbers in the locale, plurals by the locale's rules (state/catalog.ts). The
// shared Save, Saved. and the database note are limitStrings.ts's.

import { catalogue } from "../../state/catalog";

const EN = {
  // The per-turn cap
  "cap.title": "Per-turn cap",
  "cap.intro": "Stops a runaway turn early, whatever the monthly budget says. Either limit reached, the running call or tool finishes, then the turn pauses on a card.",
  "cap.steps": "Max steps per turn",
  "cap.stepsHint": "One step is one model call. 0 means no cap, the default.",
  "cap.stepsUnit.one": "step",
  "cap.stepsUnit.other": "steps",
  "cap.cost": "Max cost per turn",
  "cap.costLabel": "Max cost per turn, in dollars or percent of the plan's 5-hour window",
  "cap.costHint": "The turn's cost, agents it calls with {tool} included: dollars on a pay-per-token provider, percent of the plan's 5-hour window on a subscription. 5 means $5.00 or 5 % of the plan. 0 means no cap, the default.",
  "cap.costUnit": "$ or %",
  "cap.both": "{usd} or {plan} of the plan",
  "cap.reached": "When one is reached: {continue} allows another {steps} or {cost}; {stop} ends the turn.",
  "cap.reachedOne": "When it is reached: {continue} allows another {amount}; {stop} ends the turn.",
  "cap.reachedNone": "With both at 0 a turn runs uncapped and never pauses here. Enter a limit above 0 to cap it.",
  "cap.continue": "Continue once",
  "cap.stop": "Stop",
  "cap.stepsCount.one": "{count} step",
  "cap.stepsCount.other": "{count} steps",
  "cap.statusLead": "In the status bar:",
  "cap.noSteps": "no step limit",
  "cap.noCost": "no cost limit",
  "cap.status": "Per-turn cap: {steps} · {cost}",
  "cap.statusNone": "Per-turn cap: unlimited",
  "cap.statusTitle": "Papote: Settings › Workspace › Limits",
  "cap.failed": "The cap was not saved: {error}",
  "cap.applies": "A cloned repository cannot raise its own cap.",
  // The folder
  "folder.title": "Folder",
  "folder.intro": "Plugins that use the workspace folder need it set to start.",
  "folder.current": "Current folder",
  "folder.none": "None",
  "folder.path": "Folder path",
  "folder.clear": "Clear",
  "folder.clearTitle": "Clear the folder of {workspace}?",
  "folder.clearText": "{workspace} will no longer work in {folder}, and the plugins that need a folder stop until one is set. The files on disk are not touched: nothing is moved or deleted.",
  "folder.cleared": "Folder cleared.",
  "folder.unchanged": "Nothing to save: this is the folder in use.",
  // New conversations
  "ownFolder.section": "New conversations",
  "ownFolder.label": "Own working folder by default",
  "ownFolder.hint": "A new conversation starts in a folder of its own, so its changes don't mix with {workspace}'s folder. Each conversation can still switch it in the new-conversation form. Takes effect only when a plugin of {workspace} provides working folders.",
  "ownFolder.failed": "The setting was not saved: {message}",
} as const;

export type ThisWorkspaceKey = keyof typeof EN;

const words = catalogue(EN);
/** The text of `key`, with `{name}` put in from `values`. */
export const tw = words.t;
/** The text of `base`'s plural form for `count` (`{count}` is put in too). */
export const twCount = words.count;
