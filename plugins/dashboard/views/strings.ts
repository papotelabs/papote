// The Dashboard tab's words, by key, with named placeholders, and the locale's formats (wiki: UI
// component guidelines › Text: i18n). English only until Papote gives plugins catalogues: a
// locale without its own falls back to `en`; numbers, plurals and sorting follow the view's locale.

const EN = {
  loading: "Reading the dashboards…",
  barLabel: "Dashboards",
  newDashboard: "New dashboard",
  dashboardMenu: "Rename, change the icon of or delete {name}",
  details: "Rename or change icon…",
  deleteDashboard: "Delete…",
  addPanel: "Add a panel",
  switchDashboard: "Dashboard: {name}. Switch dashboard",
  gridLabel: "Panels of {name}",
  firstRun: "A panel is a small view on this page: a note, a todo list, or what another plugin lends.",
  "free.one": "{count} column free",
  "free.other": "{count} columns free",
  freeRows: "{columns} · {rows} free",
  "columns.one": "{count} column",
  "columns.other": "{count} columns",
  "rows.one": "{count} row",
  "rows.other": "{count} rows",
  widthQuarter: "Quarter",
  widthHalf: "Half",
  widthThree: "Three quarters",
  widthFull: "Full",
  heightFit: "Fits its content",
  sizeLabel: "{width} · {height}",
  menuLabel: "{title}: size, place, removal",
  menuWidth: "Width: {size}",
  menuHeight: "Height: {size}",
  moveEarlier: "Move earlier",
  moveLater: "Move later",
  remove: "Remove",
  editPanel: "Edit {title}: size, place, removal",
  lentBy: "{plugin}",
  scrollable: "{title}, scrollable",
  loadingPanel: "Loading {title}…",
  slotFallback: "This panel could not be shown.",
  pluginFailed: "The {plugin} plugin did not load: {message}. The panel comes back when it loads.",
  stateNotAdded: "Not added",
  stateNotOffered: "No longer offered",
  stateSwitchedOff: "Switched off",
  stateFailed: "Plugin not loaded",
  notAdded: "This panel comes from the {plugin} plugin, which this workspace does not use.",
  notOffered: "The {plugin} plugin no longer offers this panel.",
  broken: "The {plugin} plugin no longer offers this panel as it is: {message}",
  switchedOff: "This panel is switched off in the {plugin} plugin's settings.",
  pluginSettings: "Open its settings",
  frameLent: "{title}, lent by {plugin}",
  frameFrom: "{title}, from {plugin}",
  contextTooLarge: "Not saved: with this setting the panel is given {size} KB, and a lent panel is given {max} KB at most.",
  announceWidth: "{title}: width {size}.",
  announceHeight: "{title}: height {size}.",
  announceMoved: "{title} moved to place {place}.",
  announceRemoved: "{title} removed.",
  announceDashboardMoved: "{name} moved to place {place}.",
  addIt: "Add it…",
  listFailed: "Could not ask which plugins lend panels: {reason}",
  noteTitle: "Note",
  todosTitle: "Todos",
  editText: "Edit text",
  editTextOf: "Edit the text of {title}",
  noteEmpty: "Nothing written yet.",
  titleField: "Title",
  textField: "Text, in Markdown",
  noteSize: "{size} of {max} KB · Esc cancels",
  noteSecret: "A note is plain text in a file the workspace may share: never put a secret in it.",
  configTooLarge: "Not saved: the settings are {size} KB, and a panel keeps {max} KB at most.",
  noteTooLarge: "Not saved: the note is {size} KB, and a panel keeps {max} KB at most. Shorten it, or raise the limit in the Dashboard's settings.",
  save: "Save",
  cancel: "Cancel",
  newTodo: "New todo in {title}",
  addTodo: "Add a todo",
  add: "Add",
  deleteTodo: "Delete “{text}”",
  doneCount: "{done} of {total} done",
  nothingToDo: "Nothing to do.",
  clearDone: "Clear done",
  todosUnreadable: "This list cannot be read: its items are not text with a done mark.",
  todosFailed: "Could not save the todos: {reason}",
  saveFailed: "Could not save the layout: {reason} The dashboard shows the last saved layout.",
  conflict: "Your last change was not saved: this workspace's dashboards changed since you read them (another window, a git pull or another editor). The page was read again; make your change again if you still want it.",
  unreadable: "Could not read this workspace's dashboards: .papote/dashboard/dashboards.json: {reason}. Nothing is saved over it; until it can be read, the dashboard is empty and cannot be changed.",
  readOnly: "Read-only: panels can be added once the file can be read.",
  tryAgain: "Try again",
  openFolder: "Open the file's folder",
  readFailed: "Could not read this workspace's dashboards: {reason}",
  noSuchTitle: "No such dashboard",
  noSuchText: "This workspace has no such dashboard; it may have been removed.",
  openFirst: "Open the first one",
  chooserLabel: "Add a panel here: {columns} wide",
  chooserLoading: "Loading the workspace's plugins…",
  chooserOwn: "Dashboard",
  choiceDetail: "{description} · {size}",
  noteDescription: "Markdown you write, shown rendered.",
  todosDescription: "A to-do list of its own: each Todos panel keeps a separate list.",
  chooserFailed: "The {plugin} plugin did not load: {message}. Its panels are listed here again once it loads.",
  chooserFull: "This dashboard holds {count} panels, the most it may (setting “Most panels on a dashboard”).",
  detailsTitle: "Rename or change icon",
  nameField: "Name",
  iconField: "Icon",
  nameEmpty: "A dashboard needs a name.",
  deleteTitle: "Delete {name}?",
  deleteBody: "Its {panels} and {todos} are deleted too.",
  "panelsCount.one": "{count} panel",
  "panelsCount.other": "{count} panels",
  "todosCount.one": "{count} todo item",
  "todosCount.other": "{count} todo items",
  deleteEmpty: "It holds no panel.",
  delete: "Delete",
  removeTitle: "Remove {title}?",
  "removeTodos.one": "Its {count} item is deleted too.",
  "removeTodos.other": "Its {count} items are deleted too.",
  removeNote: "Its text is deleted too.",
  atLimit: "This workspace holds {count} dashboards, the most it may (setting “Most dashboards in a workspace”).",
  iconDashboard: "Dashboard",
  iconKanban: "Board",
  iconHouse: "House",
  iconCheck: "Checklist",
  iconFile: "Document",
  iconBell: "Bell",
  iconGlobe: "Globe",
  iconBrain: "Brain",
  iconBot: "Bot",
  iconCoins: "Coins",
  iconEye: "Eye",
  iconKey: "Key",
  iconPalette: "Palette",
  iconPackage: "Package",
  iconWrench: "Wrench",
  iconMonitor: "Monitor",
  iconPlay: "Play",
  iconFolder: "Folder",
  iconSearch: "Search",
} as const;

