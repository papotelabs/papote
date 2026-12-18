// The code editor's words, in one place, by key: the shell has no i18n layer yet (wiki: UI
// component guidelines, "What exists"), so this is its English catalogue. Values are put in with
// named placeholders and numbers formatted with `Intl`, never concatenated in a component.

const EN = {
  "editor.label": "Editor: {path}",
  "editor.loading": "Opening {path}…",
  "editor.loadingPart": "Opening {path}: {percent}",
  "editor.failed": "{path} could not be opened: {message}",
  "editor.retry": "Try again",
  "editor.binary": "{path} is not text: the editor does not show it.",
  "window.scroll": "Place in {path}",
  "window.line": "Line {line} of {lines}",
  "menu.find": "Find",
  "menu.replace": "Replace",
  "menu.goDefinition": "Go to definition",
  "menu.goTypeDefinition": "Go to type definition",
  "menu.goImplementations": "Go to implementations",
  "menu.findReferences": "Find references",
  "menu.askAbout": "Ask about these lines",
  "find.region": "Find in {path}",
  "find.query": "Find",
  "find.replace": "Replace with",
  "find.toggleReplace": "Show replace (Ctrl H)",
  "find.caseSensitive": "Match case",
  "find.wholeWord": "Whole word",
  "find.regexp": "Regular expression",
  "find.previous": "Previous match (Shift Enter)",
  "find.next": "Next match (Enter)",
  "find.close": "Close (Esc)",
  "find.replaceOne": "Replace",
  "find.replaceAll": "Replace all",
  "find.count": "{current} of {total}",
  "find.countNone": "No results",
  "find.countAway": "{total} found",
  "find.countMany": "{total}+ found",
  "find.countSoFar": "{current} of {total} so far",
  "find.countAwaySoFar": "{total} found so far",
  "find.searching": "Searching…",
  "find.scanning": "Searching the file on disk",
  "find.failed": "Search failed: {message}",
  "find.stuck": "the search did not move on in the file",
  "find.invalid": "Invalid regular expression",
  "proposal.region": "Proposal: {label}",
  "proposal.accept": "Accept",
  "proposal.reject": "Reject",
  "proposal.dismiss": "Dismiss",
  "proposal.stale": "Out of date",
  "proposal.added": "Lines the proposal puts in",
  "diff.region": "Changes in {path}: {a} and {b}",
  "diff.loading": "Comparing {path}…",
  "diff.failed": "{path} could not be compared: {message}",
  "diff.tooLarge": "{path} is too large to compare here.",
  "diff.use": "Use {label}",
  "diff.legendA": "− {label}",
  "diff.legendB": "+ {label}",
  "diff.hunks": "{count} changes",
  "diff.hunk": "1 change",
  "diff.none": "No changes",
  "diff.current": "Change {current} of {count}",
  "diff.next": "Next change (F7)",
  "diff.previous": "Previous change (Shift F7)",
  "diff.changes": "Changes",
  "diff.sideA": "A",
  "diff.sideB": "B",
  "ext.noteMore": "{message} (+{more})",
  "ext.lens": "Actions on this line",
  "ext.markerTitle": "{plugin}: {title}",
  "ext.markerMore": "{title}; also {more}",
  "ext.diagnostics": "{count} problems on this line",
  "ext.definitions": "{count} definitions",
  "ext.typeDefinitions": "{count} type definitions",
  "ext.implementations": "{count} implementations",
  "ext.defPlace": "{path}:{line}",
  "ext.error": "error",
  "ext.warning": "warning",
  "ext.info": "info",
  "ext.hint": "hint",
  "ext.coded": "{severity}[{code}]",
} as const;

export type StringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values` (numbers in the locale). */
export function t(key: StringKey, values: Record<string, string | number> = {}, locale?: string): string {
  return EN[key].replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    if (value === undefined) return whole;
    return typeof value === "number" ? new Intl.NumberFormat(locale).format(value) : value;
  });
}

/** A fraction as a percentage in the locale (`42 %` in French). */
export function percent(fraction: number, locale?: string): string {
  return new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 0 }).format(fraction);
}
