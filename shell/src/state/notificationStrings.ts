// The words of the bell, its toasts, desktop notifications and Settings › Notifications. The shell
// has no i18n layer yet (wiki: UI component guidelines, "What exists"), so this is their English
// catalogue: named placeholders, counts by `Intl.PluralRules`, nothing concatenated in a component.

import type { NotificationKind } from "@bindings/NotificationKind";
import { fill, pluralForm } from "./catalog";
import type { SoundName, ToastDuration, WorkspaceMode } from "./notificationPrefs";

const EN = {
  // The bell
  "bell.label": "Notifications",
  "bell.label.unread.one": "Notifications: {count} unread",
  "bell.label.unread.other": "Notifications: {count} unread",
  "bell.label.need.one": "{unread}, {count} needs you",
  "bell.label.need.other": "{unread}, {count} need you",
  "bell.label.dnd": "{label}. Do not disturb is on",
  "bell.title": "Notifications",
  "bell.new": "{count} new",
  "bell.markAll": "Mark all read",
  "bell.close": "Close notifications",
  "bell.chip.all": "All",
  "bell.chip.allCount": "All · {count}",
  "bell.chip.unread": "Unread · {count}",
  "bell.chip.needs": "Needs you · {count}",
  "bell.ws": "Workspace",
  "bell.ws.all": "All workspaces",
  "bell.ws.none": "Outside any workspace",
  "bell.today": "Today",
  "bell.yesterday": "Yesterday",
  "bell.loading": "Loading notifications…",
  "bell.error": "The notifications could not be listed: {error}",
  "bell.retry": "Try again",
  "bell.older": "Show older",
  "bell.loadingOlder": "Loading older…",
  "bell.empty.title": "You're all caught up",
  "bell.empty.text": "Agents' messages, conversations that need you, finished turns and plugin notices land here, from every workspace.",
  "bell.empty.keep": "Kept 30 days, the newest 500.",
  "bell.empty.filter": "Nothing here matches this filter.",
  "bell.foot": "Every workspace",
  "bell.settings": "Notification settings",
  "bell.earlier.one": "+ {count} earlier from this conversation",
  "bell.earlier.other": "+ {count} earlier from this conversation",
  "bell.fewer": "Hide earlier",
  "bell.unread": "Unread",
  // An entry's words after its bold title
  "entry.needs": "needs you",
  "entry.needsBody": "needs you: {body}",
  "entry.needed": "needed you",
  "entry.neededBody": "needed you: {body}",
  // How a needs-you's card settled
  "settled.answered": "✓ Answered",
  "settled.answeredSummary": "✓ Answered: {summary}",
  "settled.declined": "Declined",
  "settled.declinedSummary": "Declined: {summary}",
  "settled.expired": "Expired: the turn was stopped",
  "entry.turn": ": your turn.",
  "entry.turnBody": ": your turn. {body}",
  "entry.notice": ": {body}",
  "entry.meta": "{where} · {source} · {when}",
  "entry.metaShort": "{where} · {when}",
  "entry.metaNoTime": "{where} · {source}",
  "entry.outside": "Outside any workspace",
  "entry.plugin": "{plugin} plugin",
  "entry.papote": "Papote",
  // Buttons
  "act.answer": "Answer",
  "act.open": "Open conversation",
  "act.activity": "See Activity",
  "act.close": "Close",
  // A bell row pressed as a whole: its name, the entry's words following through aria-describedby
  "row.open": "Open conversation: {title}",
  "row.activity": "See Activity: {title}",
  "row.link": "{label}: {title}",
  "act.runs": "Runs {command} when you press it",
  "act.runsShort": "runs {command}",
  "act.loading": "Loading the workspace's commands…",
  "act.unavailable": "{command} is not available here now: its plugin is not added, not running, or its command does not apply.",
  // Toast titles
  "toast.needs": "{title} needs you",
  "toast.turn": "{title}: your turn",
  "toast.region": "Notifications",
  // Desktop notifications without their text
  "desk.hidden": "{workspace}: {kind}",
  "desk.papote": "Papote",
  // Kinds in words
  "kind.needs-you": "a conversation needs you",
  "kind.notify": "a message from an agent",
  "kind.turn-finished": "a turn finished",
  "kind.notice": "a plugin's notice",
  "kind.plugin-updated": "a plugin updated itself",
  "act.undo": "Undo",
  // The "Conversation prepared" card once the person rejected that conversation
  "card.rejected": "✕ Rejected",
  // Do not disturb in the status bar
  "dnd.until": "Do not disturb until {time}",
  "dnd.open": "Do not disturb until {time}: open its settings",
} as const;

