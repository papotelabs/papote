// The words of Settings' frame (SettingsView.tsx): its name, the side list's label, and what it
// says with no workspace or no such page, as the other `*Strings.ts`: the shell's English catalogue
// for them, values put in by name (state/catalog.ts). The categories' own labels are categories.ts's.

import { catalogue } from "../../state/catalog";

const EN = {
  title: "Settings",
  loading: "Loading your workspaces…",
  failed: "Your workspaces could not be listed: {error}",
  noWorkspace: "There is no workspace yet, so no workspace settings.",
  home: "Go to Home",
  noPage: "There is no settings page “{category}”.",
  toDefault: "Go to This workspace",
} as const;

/** The text of `key`, with `{name}` put in from `values`. */
export const sv = catalogue(EN).t;
