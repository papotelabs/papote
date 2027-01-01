// The Files tab's words, by key, with named placeholders, and the locale's formats (wiki: UI
// component guidelines › Text: i18n). English only until Papote gives plugins catalogues: a
// locale without its own falls back to `en`; numbers, sizes, plurals and sorting follow the
// view's locale all the same.

import { fillerFor, formats, supported } from "@papote/plugin/view";

const EN = {
  treeLabel: "Workspace files",
  splitLabel: "Resize the file tree",
  backToPane: "Back to {pane}",
  sideLabel: "Explorer and search",
  explorer: "Explorer",
  search: "Search",
  readOnly: "Read-only",
  sentFile: "{name} · sent",
  sentFileDated: "{name} · sent {date}",
  sentWhole: "Whole instructions sent",
  sentWholeDated: "Whole instructions sent {date}",
  sentNotStored: "Papote has no text to show here: this reply was made before Papote kept the instructions it sends.",
  sentUnknown: "The Files tab no longer has this text. Open it again from the reply’s Instructions, in its conversation.",
  unsaved: "Unsaved",
  containsChanges: "Contains changes",
  copyPath: "Copy path",
  pathCopied: "Copied",
  save: "Save",
  saved: "Saved {name}.",
  modeLabel: "Show the Markdown file as",
  modeText: "Text",
  modeRendered: "Rendered",
  emptyDoc: "This file is empty",
  emptyDocText: "There is nothing to show Rendered yet.",
  emptyDocEdit: "Write in it as Text",
  goneDoc: "This file is no longer on disk",
  goneDocText: "Rendered shows the file as saved, and it was deleted or moved. Its text is still in Text, where Save again writes it back.",
  goneDocEdit: "Show it as Text",
  renderedUnsaved: "Shown as last saved: your unsaved edits are not in this view. Switch to Text to see them.",
  svgModeLabel: "Show the SVG file as",
  modeCode: "Code",
  modePreview: "Preview",
  previewUnsaved: "Shown as last saved: your unsaved edits are not in this preview. Switch to Code to see them.",
  imagePng: "PNG image",
  imageJpeg: "JPEG image",
  imageWebp: "WebP image",
  imageGif: "GIF image",
  imageSvg: "SVG image",
  imagePixels: "{width} × {height}",
  imageFacts: "{type} · {size}",
  imageFactsPixels: "{type} · {pixels} · {size}",
  imageTooLarge: "Too large to preview: images over {limit} are not shown.",
  imageFailed: "The file may be damaged, or not really an image of its kind: replace it, then read it from disk again.",
  pdfDocument: "PDF document",
  "pdfPages.one": "{count} page",
  "pdfPages.other": "{count} pages",
  pdfFacts: "{type} · {size}",
  pdfFactsPages: "{type} · {pages} · {size}",
  pdfTooLarge: "Too large to show: PDF documents over {limit} are not shown.",
  pdfPassword: "This PDF is protected by a password: it cannot be shown here.",
  pdfFailed: "The file may be damaged, or not really a PDF: replace it, then read it from disk again.",
  linkFailed: "Could not open {path}: {reason}",
  worktreeBanner: "Worktree {slug}",
  worktreeBack: "Back to the main checkout",
  worktreeGone: "The worktree {slug} is gone: showing the main checkout.",
  "worktreeGoneUnsaved.one": "The worktree {slug} is gone: showing the main checkout. {count} file of it has unsaved edits, kept in memory.",
  "worktreeGoneUnsaved.other": "The worktree {slug} is gone: showing the main checkout. {count} files of it have unsaved edits, kept in memory.",
  pick: "Pick a file in the tree to see it here.",
  empty: "Nothing here yet.",
  emptyHint: "Start with a new file or folder.",
  loading: "Loading…",
  binary: "{type}, {size}. A binary file: its contents are not shown.",
  binaryNoType: "{size}. A binary file: its contents are not shown.",
  tooLarge: "{size}: larger than the {limit} the Files tab opens (setting “Largest file the editor opens”). Not shown.",
  notUtf8: "Opened read-only: the file is not UTF-8 ({encoding}), and Files saves only UTF-8 text.",
  longLine: "Opened read-only: a line of this file is over 1 MB, too long to edit here.",
  overLimit: "Opened read-only, a part at a time: at {size}, it is larger than the {limit} the editor opens for editing (setting “Largest file the editor opens”).",
  overLimitPlain: "Opened read-only, a part at a time: it is larger than the editor opens for editing (setting “Largest file the editor opens”).",
  listFailed: "Could not list {path}: {reason}",
  openFailed: "Could not open {path}: {reason}",
  openGone: "Could not open {path}: it is no longer on disk (deleted or moved).",
  saveFailed: "Could not save {name}: {reason}",
  editorProblem: "The editor of {name} hit a problem (what other plugins add to it may be missing): {reason}",
  "mergedNote.one": "Merged from disk: {count} change that doesn’t touch your unsaved lines ({lines}) is now in your buffer.",
  "mergedNote.other": "Merged from disk: {count} changes that don’t touch your unsaved lines ({lines}) are now in your buffer.",
  "lines.one": "line {list}",
  "lines.other": "lines {list}",
  "mergedToast.one": "{name} changed on disk: {count} change merged into your unsaved edits.",
  "mergedToast.other": "{name} changed on disk: {count} changes merged into your unsaved edits.",
  undoMerge: "Undo the merge",
  unmergedNote: "Merge undone: those lines are as you had them; saving writes them over the disk’s.",
  unmergedToast: "Merge undone in {name}.",
  clashNote: "{name} changed on disk while you were editing it, and a change touches your unsaved lines. Nothing was merged.",
  clashToast: "{name} changed on disk: a change clashes with your unsaved lines.",
  askNote: "{name} changed on disk while you were editing it. Nothing was merged: compare, keep yours or take theirs.",
  askToast: "{name} changed on disk while you were editing it.",
  compare: "Compare",
  keepMine: "Keep mine",
  takeTheirs: "Take theirs",
  keptNote: "Kept yours: saving writes it over the disk.",
  tookNote: "Took the disk’s version: your unsaved edits are gone (Undo in the editor brings them back).",
  dismiss: "Dismiss",
  onDisk: "On disk",
  yours: "Yours",
  agentEdit: "Agent’s edit",
  compareDisk: "Your version against the disk",
  compareProposal: "The agent’s edit against your version",
  closeCompare: "Close",
  noDifference: "{name} is now the same as on disk.",
  proposalLabel: "Edit by the agent",
  staleNote: "The agent’s edit to {name} is out of date: your edits touch its lines, so it was not applied.",
  deletedNote: "{name} was deleted or moved on disk. Your unsaved text is still here: Save again writes it back.",
  deletedCleanNote: "{name} was deleted or moved on disk. The editor still shows its last text: Save again writes it back.",
  deletedToast: "{name} was deleted or moved on disk.",
  deletedNoBase: "the file as it was opened is no longer known; copy your text into a new file",
  saveAgain: "Save again",
  discardClose: "Discard and close",
  closeTab: "Close",
  cancel: "Cancel",
  tabsLabel: "Open files",
  tabWithFolder: "{name} — {folder}",
  closeTitle: "Save changes to {name}?",
  closeBody: "Your changes will be lost if you don’t save them.",
  closeSave: "Save",
  closeDiscard: "Don’t save",
  workspace: "the workspace folder",
  treeSettings: "File list settings",
  showIgnored: "Show ignored files",
  showHidden: "Show hidden (dot) files",
  revealFile: "Reveal open file in the file list",
  explorerTitle: "Files",
  explorerActions: "File list actions",
  fileActions: "File actions",
  moreActions: "More actions",
  noFile: "No file open",
  refreshTree: "Refresh the file list",
  treeRefreshed: "File list refreshed.",
  refreshFile: "Read the file from disk again",
  wrapLines: "Wrap lines",
  fileUpToDate: "{name} is the same as on disk.",
  fileReloaded: "Reloaded {name} from disk.",
  newFileTitle: "New file",
  newFolderTitle: "New folder",
  renameTitle: "Rename or move",
  pathLabel: "Path, from the workspace folder",
  create: "Create",
  rename: "Rename",
  unsavedRename: "{name} has unsaved edits: save them before renaming or moving it.",
  copied: "Copied {name}: paste it in a folder with Paste or Ctrl V.",
  pasteFailed: "Could not paste {name}: {reason}",
  trashed: "Moved {name} to the trash.",
  trashedNoUndo: "Moved {name} to the trash. It is too large to undo here: restore it from the system trash.",
  trashFailed: "Could not delete {name}: {reason}",
  undo: "Undo",
  "editsDone.one": "{label} in {count} file.",
  "editsDone.other": "{label} in {count} files.",
  editsNone: "{label}: no other file was changed.",
  editsFailed: "Not changed: {list}.",
  editsPartial: "Some changes were left out (such as renaming files).",
  editsUnsaved: "it has unsaved edits: save or close it, then try again",
  editsNoFit: "the edits do not fit its text",
  editsBadAnswer: "the backend answered something else",
  "editsUndone.one": "Undone in {count} file.",
  "editsUndone.other": "Undone in {count} files.",
  editsUndoFailed: "Could not undo: {list}.",
  restored: "Restored {name}.",
  restoreFailed: "Could not restore {name}: {reason}",
  quickTitle: "Go to file",
  quickLabel: "File name",
  quickHint: "Type letters of the name; add :12 for a line.",
  quickResults: "Matching files",
  quickLine: "{name}:{line}",
  quickNone: "No file matches.",
  searchLabel: "Search in all files",
  clearSearch: "Clear the search",
  searchOptions: "Search options",
  matchCase: "Match case",
  regex: "Regular expression",
  collapseAll: "Collapse all",
  searchAgain: "Search again",
  searching: "Searching…",
  searchStartTitle: "Search every file",
  searchStartText: "Results appear as you type. Excluded, .gitignored and binary files are skipped.",
  searchRecent: "Recent searches",
  searchNoMatch: "No match",
  searchNoneTitle: "No match for “{query}”",
  searchNoneText: "Excluded, .gitignored and binary files are not searched.",
  searchNoneCase: "Match case is on. Excluded, .gitignored and binary files are not searched.",
  matchCaseOff: "Turn off Match case",
  regexInvalid: "Not a valid regular expression: {reason}",
  searchPlain: "Search as plain text",
  searchFailedTitle: "The search failed",
  searchRetry: "Retry",
  searchNotLoaded: "Search results not loaded",
  searchFailedToast: "The search failed: {reason}",
  searchCut: "Only the first {files} are listed; {more}. Narrow the search to see them.",
  searchCutEmpty: "The search stopped at its time limit before it found anything{without}. Narrow the query, or let the Files plugin use rg.",
  searchCutWithoutRg: " (searched without rg: {why})",
  searchPartial: "The search stopped before the end; narrow it to see every match.",
  searchResults: "Search results",
  searchLine: "{line}: {text}",
  searchFileFailed: "The lines of {path} could not be read ({reason}): it may have changed since the search.",
  searchGone: "{path} was deleted or moved since the search: its results are off the list. Search again to see where the text is now.",
  "more.one": "{count} more entry not listed",
  "more.other": "{count} more entries not listed",
  "matches.one": "{count} match in {files}",
  "matches.other": "{count} matches in {files}",
  "files.one": "{count} file",
  "files.other": "{count} files",
  "moreFiles.one": "{count} more file not listed",
  "moreFiles.other": "{count} more files not listed",
  "moreFilesMatch.one": "{count} more file matches",
  "moreFilesMatch.other": "{count} more files match",
  referencesTo: "References to `{word}`",
  referencesNone: "No references found",
  referencesClear: "Back to search",
  referencesResults: "References",
  "referencesCount.one": "{count} reference in {files}",
  "referencesCount.other": "{count} references in {files}",
  symbolsTitle: "Go to symbol in workspace",
  symbolsLabel: "Symbol name",
  symbolsHint: "Type letters of a symbol's name.",
  symbolsResults: "Matching symbols",
  symbolsNone: "No symbol matches.",
  symbolsFailed: "Symbol search failed: {reason}",
  symbolsAt: "{path}:{line}",
  symbolsIn: "{container} · {path}:{line}",
  "symbolsPartial.one": "{count} language plugin could not answer.",
  "symbolsPartial.other": "{count} language plugins could not answer.",
  "moreSymbols.one": "{count} more symbol not listed",
  "moreSymbols.other": "{count} more symbols not listed",
  "moreLines.one": "{count} more match in this file",
  "moreLines.other": "{count} more matches in this file",
} as const;