export type NotificationStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function nt(key: NotificationStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}

/** A counted text: `base.one` or `base.other` by the locale's rules, `{count}` filled. */
export function ntCount(base: "bell.label.unread" | "bell.label.need" | "bell.earlier", count: number, values: Record<string, string | number> = {}): string {
  return fill(EN[`${base}.${pluralForm(count)}`], { ...values, count });
}

/** A kind in words, lower case: "a conversation needs you". */
export function kindWords(kind: NotificationKind): string {
  return EN[`kind.${kind}`];
}

/* ---------- Settings › Notifications ---------- */

export const SOUND_LABELS: Record<SoundName, string> = {
  chime: "Chime",
  knock: "Knock",
  pop: "Pop",
  tick: "Tick",
  bell: "Bell",
  marimba: "Marimba",
};

export const MODE_LABELS: Record<WorkspaceMode, string> = {
  everything: "Everything (default)",
  "needs-me": "Only when it needs me",
  "bell-only": "Bell only",
};

export const DURATION_LABELS: Record<ToastDuration, { label: string; detail: string }> = {
  "all-10s": {
    label: "Every toast hides after the time below",
    detail: "Needs you included; the bell keeps them. The time counts only while Papote is in front, and pauses under the pointer.",
  },
  "turn-6s": { label: "Only a finished turn hides after the time below; the others stay until closed", detail: "" },
  stay: { label: "Every toast stays until closed", detail: "" },
};

/** Each kind's row: its name, what it is, and the switches' accessible names. */
export const KIND_ROWS: Record<NotificationKind, { name: string; detail: string; toast: string; sound: string; desktop: string }> = {
  "needs-you": {
    name: "A conversation needs you",
    detail: "It waits on a question, a confirmation or a plugin to add. Button: Answer.",
    toast: "Toast when a conversation needs you",
    sound: "Sound when a conversation needs you",
    desktop: "Desktop notification when a conversation needs you",
  },
  notify: {
    name: "A message from an agent",
    detail: "An agent's notify: a title, a text, maybe a button.",
    toast: "Toast for a message from an agent",
    sound: "Sound for a message from an agent",
    desktop: "Desktop notification for a message from an agent",
  },
  "turn-finished": {
    name: "A turn finished",
    detail: "Your turn: the agent replied and stopped. Button: Open conversation.",
    toast: "Toast when a turn finishes",
    sound: "Sound when a turn finishes",
    desktop: "Desktop notification when a turn finishes",
  },
  notice: {
    name: "A plugin's notice",
    detail: "E.g. a permission refused outside a turn, a run that exited. Button: See Activity.",
    toast: "Toast for a plugin's notice",
    sound: "Sound for a plugin's notice",
    desktop: "Desktop notification for a plugin's notice",
  },
  "plugin-updated": {
    name: "A plugin updated itself",
    detail: "The update policy installed a new version. Button: Undo.",
    toast: "Toast when a plugin updates itself",
    sound: "Sound when a plugin updates itself",
    desktop: "Desktop notification when a plugin updates itself",
  },
};

