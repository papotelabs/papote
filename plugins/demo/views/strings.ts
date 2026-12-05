// The demo's words, for its tab, its "dice" card and its Dashboard panel, by key with named
// placeholders, and the locale's numbers and plurals (wiki: UI component guidelines › 1. Text:
// i18n). English only until Papote gives plugins catalogues: a locale without its own falls back
// to `en`, while numbers and plurals follow the view's locale all the same. Files'
// `views/strings.ts` is the fuller version of this pattern.

const EN = {
  title: "Dice",
  intro: "An example plugin tab. The Assistant rolls with the {tool} tool; you roll here. Both show below as they happen.",
  roll: "Roll 2d6",
  rolls: "Rolls",
  lastTotal: "Last total",
  lastBar: "Last total, of the most it could be",
  "rollsSoFar.one": "{count} roll so far",
  "rollsSoFar.other": "{count} rolls so far",
  totalOf: "{total} of {max}",
  noneYet: "None yet",
  lastRolls: "Last rolls",
  colDice: "Dice",
  colRolls: "Rolls",
  colTotal: "Total",
  dice: "{count}d{sides}",
  emptyTitle: "No roll yet",
  emptyText: "Roll here, or ask the Assistant to roll dice.",
  rollFailed: "The roll failed: {reason}",
  readFailed: "Could not read the rolls: {reason}",
  sandbox: "Sandbox",
  sandboxText:
    "The backend runs in Papote's sandbox: each roll is written to its data folder, and it may only read the workspace folder. Try an access: each shows in the workspace's Activity pane, the last two as refusals.",
  readWorkspace: "Read the workspace",
  writeWorkspace: "Write in the workspace",
  leaveSandbox: "Write outside the sandbox",
  probing: "…",
  probeFailed: "The probe failed: {reason}",
  probeOther: "the backend answered something else",
  probeReadAllowed: "Allowed: read {path}.",
  probeReadRefused: "Could not read {path}.",
  probeWriteAllowed: "Not refused: {path} could be written. Is the plugin sandboxed?",
  probeWriteRefused: "Refused, as expected: writing {path}.",
  probeLeaveAllowed: "Not refused: {path}, outside the sandbox, could be written. Is the plugin sandboxed?",
  probeLeaveRefused: "Refused, as expected: writing {path}, outside the sandbox.",
  cardTotal: "Total {total}",
  facesWhy: "Plain numbers: dice-faces gave no faces ({reason}).",
  panelRoll: "Roll {dice}",
  panelDice: "Dice this panel rolls",
  panelLast: "Last roll {total}",
  panelLastDetail: "{dice}: {rolls}",
  panelNone: "No roll yet",
  panelNoneDetail: "Roll here, or ask the Assistant.",
  widgetLabel: "Last roll",
  widgetTotal: "{total}",
  widgetUnavailable: "Not available",
  panelSaving: "Saving…",
  panelSaved: "Saved with this panel.",
  saveRefused: "Not saved: {reason}",
  saveNoHost: "Not saved: this panel is not on a dashboard.",
  saveTimeout: "Not saved: the dashboard did not answer.",
  saveFailed: "Not saved: {reason}",
  cardUnreadable: "This roll cannot be shown.",
  logTitle: "Log",
  logIntro:
    "A log widget fed two ways. Generate writes a fake build from this view, through logAppender. The ticker and the flood have the backend send lines as a notice the shell hands straight to the log, past this view: the ticker runs on the backend's own clock, so it goes on while this tab is hidden. Find, filter by text or level, wrap, the time column and copy are the widget's own toolbar; its links open a URL outside Papote or, for a path, the file in Files.",
  logLabel: "Demo log",
  logPlaceholder: "Nothing yet: generate a build or start the ticker.",
  logActions: "Log actions",
  generate: "Generate a build",
  tickerStart: "Start ticker",
  tickerStop: "Stop ticker",
  flood: "Send {count} lines",
  clear: "Clear",
  buildDivider: "Build {run} · {time}",
  following: "Following the newest line.",
  scrolledBack: "Scrolled back: new lines wait below.",
  "dropped.one": "{count} earlier line dropped: a log holds at most what Settings › General allows.",
  "dropped.other": "{count} earlier lines dropped: a log holds at most what Settings › General allows.",
  floodSent: "The backend sent {lines} lines in {notices} notices.",
  tickerRunning: "The backend's ticker kept running while this tab was away: {line} lines so far.",
  filterShown: "The filter shows {shown} of {held} lines.",
  linkUrl: "Papote opened {href} outside it.",
  linkOpenedAt: "Opened {path} in Files at line {line}.",
  linkOpened: "Opened {path} in Files.",
  linkAbsolute: "{path} is an absolute path: this tab cannot tell whether it lies in the workspace, so it opens nothing.",
  linkOutside: "{path} climbs above the workspace: this tab opens nothing.",
  backendFailed: "The backend did not answer: {reason}",
  backendOther: "the backend answered something else",
  logRefused: "The log refused a command ({code}): {message}",
} as const;

export type Key = keyof typeof EN;
type Plural = Key extends infer K ? (K extends `${infer B}.other` ? B : never) : never;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

/** The words and formats of one locale. */
export interface Strings {
  locale: string;
  t(key: Key, vars?: Record<string, string | number>): string;
  /** A plural key (`rollsSoFar`), by `count`, which also fills `{count}`. */
  plural(key: Plural, count: number, vars?: Record<string, string | number>): string;
  /** A number in the locale's digits. */
  count(n: number): string;
}

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const words: Record<Key, string> = { ...EN, ...CATALOGUES[loc.split("-")[0] ?? "en"] };
  const number = new Intl.NumberFormat(loc);
  const rules = new Intl.PluralRules(loc);
  const render = (v: string | number) => (typeof v === "number" ? number.format(v) : v);
  const fill = (text: string, vars: Record<string, string | number> = {}) =>
    text.replace(/\{(\w+)\}/g, (all, name: string) => {
      const v = Object.hasOwn(vars, name) ? vars[name] : undefined;
      return v === undefined ? all : render(v);
    });
  return {
    locale: loc,
    t: (key, vars) => fill(words[key], vars),
    plural: (key, count, vars) => {
      const form = `${key}.${rules.select(count)}`;
      const text = form in words ? words[form as Key] : words[`${key}.other`];
      return fill(text, { count, ...vars });
    },
    count: (n) => number.format(n),
  };
}

/** `locale` when `Intl` knows it, else `en`. */
function supported(locale: string): string {
  try {
    return Intl.NumberFormat.supportedLocalesOf([locale]).length > 0 ? locale : "en";
  } catch {
    return "en";
  }
}