export type Key = keyof typeof EN;
type Plural = Key extends infer K ? (K extends `${infer B}.other` ? B : never) : never;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

/** The words and formats of one locale. */
export interface Strings {
  locale: string;
  t(key: Key, vars?: Record<string, string | number>): string;
  /** A plural key (`more`), by `count`. */
  plural(key: Plural, count: number, vars?: Record<string, string | number>): string;
  /** A size in bytes, in the locale's units: `1.5 MB`. */
  size(bytes: number): string;
  /** A number of megabytes: `10 MB`. */
  megabytes(mb: number): string;
  /** A count in the locale's digits. */
  count(n: number): string;
  /** A day, from milliseconds since 1970, as the locale writes it: `Dec 20, 2026`. */
  date(ms: number): string;
  /** The locale's order of names. */
  compare(a: string, b: string): number;
  /** Items joined as the locale does: `3, 8 and 41`. */
  list(items: string[]): string;
}

// Used only as a type (`typeof UNITS[number]`), the values are the unit names Intl accepts.
// eslint-disable-next-line @typescript-eslint/no-unused-vars
const UNITS = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"] as const;

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const words = { ...EN, ...CATALOGUES[loc.split("-")[0] ?? "en"] };
  const number = new Intl.NumberFormat(loc);
  const rules = new Intl.PluralRules(loc);
  const collator = new Intl.Collator(loc, { numeric: true, sensitivity: "base" });
  const lists = new Intl.ListFormat(loc, { type: "conjunction" });
  const days = new Intl.DateTimeFormat(loc, { dateStyle: "medium" });
  const fill = fillerFor(loc);
  const format = formats(loc);
  const unit = (value: number, u: (typeof UNITS)[number]) =>
    new Intl.NumberFormat(loc, { style: "unit", unit: u, unitDisplay: "short", maximumFractionDigits: u === "byte" ? 0 : 1 }).format(value);
  return {
    locale: loc,
    t: (key, vars) => fill(words[key], vars),
    plural: (key, count, vars) => {
      const form = `${key}.${rules.select(count)}` as Key;
      return fill(form in words ? words[form] : words[`${key}.other` as Key], { count, ...vars });
    },
    size: (bytes) => format.bytes(bytes),
    megabytes: (mb) => unit(mb, "megabyte"),
    count: (n) => number.format(n),
    date: (ms) => days.format(ms),
    compare: (a, b) => collator.compare(a, b),
    list: (items) => lists.format(items),
  };
}

