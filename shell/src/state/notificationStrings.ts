// The words of the bell, its toasts, desktop notifications and Settings › Notifications. The shell
// has no i18n layer yet (wiki: UI component guidelines, "What exists"), so this is their English
// catalogue: named placeholders, counts by `Intl.PluralRules`, nothing concatenated in a component.

import type { NotificationKind } from "@bindings/NotificationKind";
import { fill, pluralForm } from "./catalog";
import type { SoundName, ToastDuration, ToastPosition, WorkspaceMode } from "./notificationPrefs";

const EN = {
  // The bell
  "bell.label": "Notifications",
  "bell.label.unread.one": "Notifications: {count} unread",
  "bell.label.unread.other": "Notifications: {count} unread",
  "bell.label.need.one": "{unread}, {count} needs you",
  "bell.label.need.other": "{unread}, {count} need you",
  "bell.label.dnd": "{label}. Do not disturb is on",
  "bell.title": "Notifications",
  "bell.markAll": "Mark all read",
  "bell.close": "Close notifications",
  "bell.chip.allCount": "All · {count}",
  // A chip's count while older entries are not loaded: at least that many
  "bell.count.more": "{count}+",
  "bell.chip.unread": "Unread · {count}",
  "bell.chip.needs": "Needs you · {count}",
  "bell.ws": "Workspace",
  "bell.ws.all": "All workspaces",
  "bell.ws.none": "Outside any workspace",
  "bell.today": "Today",
  "bell.yesterday": "Yesterday",
  "bell.loading": "Loading notifications…",
  "bell.error": "The notifications could not be listed: {error}",
  "bell.retry": "Retry",
  "bell.older": "Show older",
  "bell.loadingOlder": "Loading older…",
  "bell.empty.title": "You're all caught up",
  "bell.empty.text": "Agents' messages, conversations that need you, finished turns and plugin notices land here, from every workspace.",
  "bell.empty.keep": "Kept 30 days, the newest 500.",
  "bell.empty.filter": "Nothing here matches this filter.",
  "bell.settings": "Notification settings",
  // Delete all, in the foot and the head's right-click menu; its tooltip says what the workspace picker leaves it
  "bell.deleteAll": "Delete all",
  "bell.deleteAll.all": "Delete every notification, of every workspace",
  "bell.deleteAll.workspace": "Delete every notification of {workspace}",
  "bell.deleteAll.outside": "Delete every notification outside any workspace",
  "bell.earlier.one": "+ {count} earlier from this conversation",
  "bell.earlier.other": "+ {count} earlier from this conversation",
  "bell.fewer": "Hide earlier",
  "bell.unread": "Unread",
  // An entry's x: its tooltip, and its accessible name naming the entry
  "bell.dismiss": "Remove",
  "bell.dismissEntry": "Remove from notifications: {title}",
  // An entry's words after its bold title, on its line; the body goes on the next
  "entry.needs": "needs you",
  "entry.needed": "needed you",
  // How a needs-you's card settled
  "settled.answered": "✓ Answered",
  "settled.answeredSummary": "✓ Answered: {summary}",
  "settled.declined": "Declined",
  "settled.declinedSummary": "Declined: {summary}",
  "settled.expired": "Expired: the turn was stopped",
  "entry.turn": ": your turn",
  "entry.meta": "{where} · {source} · {when}",
  "entry.metaShort": "{where} · {when}",
  "entry.metaNoTime": "{where} · {source}",
  "entry.outside": "Outside any workspace",
  "entry.papote": "Papote",
  // Buttons
  "act.answer": "Answer",
  "act.open": "Open conversation",
  "act.activity": "See Activity",
  "act.pluginSettings": "Open {plugin} settings",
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
  // A pushed notification (the service worker, src/push/): Settings' test, and one that does not read
  "push.testTitle": "Papote: test notification",
  "push.testBody": "Notifications reach this device.",
  "push.genericBody": "Something new in Papote. Open it to see.",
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

/** The toasts' corners, as the window's sides (also right to left). */
export const POSITION_LABELS: Record<ToastPosition, string> = {
  "top-left": "Top left",
  "top-right": "Top right",
  "bottom-left": "Bottom left",
  "bottom-right": "Bottom right",
};

/** Each kind's row: its name, what it is, and the switches' accessible names. */
export const KIND_ROWS: Record<NotificationKind, { name: string; detail: string; toast: string; sound: string; desktop: string }> = {
  "needs-you": {
    name: "A conversation needs you",
    detail: "It waits on a question, a confirmation or a plugin to add. Button: Answer.",
    toast: "Toast when a conversation needs you",
    sound: "Sound when a conversation needs you",
    desktop: "System notification when a conversation needs you",
  },
  notify: {
    name: "A message from an agent",
    detail: "An agent's notify: a title, a text, maybe a button.",
    toast: "Toast for a message from an agent",
    sound: "Sound for a message from an agent",
    desktop: "System notification for a message from an agent",
  },
  "turn-finished": {
    name: "A turn finished",
    detail: "Your turn: the agent replied and stopped. Button: Open conversation.",
    toast: "Toast when a turn finishes",
    sound: "Sound when a turn finishes",
    desktop: "System notification when a turn finishes",
  },
  notice: {
    name: "A plugin's notice",
    detail: "E.g. a program not found, a run that exited. Button: See Activity. A permission refused outside a turn only goes to the bell and Activity.",
    toast: "Toast for a plugin's notice",
    sound: "Sound for a plugin's notice",
    desktop: "System notification for a plugin's notice",
  },
  "plugin-updated": {
    name: "A plugin updated itself",
    detail: "The update policy installed a new version. Button: Undo.",
    toast: "Toast when a plugin updates itself",
    sound: "Sound when a plugin updates itself",
    desktop: "System notification when a plugin updates itself",
  },
};

const SETTINGS = {
  "page.badgeTip": "Applies to this Papote, every workspace",
  "page.intro": "What reaches you when an agent writes, a conversation needs you, a turn finishes or a plugin has news. Everything also goes to the bell.",
  "dnd.title": "Do not disturb",
  "dnd.off": "Off",
  "dnd.hour": "For 1 hour",
  "dnd.tomorrow": "Until {time} tomorrow",
  "dnd.untilLabel": "Until",
  "dnd.untilField": "Until this time",
  "dnd.turnOn": "Turn on",
  "dnd.turnOff": "Turn off",
  "dnd.on": "On until {time}",
  "dnd.nightly": "On until {time}, every night from {start}",
  "dnd.sub": "Silences toasts, sounds and system notifications. The bell still fills and its badge still counts. It turns itself off at the time you chose.",
  "dnd.badTime": "Write a time such as {time}.",
  "kinds.title": "What reaches you",
  "kinds.sub": "Per kind of event. A system notification shows only while Papote is not in front: in this computer's notification centre, or on a phone's lock screen once it has notifications on.",
  "kinds.event": "Event",
  "kinds.toast": "Toast",
  "kinds.sound": "Sound",
  "kinds.desktop": "System",
  "kinds.play": "Play {sound}",
  // The "?" after the card's title, and the popover it opens (NotificationColumnsHelp.tsx)
  "kinds.help": "What the columns mean",
  "kinds.help.toast": "A small message inside Papote's window.",
  "kinds.help.sound": "The sound played for that event; the play button (▶) lets you hear it. Unless you change it under Sounds, it plays only while Papote is not in front.",
  "kinds.help.desktop": "A notification from your computer (Windows' notification centre, for example), shown outside Papote and only while Papote is not in front. It is also what reaches a phone that has notifications on.",
  "kinds.foot": "Each one is also a bell entry, always: the bell is the record. Nothing is raised for the conversation you have open while Papote is in front; its entry is marked read at once. With Papote behind another app, it reaches you like any other.",
  "desk.granted": "System notifications are allowed.",
  "desk.grantedTab": "System notifications are allowed, while Papote stays open in this browser.",
  "desk.default": "Papote needs your permission to show system notifications.",
  "desk.allow": "Allow system notifications",
  "desk.denied": "System notifications are blocked. Allow them for Papote in your browser's or system's settings.",
  "desk.unsupported": "This browser cannot show system notifications.",
  "desk.appMissing": "This Papote app cannot show system notifications yet: it needs an update that adds them.",
  "desk.checking": "Checking whether system notifications can be shown…",
  // Notifications on this device: Web Push, in a browser on a remote Papote (state/push.ts)
  "device.title": "Notifications on this device",
  "device.sub": "Alerts on this phone or computer when Papote is closed or the screen is locked: the kinds whose System switch is on, under the rules above.",
  "device.checking": "Checking whether this device can be alerted…",
  "device.statusError": "Papote could not check this device's notifications: {error}",
  "device.retry": "Retry",
  "device.on": "On: this device is alerted while Papote is not in front.",
  "device.off": "Off: nothing reaches this device while Papote is closed or the screen is locked.",
  "device.turnOn": "Turn on for this device",
  "device.turnOff": "Turn off for this device",
  "device.turningOn": "Turning on…",
  "device.turningOff": "Turning off…",
  "device.test": "Send a test",
  "device.testing": "Sending…",
  "device.dismissed": "Papote was not allowed to notify. Press Turn on again and choose Allow.",
  "device.failed": "Notifications could not be turned on: {error}",
  "device.offFailed": "This device is off, but the server could not be told: it stops sending once the subscription lapses.",
  "device.privacy": "With Show the text on, the text is encrypted for this device alone: the push service carrying it sees only when a notification is sent and roughly how long it is.",
  "test.delivered": "Sent. It should appear on this device in a moment; if it does not, check the system's notification settings for this browser.",
  "test.gone": "This device's subscription is no longer valid. Turn notifications off, then on again.",
  "test.refused": "The push service refused the test. Try again later; if it keeps refusing, turn notifications off, then on again.",
  "test.unreachable": "The server could not reach the push service. Check the server's network, then try again.",
  "test.too-soon": "A test was sent moments ago. Wait a few seconds, then try again.",
  "test.failed": "The test could not be sent: {error}",
  "why.no-https": "Notifications on this device need Papote opened over HTTPS. Open it at its https:// address.",
  "why.ios-install": "On an iPhone or iPad, add Papote to the Home Screen first: tap Share, then Add to Home Screen, and open Papote from its icon. It needs iOS 16.4 or later.",
  "why.ios-old": "This iPhone or iPad runs iOS older than 16.4, which cannot receive web notifications. Update iOS, then add Papote to the Home Screen.",
  "why.blocked": "Notifications are blocked for this site. Allow them in the browser's site settings (the icon beside the address), or on a phone in its Settings › Notifications, then come back here.",
  "why.no-push": "This browser cannot receive notifications while Papote is closed. Use a recent Chrome, Edge, Firefox or Safari.",
  "why.secret-store-locked": "The server's secret store is locked, so it cannot sign notifications. Unlock it on the server, then try again.",
  "why.secret-store-unavailable": "The server cannot use its secret store, where it keeps the key that signs notifications. Fix the secret store on the server, then try again.",
  "why.store-unavailable": "The server could not read its saved subscriptions. Restart the server, then try again.",
  "why.no-https-origin": "The server's public address is not HTTPS, so push services would refuse it. Serve Papote over HTTPS.",
  "why.unknown-push-service": "This browser's push service ({host}) is not one Papote sends to. Use Chrome, Edge, Firefox or Safari.",
  "why.bad-endpoint": "This browser gave a push address Papote does not send to. Try another browser.",
  "why.bad-keys": "This browser gave push keys that are not valid. Turn notifications off, then on again.",
  "why.session-ended": "The session ended while turning on. Sign in again, then try again.",
  "why.not-remote": "This Papote is not a remote server: the desktop app shows its own notifications.",
  "why.unavailable": "The server cannot send notifications now. Try again later.",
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
  "adv.hint": "where toasts appear, how long they stay, a nightly schedule, Needs you through Do not disturb, text in system notifications",
  "adv.position": "Toast position",
  "adv.positionNote": "The corner of Papote's window where toasts appear. On a phone they always appear at the bottom, full width. System notifications are placed by your system, not here.",
  "adv.duration": "How long a toast stays",
  "adv.seconds": "Hide after",
  "adv.durationNote": "At most three toasts at a time; a fourth pushes the oldest out, to the bell.",
  "adv.schedule": "Do not disturb by itself",
  "adv.nightly": "Every night, from {start} to {end}",
  "adv.through": "Let \"needs you\" through",
  "adv.throughDetail": "A conversation that waits on you still shows its toast and plays its sound.",
  "adv.desktop": "System notifications",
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
