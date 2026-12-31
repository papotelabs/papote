// The words of the settings that save at once (SaveStatus.tsx, state/fieldSaves.ts's toasts), as
// the other `*Strings.ts`: the shell's English catalogue for them.

import { catalogue } from "../../state/catalog";

const EN = {
  saving: "Saving…",
  saved: "Saved.",
  /** A toast's source line. */
  from: "Settings",
  /** A save for a workspace or plugin the page had left went wrong. */
  lost: "{field} was not saved in {workspace}: {reason}",
  lostPlugin: "{field} ({plugin}) was not saved in {workspace}: {reason}",
  /** The same for a setting of this Papote, in no workspace. */
  lostGeneral: "{field} was not saved: {reason}",
} as const;

export type SaveStatusKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values`. */
export const sst = catalogue(EN).t;
