// The words of Settings › This workspace's number fields (the per-turn cap, the Activity
// retention, the idle stop, and the limits of fieldLimits.ts) and their errors, by key, in one
// place (the shell has no i18n layer yet: wiki, UI component guidelines, "What exists").

import { catalogue } from "./catalog";

const EN = {
  "whole.empty": "Enter a number of {units}, {min} to {max}.",
  "whole.emptyOpen": "Enter a number of {units}.",
  "whole.notWhole": "Enter a whole number of {units}, {min} to {max}.",
  "whole.notWholeOpen": "Enter a whole number of {units}, {min} or more.",
  "whole.atLeast": "Enter at least {count} {unit}.",
  "whole.atMost": "Enter at most {count} {unit}.",
  "whole.zeroOr": "Enter 0 for {zero}, or a whole number of {units} from {min} to {max}.",
  "cost.empty": "Enter an amount in dollars.",
  "cost.notNegative": "Enter 0 or more; 0 means no cap.",
  "cost.tooSmall": "Enter at least $0.000001, or 0 for no cap.",
  "cost.notDecimal": "Enter an amount in dollars, such as 5.00.",
  "cost.tooLarge": "Enter an amount of at most {max} (0 for no cap).",
  "unit.step": "step",
  "unit.steps": "steps",
  "unit.day": "day",
  "unit.days": "days",
  "unit.entry": "entry",
  "unit.entries": "entries",
  "unit.minute": "minute",
  "unit.minutes": "minutes",
} as const;

/** The number fields' catalogue: `settingsFormWords.t(key, values)`. */
export const settingsFormWords = catalogue(EN);