const SETTINGS = {
  "page.badgeTip": "Applies to this Papote, every workspace",
  "page.intro": "What reaches you when an agent writes, a conversation needs you, a turn finishes or a plugin has news. Everything also goes to the bell.",
  "dnd.title": "Do not disturb",
  "dnd.off": "Off",
  "dnd.hour": "For 1 hour",
  "dnd.tomorrow": "Until 8:00 tomorrow",
  "dnd.untilLabel": "Until",
  "dnd.untilField": "Until this time",
  "dnd.turnOn": "Turn on",
  "dnd.turnOff": "Turn off",
  "dnd.on": "On until {time}",
  "dnd.nightly": "On until {time}, every night from 22:00",
  "dnd.sub": "Silences toasts, sounds and desktop notifications. The bell still fills and its badge still counts. It turns itself off at the time you chose.",
  "dnd.badTime": "Write a time such as 17:00.",
  "kinds.title": "What reaches you",
  "kinds.sub": "Per kind of event. Desktop notifications show only while Papote is not in front.",
  "kinds.event": "Event",
  "kinds.toast": "Toast",
  "kinds.sound": "Sound",
  "kinds.desktop": "Desktop",
  "kinds.play": "Play {sound}",
  "kinds.foot": "Each one is also a bell entry, always: the bell is the record. Nothing is raised for the conversation you have open while Papote is in front; its entry is marked read at once. With Papote behind another app, it reaches you like any other.",
  "desk.granted": "Desktop notifications are allowed.",
  "desk.default": "Papote needs your permission to show desktop notifications.",
  "desk.allow": "Allow desktop notifications",
  "desk.denied": "Desktop notifications are blocked. Allow them for Papote in your browser's or system's settings.",
  "desk.unsupported": "This browser cannot show desktop notifications.",
  "desk.appMissing": "This Papote app cannot show desktop notifications yet: it needs an update that adds them.",
  "desk.checking": "Checking whether desktop notifications can be shown…",
  "sounds.title": "Sounds",
  "sounds.volume": "Volume",
  "sounds.away": "Only when Papote is not in front",
  "sounds.awayDetail": "In front, the toast is enough. Off: sounds play always.",
  "sounds.sub": "Six short built-in sounds, under a second each: Chime, Knock, Pop, Tick, Bell, Marimba. ▶ plays one at the volume above. Two sounds within 2 seconds play once.",
  "ws.title": "Workspaces",
  "ws.sub": "Quieten one workspace without touching the others. Its entries still go to the bell.",
  "ws.field": "Notifications from {workspace}",
  "ws.none": "No workspace yet.",
  "adv.title": "Advanced",
  "adv.hint": "how long toasts stay, a nightly schedule, Needs you through Do not disturb, text in desktop notifications",
  "adv.duration": "How long a toast stays",
  "adv.seconds": "Hide after",
  "adv.durationNote": "At most three toasts at a time; a fourth pushes the oldest out, to the bell.",
  "adv.schedule": "Do not disturb by itself",
  "adv.nightly": "Every night, from 22:00 to 8:00",
  "adv.through": "Let \"needs you\" through",
  "adv.throughDetail": "A conversation that waits on you still shows its toast and plays its sound.",
  "adv.desktop": "Desktop notifications",
  "adv.showText": "Show the text",
  "adv.showTextDetail": "Off: only \"Dev: a conversation needs you\", for a shared screen.",
  "adv.system": "The system's own settings can still block them; Papote asks for the permission when you allow them above.",
  "adv.keep": "The bell keeps the newest 500 notifications, 30 days, in every window and after a restart.",
  "default": "default",
  "defaultOff": "default off",
  "local": "Kept on this computer, not in the workspace's files: every window of this Papote shares them.",
  "unsaved": "This computer refused to keep the choice: it holds until Papote closes.",
} as const;

export type NotificationSettingsKey = keyof typeof SETTINGS;

/** A Settings › Notifications text, its placeholders filled. */
export function ns(key: NotificationSettingsKey, values: Record<string, string | number> = {}): string {
  return fill(SETTINGS[key], values);
}
