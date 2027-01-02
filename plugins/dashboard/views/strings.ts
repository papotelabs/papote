// The Dashboard tab's words, by key, with named placeholders, and the locale's formats (wiki: UI
// component guidelines › Text: i18n). English only until Papote gives plugins catalogues: a
// locale without its own falls back to `en`; numbers, plurals and sorting follow the view's locale.

import { fillerFor, formats, supported } from "@papote/plugin/view";

const EN = {
  loading: "Reading the dashboards…",
  title: "Dashboard",
  barLabel: "Dashboards",
  barActions: "Dashboard actions",
  newDashboard: "New dashboard",
  dashboardMenu: "Actions for {name}",
  details: "Rename or change icon…",
  moveLeft: "Move left",
  moveRight: "Move right",
  deleteDashboard: "Delete…",
  addPanel: "Add a panel",
  gridLabel: "Panels of {name}",
  emptyTitle: "No panels yet",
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
  panelActions: "Actions for {title}",
  menuFrom: "From {plugin}",
  menuWidth: "Width",
  menuHeight: "Height",
  moveEarlier: "Move earlier",
  moveLater: "Move later",
  moveTo: "Move to dashboard",
  moveToFull: "{name} (full)",
  remove: "Remove",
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
  // Panels of one plugin titled alike (two URL checks): each region's name says which it is, in reading order.
  frameTwin: "{title} ({n} of {count})",
  contextTooLarge: "Not saved: with this setting the panel is given {size}, and a lent panel is given {max} at most.",
  announceWidth: "{title}: width {size}.",
  announceHeight: "{title}: height {size}.",
  announceMoved: "{title} moved to place {place}.",
  announceRemoved: "{title} removed.",
  announceTransferred: "{title} moved to {name}.",
  openDashboard: "Open it",
  announceDashboardMoved: "{name} moved to place {place}.",
  addIt: "Add it…",
  listFailed: "Could not ask which plugins lend panels: {reason}",
  noteTitle: "Note",
  todosTitle: "Todos",
  // A button's `label` (its accessible name) starts with the words the button shows (WCAG 2.5.3,
  // Label in Name), then names its panel: tagChangeOf. A Note's head has icon buttons only.
  editTextOf: "Edit text of {title}",
  noteEmpty: "Nothing written yet",
  noteWrite: "Write the note",
  titleField: "Title",
  textField: "Text, in Markdown",
  noteSize: "{size} of {max} · Esc cancels",
  noteEsc: "Esc cancels",
  noteSecret: "A note is plain text in a file the workspace may share: never put a secret in it.",
  configTooLarge: "Not saved: the settings are {size}, and a panel keeps {max} at most.",
  configNotObject: "Not saved: a panel's settings are an object of named values.",
  noteTooLarge: "Not saved: the note is {size}, and a panel keeps {max} at most. Shorten it, or raise the limit in the Dashboard's settings.",
  save: "Save",
  cancel: "Cancel",
  newTodo: "New todo in {title}",
  addTodo: "Add a todo",
  add: "Add",
  deleteTodo: "Delete “{text}”",
  doneCount: "{done} of {total} done",
  nothingToDo: "No todos yet",
  clearDone: "Clear done",
  todosUnreadable: "These todos cannot be read: they are not text with a done mark.",
  todosFailed: "Could not save the todos: {reason}",
  saveFailed: "Could not save the layout: {reason} The dashboard shows the last saved layout.",
  noteSaveFailed: "Could not save the note: {reason}",
  detailsFailed: "Could not save the name and icon: {reason}",
  saving: "Saving the dashboard…",
  saved: "Dashboard saved",
  noRoom: "There is no room: a panel would go below the grid's last row.",
  conflict: "Your last change was not saved: this workspace's dashboards changed since you read them (another window, a git pull or another editor). The page was read again; make your change again if you still want it.",
  unreadable: "Could not read this workspace's dashboards: .papote/dashboard/dashboards.json: {reason}",
  unreadableHint: "Nothing is saved over .papote/dashboard/dashboards.json: until it can be read, the dashboard is empty and cannot be changed.",
  retry: "Retry",
  openFolder: "Open the file's folder",
  readFailed: "Could not read this workspace's dashboards: {reason}",
  missingDashboards: "Dashboards not loaded",
  missingPanel: "Panel not loaded",
  missingPanels: "Panels of other plugins not loaded",
  noSuchTitle: "No such dashboard",
  noSuchText: "This workspace has no such dashboard; it may have been removed.",
  openFirst: "Open the first one",
  chooserLabel: "Add a panel here: {columns} wide",
  chooserLoading: "Loading the workspace's plugins…",
  chooserOwn: "Dashboard",
  chooserSearch: "Search panels",
  chooserList: "Panels",
  chooserNone: "No panel matches “{query}”.",
  noteDescription: "Markdown you write, shown rendered.",
  todosDescription: "A todo list of its own: each Todos panel keeps a separate list.",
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
  "deletePanels.one": "Its {count} panel is deleted too.",
  "deletePanels.other": "Its {count} panels are deleted too.",
  "todosCount.one": "{count} todo",
  "todosCount.other": "{count} todos",
  deleteEmpty: "It holds no panel.",
  delete: "Delete",
  removeTitle: "Remove {title}?",
  "removeTodos.one": "Its {count} todo is deleted too.",
  "removeTodos.other": "Its {count} todos are deleted too.",
  removeNote: "Its text is deleted too.",
  removeAutomated: "Its prompt and its last output on this computer are deleted too.",
  automate: "Have an agent write it…",
  editAutomationOf: "Edit automation of {title}",
  runNowOf: "Run now: {title}",
  formIntro: "An agent writes this note: each run replaces its text with the agent's answer.",
  promptField: "Prompt",
  promptCount: "{count} of {max} characters",
  agentField: "Agent",
  triggerField: "When it runs",
  triggerManual: "Only when Run now is pressed",
  triggerEvery: "Every few hours",
  triggerStart: "When Papote starts",
  triggerDaily: "Every day at a set time",
  hoursField: "Hours between runs",
  timeField: "Time (HH:MM, 24-hour)",
  automationLocal: "Runs only on this computer until each teammate approves it.",
  makeManual: "Make it a manual note",
  promptEmpty: "Write what each run asks the agent.",
  promptTooLong: "{count} characters: {max} at most.",
  hoursBad: "A whole number from 1 to 168.",
  timeBad: "Write it HH:MM, from 00:00 to 23:59.",
  automationTooLarge: "Not saved: the settings are {size}, and a panel keeps {max} at most. Shorten the prompt, or raise the limit in the Dashboard's settings.",
  savedNotApproved: "Saved, but not approved in the same press. Press Run here to run it on this computer.",
  noteAutomatedSince: "Not saved: this note was automated since you opened it, so its text would not be shown. Copy your text, then press Cancel.",
  wordChecking: "Checking",
  wordNever: "Never run",
  wordRunning: "Running",
  wordDone: "Done",
  wordFailed: "Failed",
  wordSkipped: "Skipped",
  wordNotHere: "Not running here",
  wordChanged: "Changed",
  wordCannot: "Cannot run",
  stChecking: "Checking whether it runs on this computer…",
  stNever: "Not run yet.",
  stNeverManual: "Not run yet. Runs when you press Run now.",
  stNeverStart: "Not run yet. Runs at the next Papote start.",
  stRunning: "Running since {time} with {agent}…",
  stDone: "Updated {when}.",
  stFailed: "Failed {when}: {error}",
  stFailedBare: "Failed {when}.",
  stNext: "Next: {when}.",
  stSkipped: "Skipped at {time}: the previous run was still going.",
  stSkippedDay: "Skipped {when}: the previous run was still going.",
  stNotHere: "Not running on this computer.",
  stChanged: "Changed outside Papote: approve to run it here.",
  blNoCapability: "The Dashboard plugin may not run agents: grant it “Runs agents on its own”.",
  blUnknownAgent: "The agent {name} is not in this workspace.",
  blProvider: "{name} is not configured.",
  blNoFolder: "This workspace has no folder, or its folder is gone.",
  blPlugin: "The Dashboard plugin is not running in this workspace.",
  blOther: "It cannot run now: {reason}.",
  blUnavailable: "Automated notes cannot run here: {reason}",
  blRefused: "Papote did not take this automation: {message}",
  theProvider: "The agent's provider",
  linkGrant: "Open the Dashboard's permissions",
  linkAgents: "Settings › Agents",
  linkProviders: "Settings › Providers",
  linkWorkspace: "Settings › This workspace",
  openRun: "Open the run",
  openLastRun: "Open the last run",
  stop: "Stop",
  runHere: "Run here",
  turnOff: "Turn off on this computer",
  noOutput: "No output on this computer yet.",
  outputUnreadable: "The last output on this computer cannot be read.",
  missingOutput: "Output not loaded",
  outputsFailed: "Could not read the automated notes' outputs: {reason}",
  wordNotLoaded: "Not loaded",
  stNotLoaded: "Its state on this computer is not loaded.",
  statesFailed: "Could not read the automated notes' states: {reason}",
  runStarted: "{title}: run started",
  runDone: "{title} updated",
  runStoppedHere: "{title}: run stopped",
  runFailed: "{title}: the run failed: {error}",
  runFailedBare: "{title}: the run failed.",
  actChanged: "The automation changed since it was shown: nothing was approved. Check it, then press again.",
  actNoGesture: "Papote took no press for this: press again.",
  actFailed: "Could not do it: {reason}",
  alreadyRunning: "A run was going already.",
  dayToday: "today {time}",
  dayTomorrow: "tomorrow {time}",
  dayYesterday: "yesterday {time}",
  dayOther: "{day} {time}",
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
  needsYouTitle: "Needs you",
  needsYouDescription: "The conversations waiting on you: a question, an approval, a paused turn or your next message.",
  workingTitle: "Working now",
  workingDescription: "The conversations whose turn runs now, with its steps and cost against their allowance.",
  spendTitle: "Spend",
  spendDescription: "What the conversations cost today and over the last 7 days, and which spent most.",
  byTagTitle: "By tag",
  byTagDescription: "The open conversations carrying a tag you choose.",
  convLoading: "Reading the conversations…",
  convFailed: "Could not read the conversations: {reason}",
  convUnreadable: "the answer was not a list of conversations",
  convDenied: "The Dashboard may not see this workspace's conversations: grant it “Sees this workspace's conversations” in its permissions.",
  convDeniedWord: "No access",
  missingConversations: "Conversations not loaded",
  untitled: "Untitled conversation",
  "convMore.one": "{count} more",
  "convMore.other": "{count} more",
  needsYouLabel: "Conversations that need you",
  needsYouEmptyTitle: "Nothing waits on you",
  needsYouEmptyText: "A conversation that asks a question, waits for an approval or for your next message shows here.",
  waitApproval: "Waits for an approval",
  waitQuestion: "Asks you a question",
  waitCap: "Paused at its cap",
  waitOther: "Needs you",
  waitYourTurn: "Your turn",
  workingLabel: "Conversations working now",
  workingEmptyTitle: "Nothing is working",
  workingEmptyText: "A conversation shows here while its turn runs.",
  workingLine: "{agent} · {steps} · {cost}",
  "workingSteps.one": "{count} step",
  "workingSteps.other": "{count} steps",
  workingStepsOf: "{steps} of {allowance} steps",
  workingCost: "{cost} of {allowance}",
  agentAssistant: "Assistant",
  spendToday: "Today",
  spendWeek: "Last 7 days",
  spendTodayPartial: "Today (partial)",
  spendWeekPartial: "Last 7 days (partial)",
  spendByField: "Top 5 by",
  spendByConversation: "Conversation",
  spendByAgent: "Agent",
  spendTopConversation: "Spent most over the last 7 days, by conversation",
  spendTopAgent: "Spent most over the last 7 days, by agent",
  spendLine: "{week} · today {today}",
  spendEmpty: "Nothing spent in the last 7 days.",
  spendCap: "Cap per turn: {usd} on a pay-per-token provider, or {plan} of the plan's 5-hour window.",
  spendBoth: "{usd} · {plan}",
  spendNoCap: "No cap per turn on cost.",
  spendPartial: "Counts the {count} most recently active conversations.",
  spendSaveFailed: "Could not save the choice: {reason}",
  noAgent: "No agent",
  tagField: "Tag",
  tagPlaceholder: "Example: pr-ready",
  tagShow: "Show",
  tagEmptyTitle: "Which tag?",
  tagEmptyText: "Choose a tag: the open conversations carrying it show here.",
  tagShown: "Tag",
  tagChange: "Change tag",
  tagChangeOf: "Change tag of {title}",
  tagSaveFailed: "Could not save the tag: {reason}",
  byTagLabel: "Open conversations tagged {tag}",
  byTagEmptyTitle: "No open conversation is tagged {tag}",
  byTagEmptyText: "Done and ended conversations are left out.",
  stateNeedsYou: "Needs you",
  stateInterrupted: "Interrupted",
  stateYourTurn: "Your turn",
  stateWorking: "Working",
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
  /** A size with its unit, as the SDK's formatters write it: `17.4 kB`. */
  bytes(bytes: number): string;
  /** An amount in millionths of a US dollar, as dollars: `$1.24`, `$0.034` under a dollar. */
  usd(micros: number): string;
  /** A use of a subscription plan's 5-hour window, in millionths of a percent point (5 % is 5_000_000): `5 %`, `0.4 %`. */
  plan(micros: number): string;
  /** A time of day, in this computer's local time. */
  time(ms: number): string;
  /** A moment in local time, relative within a week: "today 07:30", "tomorrow 07:30", "Monday 07:30", else the date. */
  when(ms: number, now: number): string;
}

