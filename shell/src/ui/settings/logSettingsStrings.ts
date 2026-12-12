// Settings › General › Logs' words (wiki: Log widget, "Settings: the cap is the person's"; mockup
// generic/log-settings.html), as editor/strings.ts: the shell's English catalogue for this card,
// values put in by name, numbers in the locale.

import { catalogue } from "../../state/catalog";

const EN = {
  title: "Logs",
  intro: "The output panes of Runner, Git, Tests and other plugins. Papote keeps the newest lines of each log in memory and drops the oldest past these limits; a plugin can keep the whole output on disk.",
  "lines.label": "Lines kept per log",
  "lines.hint": "{min} to {max}. A plugin can ask for fewer, never more.",
  "lines.unit": "lines",
  "lines.invalid": "Enter a number from {min} to {max}. Logs keep {current} lines until then.",
  "memory.label": "Memory per log",
  "memory.hint": "{min} to {max} MiB of text. The first limit reached drops the oldest lines.",
  "memory.option": "{n} MiB",
  "memory.default": "{n} MiB (default)",
  lowered: "Applied now: the open logs drop their oldest lines past the new limit, and say so at their top.",
  raised: "Applied now: the open logs keep what they hold and grow to the new limit.",
  unsaved: "Applied until Papote closes: this computer's storage refused to keep it.",
} as const;

export type LogSettingsKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values` (numbers in the locale). */
export const lt = catalogue(EN).t;
