// The words the numeric-limit forms of Settings › This workspace share (LimitsForm.tsx: Claude Code,
// Commands, the per-turn cap), as the other `*Strings.ts`: the shell's English catalogue for them,
// values put in by name, numbers in the locale (state/catalog.ts). What differs per form (its
// title, fields, the line a failed save shows, when a change applies) is in that form's own;
// Saving… and Saved. are saveStatusStrings.ts's.

import { catalogue } from "../../state/catalog";

const EN = {
  range: "{min} to {max}. Default {default}.",
  rangeZero: "0 for {zero}, or {min} to {max}. Default: {default}.",
  unitZero: "{unit} ({zero})",
  reset: "Reset to default",
  resetLabel: "Reset to default: {field}",
  note: "Kept on this computer, in Papote's own database, not in {workspace}'s files in git. {applies}",
} as const;

export type LimitStringKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values`. */
export const lim = catalogue(EN).t;
