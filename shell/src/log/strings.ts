// The log widget's words, by key: the shell has no i18n layer yet (wiki: UI component guidelines,
// "What exists"), so this is its English catalogue, as editor/strings.ts. Counts choose their form
// with `Intl.PluralRules` and are formatted with `Intl.NumberFormat`, never concatenated.

const EN = {
  "log.invalid": "This log cannot be shown: {missing} is required.",
  "log.tools": "Log tools",
  "log.follow": "Follow the newest line (End)",
  "log.following": "Following the newest line (End)",
  "log.copy": "Copy the selection, or all shown lines",
  "log.empty": "No output yet",
  "log.noMatch": "No line matches the filter",
  "log.cut": " … {count} more characters",
  "log.prefix.error": "Error: ",
  "log.prefix.warn": "Warning: ",
  "log.jump": "Jump to latest (End)",
  "log.jumpShort": "↓ Jump to latest",
  "say.following": "Following the log",
  "say.stopped": "Stopped following",
  "say.lost": "The lines you were reading were dropped; showing the oldest line held.",
  "log.labelFiltered": "{label}, filtered: {shown}",
  "log.filter": "Filter lines",
  "log.filterInvalid": "Invalid regular expression: only the levels filter",
  "log.filterOptions": "Filter options",
  "log.levels": "Levels",
  "level.error": "Errors",
  "level.warn": "Warnings",
  "level.info": "Info",
  "level.debug": "Debug",
  "level.trace": "Trace",
  "log.clearFilter": "Clear the filter",
  "log.find": "Find (Ctrl F)",
  "log.findFiltered": "Find (Ctrl F) · searches the shown lines only",
  "log.time": "Time",
  "log.elapsed": "Elapsed",
  "log.time.off": "Timestamps: off. Click for the time of day",
  "log.time.time": "Timestamps: time of day. Click for elapsed",
  "log.time.elapsed": "Timestamps: elapsed. Click to hide them",
  "log.wrap": "Wrap long lines",
  "log.more": "More log tools",
  "menu.log": "Log",
  "menu.copy": "Copy",
  "menu.copyAll": "Copy all",
  "menu.selectAll": "Select all",
  "menu.copyLine": "Copy line",
  "menu.openLink": "Open link",
  "menu.copyLink": "Copy link",
  "menu.timestamps": "Timestamps",
  "menu.time.off": "Off",
  "menu.time.time": "Time of day",
  "menu.time.elapsed": "Elapsed",
  "menu.links": "Links on line {line}",
  "menu.levelCount": "{glyph} {level} ({count})",
  "find.region": "Find in the log",
  "find.query": "Find",
  "find.caseSensitive": "Match case",
  "find.wholeWord": "Whole word",
  "find.regexp": "Regular expression",
  "find.previous": "Previous match (Shift Enter, Shift F3)",
  "find.next": "Next match (Enter, F3)",
  "find.close": "Close find (Esc)",
  "find.invalid": "Invalid regular expression",
  "find.none": "No matches",
  "find.count": "{current} of {total}",
  "link.url": "{href} · opens in your browser, outside Papote",
  "link.path": "Open {path}",
  "link.pathLine": "Open {path} at line {line}",
  "say.linkFailed": "The link could not be opened.",
  "say.noLink": "No link on this line",
  "say.summary": "{lines}, {errors}",
} as const;

const PLURAL = {
  "log.dropped": { one: "{count} earlier line was dropped", other: "{count} earlier lines were dropped" },
  "log.jumpCount": { one: "↓ Jump to latest · {count} new line", other: "↓ Jump to latest · {count} new lines" },
  "log.jumpLabel": { one: "Jump to latest: {count} new line (End)", other: "Jump to latest: {count} new lines (End)" },
  "say.copied": { one: "Copied {count} line", other: "Copied {count} lines" },
  "log.shown": { one: "{shown} of {count} line", other: "{shown} of {count} lines" },
  "log.ofHeld": { one: "of {count} line", other: "of {count} lines" },
  "log.copyShown": { one: "Copy the {count} shown line", other: "Copy the {count} shown lines" },
  "menu.copyShown": { one: "Copy {count} line", other: "Copy {count} lines" },
  "log.hidden": { one: "{count} line hidden by the filter", other: "{count} lines hidden by the filter" },
  "find.found": { one: "{count} found", other: "{count} found" },
  "find.foundMany": { one: "{count}+ found", other: "{count}+ found" },
  "say.newLines": { one: "{count} new line", other: "{count} new lines" },
  "say.errors": { one: "{count} error", other: "{count} errors" },
  "say.selectedAll": { one: "Selected {count} line", other: "Selected all {count} lines" },
} as const;

export type LogStringKey = keyof typeof EN;
export type LogPluralKey = keyof typeof PLURAL;

function fill(text: string, values: Record<string, string | number>, locale?: string): string {
  return text.replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    if (value === undefined) return whole;
    return typeof value === "number" ? new Intl.NumberFormat(locale).format(value) : value;
  });
}

/** The text of `key`, its `{name}` placeholders filled from `values` (numbers in the locale). */
export function t(key: LogStringKey, values: Record<string, string | number> = {}, locale?: string): string {
  return fill(EN[key], values, locale);
}

/** The form of `key` for `count` in the locale, with `{count}` and the other `values` filled. */
export function tn(key: LogPluralKey, count: number, locale?: string, values: Record<string, string | number> = {}): string {
  const rule = new Intl.PluralRules(locale).select(count);
  const forms: Record<string, string> = PLURAL[key];
  return fill(forms[rule] ?? PLURAL[key].other, { ...values, count }, locale);
}
