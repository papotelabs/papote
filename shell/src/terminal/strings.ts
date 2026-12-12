// The terminal widget's words, by key: the shell has no i18n layer yet (wiki: UI component
// guidelines, "What exists"), so this is its English catalogue, as log/strings.ts. Numbers are
// formatted with `Intl.NumberFormat`, never concatenated.

const EN = {
  "term.invalid": "This terminal cannot be shown: {missing} is required.",
  "term.placeholder": "No terminal session",
  "term.attaching": "Connecting to the terminal…",
  "term.detached": "Disconnected from the terminal",
  "term.refused": "The terminal could not be opened",
  "term.loadFailed": "The terminal could not be loaded",
  "term.retry": "Try again",
  "term.ended": "The session ended",
  "term.endedCode": "The session ended with code {code}",
  "term.viewer": "Read only",
  "term.heldElsewhere": "Held elsewhere: another window types here",
  "term.unheld": "Nobody is typing here",
  "term.hold": "Hold here",
  "term.noView": "This terminal is not in a plugin's view, so it cannot reach a session.",
  "term.size": "{cols} × {rows}",
  "term.find.region": "Find in the terminal",
  "term.find.query": "Find",
  "term.find.caseSensitive": "Match case",
  "term.find.wholeWord": "Whole word",
  "term.find.regexp": "Regular expression",
  "term.find.previous": "Previous match (Shift Enter)",
  "term.find.next": "Next match (Enter)",
  "term.find.close": "Close find (Esc)",
  "term.find.invalid": "Invalid regular expression",
  "term.find.none": "No matches",
  "term.find.count": "{current} of {total}",
  "term.find.found": "{total} found",
  "term.find.many": "{count}+",
  "term.link.url": "{href} · {key} click opens it in your browser, outside Papote",
  "term.link.path": "{path} · {key} click opens it",
  "term.link.pathLine": "{path}, line {line} · {key} click opens it",
  "term.link.pathLineCol": "{path}, line {line}, column {col} · {key} click opens it",
  "term.link.failed": "The link could not be opened.",
  "term.copied": "Copied",
  "term.copyFailed": "Could not copy: the clipboard refused it.",
  "term.paste.titleOne": "Paste {count} line?",
  "term.paste.titleMany": "Paste {count} lines?",
  "term.paste.body": "This program did not ask for bracketed paste, so each line may run as a command.",
  "term.paste.more": "and {count} more",
  "term.paste.preview": "The first lines",
  "term.paste.confirm": "Paste",
  "term.paste.cancel": "Cancel",
  "term.paste.tooLarge": "Not pasted: the text is over 1 MiB.",
  "term.paste.readFailed": "Could not read the clipboard.",
  "term.menu.copy": "Copy",
  "term.menu.paste": "Paste",
  "term.menu.selectAll": "Select all",
  "term.menu.clear": "Clear",
  "term.menu.find": "Find",
  "term.menu.openLink": "Open link",
  "term.menu.copyLink": "Copy link",
} as const;

export type TermStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values` (numbers in the locale). */
export function t(key: TermStringKey, values: Record<string, string | number> = {}, locale?: string): string {
  return EN[key].replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    if (value === undefined) return whole;
    return typeof value === "number" ? new Intl.NumberFormat(locale, { useGrouping: false }).format(value) : value;
  });
}
