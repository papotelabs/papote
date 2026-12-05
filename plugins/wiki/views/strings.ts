// The Wiki views' words, by key, with named placeholders, and the locale's formats (wiki: UI
// component guidelines › Text: i18n). English only until Papote gives plugins catalogues: a locale
// without its own falls back to `en`; numbers, plurals and sorting follow the view's locale. Names,
// descriptions, paths and the backend's messages are data, shown as they are.

const EN = {
  loading: "Reading the wiki…",
  loadFailed: "Could not read the wiki: {reason}",
  answerUnreadable: "the Wiki's backend answered something this view cannot read",
  tryAgain: "Try again",
  noFolderTitle: "This workspace has no folder",
  noFolderText: "The wiki is kept in the workspace's folder. Choose a folder for the workspace to keep one.",
  emptyTitle: "No pages yet",
  emptyText: "Add one, or have the agent write them from the code.",
  wiki: "Wiki",
  allPages: "All pages",
  refreshLabel: "Read the wiki again",
  newPage: "New page",
  "pages.one": "{count} page",
  "pages.other": "{count} pages",
  "folders.one": "{count} folder",
  "folders.other": "{count} folders",
  "sources.one": "{count} source",
  "sources.other": "{count} sources",
  "unlisted.one": "{count} unlisted",
  "unlisted.other": "{count} unlisted",
  both: "{first} · {second}",
  folderOpen: "Open the folder {name}",
  noDescription: "No description.",
  written: "written",
  notWritten: "not written",
  edit: "Edit",
  settingsOf: "Settings of {name}",
  delete: "Delete",
  deleteOf: "Delete {name}",
  deleteAsk: "Delete {name}? Its file, {file}, is deleted too.",
  deletePage: "Delete page",
  keep: "Keep",
  deleted: "{name} deleted.",
  noSuchFolder: "No folder is named “{name}”.",
  noSuchPage: "No page is named “{ref}” in this workspace's wiki.",
  noHeading: "{page} has no heading “{heading}”.",
  backToAll: "All pages",
  pageFailed: "Could not open the page: {reason}",
  name: "Name",
  folder: "Folder",
  folderHint: "Top level; or a folder like backend/api",
  description: "Description",
  addPage: "Add page",
  cancel: "Cancel",
  newPageHint: "Esc cancels · the page's text is written in Files, with Edit.",
  nameRequired: "A page needs a name.",
  nameTaken: "A page named “{name}” already exists.",
  created: "{name} added. Its file is {file}.",
  title: "Title",
  excerpt: "Excerpt",
  save: "Save",
  renameHint: "Links to it are rewritten: [[{from}]] becomes [[{to}]] in every page.",
  saved: "Saved. Its file is {file}.",
  sourcesHeading: "Sources ({count})",
  showSources: "Show the sources",
  hideSources: "Hide the sources",
  noSources: "No sources yet: what the page is written from.",
  addSource: "Add source",
  editSources: "Edit sources",
  removeSource: "Remove the source {name}",
  kindFile: "File",
  kindUrl: "URL",
  kindText: "Text",
  sourceKind: "Kind of source",
  sourcePath: "Path, relative to the workspace folder",
  sourceUrl: "Address",
  sourceTitle: "Title (optional)",
  sourceText: "Note, quote or requirement",
  add: "Add",
  unlistedHeading: "Unlisted pages",
  unlistedText: "Pages in {folder}/ that no entry lists in {file}, so they show nowhere else. Add one to the wiki as it is, or delete it.",
  addToWiki: "Add to the wiki",
  addToWikiOf: "Add {path} to the wiki",
  deleteOrphanOf: "Delete {path}",
  deleteOrphanAsk: "Delete {path}? The file is deleted.",
  adopted: "{name} is now in the wiki, filed in {folder}; its file stays at {file}.",
  topLevel: "the top level",
  orphanDeleted: "{path} deleted.",
  searchLabel: "Search the wiki",
  searchPlaceholder: "Search the wiki",
  noMatch: "No page holds “{query}”.",
  shownOf: "{shown} of {total} shown",
  searchFailed: "Could not search: {reason}",
  pagesTree: "Wiki pages",
  paneFooter: "{counts} · {folder}",
  menuOf: "{name}: actions",
  menuOpen: "Open",
  menuNewHere: "New page here",
  menuOpenFile: "Open file",
  menuDelete: "Delete…",
} as const;

export type Key = keyof typeof EN;
type Plural<K> = K extends `${infer B}.other` ? B : never;
export type PluralKey = Plural<Key>;

const CATALOGUES: Record<string, Record<Key, string>> = { en: EN };

export interface Words {
  locale: string;
  t(key: Key, vars?: Record<string, string | number>): string;
  plural(key: PluralKey, count: number, vars?: Record<string, string | number>): string;
}

export function words(locale: string): Words {
  const loc = supported(locale);
  const text = CATALOGUES[loc.split("-")[0] ?? "en"] ?? EN;
  const number = new Intl.NumberFormat(loc);
  const rules = new Intl.PluralRules(loc);
  const fill = (s: string, vars: Record<string, string | number> = {}): string =>
    s.replace(/\{(\w+)\}/g, (all, name: string) => {
      const v = Object.hasOwn(vars, name) ? vars[name] : undefined;
      if (v === undefined) return all;
      return typeof v === "number" ? number.format(v) : v;
    });
  return {
    locale: loc,
    t: (key, vars) => fill(text[key], vars),
    plural: (key, count, vars) => {
      const form = `${key}.${rules.select(count)}`;
      const s = form in text ? text[form as Key] : text[`${key}.other` as Key];
      return fill(s, { count, ...vars });
    },
  };
}

function supported(locale: string): string {
  try {
    return Intl.NumberFormat.supportedLocalesOf([locale]).length > 0 ? locale : "en";
  } catch {
    return "en";
  }
}
