// The words of the New workspace dialog's starter plugins (ui/workspace/StarterPicker.tsx,
// StarterAsks.tsx, StarterResult.tsx), by key, in one place (the shell has no i18n layer yet: wiki,
// UI component guidelines, "What exists"). Nothing is concatenated.

import { fill } from "./catalog";

const EN = {
  "legend": "Start with",
  "dashboard.name": "Dashboard",
  "dashboard.line": "A page of notes, todos and where the workspace's conversations stand.",
  "files.name": "Files",
  "files.line": "Browse and edit the files in the folder.",
  "git.name": "Git",
  "git.line": "See what changed in the folder, and its history.",
  "terminal.name": "Terminal",
  "terminal.line": "Open a command line on this computer.",
  "row.checking": "Checking…",
  "row.needsFolder": "Needs a folder: choose one above.",
  "row.missing": "Not installed in this Papote.",
  "row.unreadable": "Could not be checked, so it is left out.",
  "row.needsOthers": "Needs other plugins: add it later from the Marketplace.",
  "continue": "Continue",
  "checking": "Checking…",
  "asks.heading": "What these plugins ask for",
  "asks.body": "Creating the workspace grants what is ticked below at once, in {workspace} only. What you leave unticked is asked for, or refused, by the agent's approval level when a tool needs it.",
  "asks.back": "Back",
  "asks.create": "Create and add",
  "asks.adding": "Adding {plugin}…",
  "result.created": "{name} was created.",
  "result.notAdded": "These plugins were not added:",
  "result.failed": "{plugin}: {message}",
  "result.changed": "{plugin} now asks for something else. Check what it asks below, then retry.",
  "result.noFolder": "{plugin} needs the workspace's folder, which is not set. Set one in the workspace's settings, then add it from the Marketplace.",
  "result.cantStart": "{plugin} can't start on this computer.",
  "result.needsOthers": "{plugin} now needs other plugins too. Add it from the Marketplace.",
  "result.retry": "Retry",
  "result.retrying": "Retrying…",
  "result.open": "Open workspace",
} as const;

export type StarterStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function stt(key: StarterStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}