/** How many calendar days `ms` is after `now` in local time (0: the same day; negative: before). */
export function daysApart(ms: number, now: number): number {
  const day = (t: number) => {
    const d = new Date(t);
    return Date.UTC(d.getFullYear(), d.getMonth(), d.getDate());
  };
  return Math.round((day(ms) - day(now)) / 86_400_000);
}

export function words(locale: string): Words {
  const loc = supported(locale);
  const text = catalogue(loc);
  const number = new Intl.NumberFormat(loc);
  const rules = new Intl.PluralRules(loc);
  const fill = fillerFor(loc);
  const format = formats(loc);
  const weekday = new Intl.DateTimeFormat(loc, { weekday: "long" });
  const date = new Intl.DateTimeFormat(loc, { dateStyle: "medium" });
  const dollars = new Intl.NumberFormat(loc, { style: "currency", currency: "USD", minimumFractionDigits: 2, maximumFractionDigits: 2 });
  // Under a dollar a third digit counts: a turn often costs less than a cent.
  const cents = new Intl.NumberFormat(loc, { style: "currency", currency: "USD", minimumFractionDigits: 2, maximumFractionDigits: 3 });
  // A percent of the plan: one decimal under 10 (a turn is often a fraction), whole above.
  const tenth = new Intl.NumberFormat(loc, { maximumFractionDigits: 1 });
  const whole = new Intl.NumberFormat(loc, { maximumFractionDigits: 0 });
  return {
    time: (ms) => format.time(ms),
    when: (ms, now) => {
      const time = format.time(ms);
      const apart = daysApart(ms, now);
      if (apart === 0) return fill(text.dayToday, { time });
      if (apart === 1) return fill(text.dayTomorrow, { time });
      if (apart === -1) return fill(text.dayYesterday, { time });
      return fill(text.dayOther, { day: (Math.abs(apart) < 7 ? weekday : date).format(ms), time });
    },
    locale: loc,
    t: (key, vars) => fill(text[key], vars),
    plural: (key, count, vars) => {
      const form = `${key}.${rules.select(count)}`;
      const s = Object.hasOwn(text, form) ? text[form as Key] : text[`${key}.other` as Key];
      return fill(s, { count, ...vars });
    },
    count: (n) => number.format(n),
    bytes: (bytes) => format.bytes(bytes),
    usd: (micros) => (micros > 0 && micros < 1_000_000 ? cents : dollars).format(micros / 1_000_000),
    plan: (micros) => {
      const points = Math.max(0, micros) / 1_000_000;
      if (points > 0 && points < 0.1) return `<${tenth.format(0.1)} %`;
      return `${(points < 10 ? tenth : whole).format(points)} %`;
    },
  };
}
