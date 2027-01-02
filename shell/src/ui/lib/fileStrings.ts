// The file selector's words (FileDialog, PathField), in one place, by key: the shell has no i18n
// layer yet (wiki: UI component guidelines, "What exists"), so this is their English catalogue.
// Values go in by named placeholder, numbers through `Intl`, and a count picks its form with
// `Intl.PluralRules`; nothing is concatenated in a component.

const EN = {
  "dialog.folder": "Choose a folder",
  "dialog.file": "Choose a file",
  "dialog.any": "Choose a file or folder",
  "dialog.choose": "Choose",
  "dialog.cancel": "Cancel",
  "dialog.location": "Location",
  "dialog.path": "Path",
  "dialog.pathHint": "Type or paste a path",
  "dialog.go": "Go to this path",
  "menu.open": "Open",
  "menu.copyPath": "Copy path",
  "dialog.up": "Up one folder",
  "dialog.list": "Folders and files",
  "dialog.hidden": "Show hidden files",
  "dialog.hiddenFolders": "Show hidden folders",
  "dialog.computer": "This computer",
  "dialog.granted": "Granted folders",
  "dialog.loading": "Listing {path}…",
  "dialog.loadingTop": "Listing…",
  "dialog.empty": "This folder is empty.",
  "dialog.emptyTop": "Nothing to list here.",
  "dialog.more.one": "{count} more entry is not shown: type its path above to go to it.",
  "dialog.more.other": "{count} more entries are not shown: type a path above to go to one.",
  "dialog.folders.one": "{count} folder",
  "dialog.folders.other": "{count} folders",
  "dialog.files.one": "{count} file",
  "dialog.files.other": "{count} files",
  "dialog.counts": "{folders}, {files}",
  "dialog.readOnly": "This plugin may only read here: choose a place it may write to.",
  "dialog.needFile": "Highlight a file to choose it.",
  "dialog.needEntry": "Highlight a file or folder to choose it.",
  "dialog.cannotChoose": "This entry cannot be chosen.",
  "error.denied": "Papote cannot open this folder: the system refused.",
  "error.not-found": "There is no folder at this path.",
  "error.not-a-folder": "This is a file, not a folder.",
  "error.outside-grant": "This plugin may not look here.",
  "error.no-roots": "This plugin has no folder it may browse.",
  "field.browse": "Browse…",
  "field.browseLabel": "Browse… {label}",
  "field.checking": "Checking…",
  "field.draft": "Not saved yet. Press Enter to save it, Escape to put the saved path back.",
  "stat.denied": "Papote cannot open this: the system refused.",
  "stat.not-found": "There is nothing at this path.",
  "stat.not-a-folder": "A part of this path is a file, not a folder.",
  "stat.outside-grant": "This plugin may not look here.",
  "stat.no-roots": "This plugin has no folder it may browse.",
  "stat.wantFolder": "This is a file, not a folder.",
  "stat.wantFile": "This is a folder, not a file.",
  "stat.other": "This is neither a file nor a folder.",
  "stat.extension": "Choose a file ending in {list}.",
  "stat.readOnly": "This plugin may only read here.",
} as const;

export type FileStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values` (numbers in the locale). */
export function ft(key: FileStringKey, values: Record<string, string | number> = {}): string {
  return EN[key].replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    if (value === undefined) return whole;
    return typeof value === "number" ? new Intl.NumberFormat().format(value) : value;
  });
}

type Counted = "dialog.more" | "dialog.folders" | "dialog.files";

/** A count's sentence in the plural form the locale's rules pick (`one` or `other` in English). */
export function fcount(key: Counted, count: number): string {
  const form = new Intl.PluralRules().select(count) === "one" ? "one" : "other";
  return ft(`${key}.${form}`, { count });
}

/** Items as the locale lists alternatives: `json, toml or yaml`. */
export function orList(items: readonly string[]): string {
  return new Intl.ListFormat(undefined, { type: "disjunction" }).format(items);
}