export type Key = keyof typeof EN;
type Plural<K> = K extends `${infer B}.other` ? B : never;
export type PluralKey = Plural<Key>;

const CATALOGUES: Record<string, Record<Key, string>> = { en: EN };

/** The words of a locale's language; English when there is none (an own key only: a locale is input). */
function catalogue(loc: string): Record<Key, string> {
  const language = loc.split("-")[0] ?? "en";
  return Object.hasOwn(CATALOGUES, language) ? (CATALOGUES[language] ?? EN) : EN;
}

export interface Words {
  locale: string;
  t(key: Key, vars?: Record<string, string | number>): string;
  plural(key: PluralKey, count: number, vars?: Record<string, string | number>): string;
  count(n: number): string;
  /** A size in KB with one decimal: `17.4`. */
  kb(bytes: number): string;
}

export function words(locale: string): Words {
  const loc = supported(locale);
  const text = catalogue(loc);
  const number = new Intl.NumberFormat(loc);
  const decimal = new Intl.NumberFormat(loc, { maximumFractionDigits: 1, minimumFractionDigits: 1 });
  const rules = new Intl.PluralRules(loc);
  const fill = (s: string, vars: Record<string, string | number> = {}) =>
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
      const s = Object.hasOwn(text, form) ? text[form as Key] : text[`${key}.other` as Key];
      return fill(s, { count, ...vars });
    },
    count: (n) => number.format(n),
    kb: (bytes) => decimal.format(bytes / 1024),
  };
}

function supported(locale: string): string {
  try {
    return Intl.NumberFormat.supportedLocalesOf([locale]).length > 0 ? locale : "en";
  } catch {
    return "en";
  }
}
