// The Terminal plugin's words, by key with named placeholders, and the locale's numbers (wiki:
// UI component guidelines › 1. Text: i18n). English only until Papote gives plugins catalogues: a
// locale without its own falls back to `en`, while numbers follow the view's locale all the same.
// The pattern is the demo's `views/strings.ts`.

const EN = {
  title: "Terminal",
  strip: "Terminal sessions",
  newTerminal: "New terminal",
  newMenu: "New terminal with",
  "profile.default": "{name} (default)",
  reading: "Reading the sessions…",
  "empty.title": "No terminal open",
  "empty.text": "Start a shell of this computer: {profile}.",
  "empty.noProfile": "No shell was found on this computer.",
  screen: "Terminal: {name}",
  "tab.ended": "{name} · exit {code}",
  "tab.endedNoCode": "{name} · ended",
  "close.title": "Close {name}?",
  "close.busy": "A process is still running in {name}: {program}. Close and stop it?",
  "close.busyUnnamed": "A process is still running in {name}. Close and stop it?",
  "close.agent": "An agent opened this session.",
  "agent.badge": "Agent",
  "agent.opened": "Opened by an agent.",
  "agent.openedTitle": "Opened by an agent: {title}",
  "agent.mark": "opened by an agent",
  "agent.markTitle": "opened by an agent: {title}",
  "agent.conversation": "Show its conversation",
  "close.confirm": "Close and stop it",
  cancel: "Cancel",
  restart: "Restart",
  close: "Close",
  "ended.title": "{name} ended",
  "ended.restarted": "This terminal ended when Papote restarted. Its output is gone.",
  "exited.code": "{name} exited with code {code}.",
  "exited.noCode": "{name} ended.",
  "failed.restart": "{name} could not be restarted: {reason}",
  "announce.restarted": "{name} restarted",
  "announce.closedEnded": "Ended terminals closed",
  "failed.list": "The sessions could not be listed: {reason}",
  "failed.profiles": "The shells could not be listed: {reason}",
  "failed.create": "The terminal could not be started: {reason}",
  "failed.close": "{name} could not be closed: {reason}",
  "failed.rename": "{name} could not be renamed: {reason}",
  "failed.order": "The order of the tabs could not be kept: {reason}",
  otherAnswer: "the backend answered something else",
  "announce.created": "{name} started",
  "announce.closed": "{name} closed",
  "announce.renamed": "Renamed to {name}",
  "announce.moved": "{name} moved to position {at} of {count}",
  "custom.menu": "Custom profiles…",
  "custom.title": "Custom profiles",
  "custom.intro": "Your own: a program, its arguments, a folder, environment additions, an icon. Per workspace, never shared with the repository.",
  "custom.none": "No custom profile yet.",
  "custom.in": "{command} · in {folder}",
  "custom.add": "Add a custom profile",
  "custom.edit": "Edit",
  "custom.editLabel": "Edit {name}",
  "custom.remove": "Remove",
  "custom.removeLabel": "Remove {name}",
  "custom.done": "Done",
  "custom.editor": "Custom profile",
  "custom.name": "Name",
  "custom.program": "Program",
  "custom.programHint": "ssh, or the full path of a program",
  "custom.args": "Arguments",
  "custom.argsHint": "Separated by spaces; \"quote\" one with spaces",
  "custom.cwd": "Start in",
  "custom.cwdHint": "The workspace folder",
  "custom.env": "Environment additions, one NAME=value a line",
  "custom.icon": "Icon",
  "custom.note": "Starts as you, with your environment. Kept in Terminal's own data for this workspace, never in the repository. Never put a secret here.",
  save: "Save",
  "custom.saved": "{name} saved",
  "custom.removed": "{name} removed",
  "failed.customList": "The custom profiles could not be read: {reason}",
  "failed.customSave": "The profile could not be saved: {reason}",
  "failed.customRemove": "{name} could not be removed: {reason}",
  "bad.name": "Name: give one, at most {max} characters.",
  "bad.program": "Program: give a program's name or its full path.",
  "bad.args": "Arguments: at most {max}.",
  "bad.arg": "Arguments: argument {n} is over {max} KiB.",
  "bad.cwd": "Start in: the folder is too long.",
  "bad.envLine": "Environment, line {n}: write NAME=value.",
  "bad.envName": "Environment, line {n}: {name} is not a variable name (letters, digits and _, not starting with a digit).",
  "bad.envPapote": "Environment, line {n}: names starting with PAPOTE_ are Papote's.",
  "bad.envTwice": "Environment, line {n}: {name} is given twice.",
  "bad.envCount": "Environment: at most {max} variables.",
  "bad.envValue": "Environment, line {n}: the value is over {max} KiB.",
  "bad.icon": "Icon: choose one of the list.",
  "bad.nul": "A field holds a character that cannot be used (NUL).",
  "icon.terminal": "Terminal",
  "icon.square-terminal": "Terminal in a square",
  "icon.server": "Server",
  "icon.cloud": "Cloud",
  "icon.database": "Database",
  "icon.container": "Container",
  "icon.code": "Code",
  "icon.git-branch": "Branch",
  "icon.monitor": "Monitor",
  "icon.globe": "Globe",
} as const;

export type Key = keyof typeof EN;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

/** The words and formats of one locale. */
export interface Strings {
  locale: string;
  t(key: Key, vars?: Record<string, string | number>): string;
}

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const words: Record<Key, string> = { ...EN, ...CATALOGUES[loc.split("-")[0] ?? "en"] };
  const number = new Intl.NumberFormat(loc);
  const render = (v: string | number) => (typeof v === "number" ? number.format(v) : v);
  const fill = (text: string, vars: Record<string, string | number> = {}) =>
    text.replace(/\{(\w+)\}/g, (all, name: string) => {
      const v = Object.hasOwn(vars, name) ? vars[name] : undefined;
      return v === undefined ? all : render(v);
    });
  return {
    locale: loc,
    t: (key, vars) => fill(words[key], vars),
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
