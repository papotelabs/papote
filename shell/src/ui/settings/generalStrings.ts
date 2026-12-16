// The words of Settings › General and of This workspace's Activity card, as the other
// `*Strings.ts`: the shell's English catalogue for these cards, values put in by name, numbers in
// the locale, plurals by the locale's rules (state/catalog.ts).

import { catalogue } from "../../state/catalog";

const EN = {
  // The Papote card's update state, as the live region says it: the state only, never the relative time.
  "update.live.up-to-date": "Papote is up to date",
  "update.live.not-checked": "Not checked yet",
  "update.live.checking": "Checking for a new version",
  "update.live.available": "Papote {version} is ready to download",
  "update.live.downloading": "Downloading Papote {version}",
  "update.live.ready": "Papote {version} is ready to install",
  "update.live.error": "The update check failed: {message}",
  "update.live.not-configured": "{message}",

  // The page (General.tsx); the scope's tooltip is Updates.tsx's too
  "page.scopeTitle": "Applies to this Papote, every workspace",
  "page.intro": "Papote itself: how much output a log keeps, where new workspaces go, and how conversations get their titles.",

  // Appearance (Appearance.tsx)
  "look.scopeTitle": "Applies to this computer, every workspace",
  "look.intro": "How Papote looks on this computer.",
  "look.colours": "Colours",
  "look.theme": "Theme",
  "look.theme.system": "System (default)",
  "look.theme.light": "Light",
  "look.theme.dark": "Dark",
  "look.theme.follows": "Follows your system's light or dark mode: {mode} now.",
  "look.theme.fixed": "The same whatever your system uses.",
  "look.refused": "This computer refused to keep the choice: it holds until Papote closes.",
  "look.kept": "Kept on this computer, not in the workspace's files: each computer keeps its own.",
  "look.motion": "Motion",
  "look.animate": "Animate panels",
  "look.animate.hint": "Panels such as the conversations slide and fade as they collapse and open. Off, they do it at once. With your system's reduce motion on, they only fade.",

  // The Papote card (PapoteCard.tsx)
  "card.name": "Papote",
  "card.readFailed": "Papote's version could not be read: {message}",
  "card.reading": "Reading Papote's version…",
  "card.signed": "Signed releases only, checked before install.",
  "card.backend": "Backend papote-server {version}",
  "card.upToDate": "Papote is up to date",
  "card.checked": "· checked {ago}",
  "card.notChecked": "Not checked yet",
  "card.checking": "Checking for a new version…",
  "card.checkNow": "Check now",
  "card.checkingShort": "Checking…",
  "card.checkingPlugins": "Checking plugins…",
  // Check now's question (CheckNowButton.tsx)
  "ask.title": "Check the plugins too?",
  "ask.lede": "Papote can also check your plugin sources for new versions. If an update is found, Papote shows what it would install and asks first.",
  "ask.all": "Papote and plugins",
  "ask.papote": "Papote only",
  "ask.cancel": "Cancel",
  "card.available": "Papote {version} is ready to download",
  "card.download": "Download",
  "card.downloadNote": "You can keep working while it downloads. Papote asks before it restarts.",
  "card.downloading": "Downloading {version}",
  "card.downloadingLabel": "Downloading Papote {version}",
  "card.size": "· {size}",
  "card.cancel": "Cancel",
  "card.thenInstalls": "You can keep working. Then it installs and restarts once no conversation is running.",
  "card.asksFirst": "You can keep working. Papote asks before it restarts.",
  "card.ready": "Papote {version} is ready to install",
  "card.install": "Install and restart",
  "card.installing": "Installing…",
  "card.installNote": "Papote closes while it installs and reopens on its own. Your conversations and settings are kept.",
  "card.later": "Later",
  "card.laterTitle": "Takes the dot off the Settings gear until Papote starts again",
  "card.news": "What's new",

  // Advanced: the update settings (GeneralAdvanced.tsx)
  "adv.hint": "update channel, checks, installs",
  "adv.loading": "Reading the update settings…",
  "adv.readFailed": "The update settings could not be read: {message}",
  "adv.notSaved": "Not saved: {message}",
  "adv.plugins": "Plugin updates have their own policy in {link}.",
  "adv.pluginsLink": "Marketplace › Advanced",
  "adv.default": "default",
  "channel.title": "Update channel",
  "channel.stable": "Stable",
  "channel.stable.hint": "Tested releases.",
  "channel.beta": "Beta",
  "channel.beta.hint": "New features a few weeks early; may have bugs. Back on Stable, you wait for the next stable release.",
  "channel.beta.badge": "beta",
  "channel.note": "From the Papote release repository, signed with Papote's release key.",
  "check.title": "Check for Papote updates",
  "check.start-and-daily": "At start and daily",
  "check.manual": "Only when I click Check now",
  "install.title": "Install updates",
  "install.ask": "Ask me",
  "install.ask.hint": "Papote tells you; you choose when.",
  "install.on-quit": "When I quit Papote",
  "install.on-quit.hint": "It installs as Papote closes, and starts on the new version.",

  // Settings › This workspace › Activity (ActivityRetention.tsx).
  "retention.title": "Activity",
  "retention.intro": "How long the log of what this workspace's plugins reached (network, programs, secrets, files) is kept. The older entries go first; either limit removes them.",
  "retention.days.label": "Keep Activity for (days)",
  "retention.days.unit": "days",
  "retention.entries.label": "Most Activity entries",
  "retention.entries.unit": "entries",
  "retention.range": "{min} to {max}. Default {default}.",
  "retention.applies": "A change applies at once: entries beyond the new limits are removed. The Activity pane shows the newest 1000 and loads older ones on demand.",
  "retention.failed": "The Activity settings were not saved: {message}",
  "retention.note": "Kept on this computer, in Papote's own database (SQLite), like the log itself.",
  save: "Save",
  saving: "Saving…",
  saved: "Saved.",
  unchanged: "Nothing to save: these are the values in use.",
} as const;

export type GeneralKey = keyof typeof EN;

const words = catalogue(EN);
/** The text of `key`, with `{name}` put in from `values`. */
export const gs = words.t;
/** The text of `base`'s plural form for `count` (`{count}` is put in too). */
export const gsCount = words.count;
/** The text of `key` cut around `{slot}`, for an element drawn there. */
export const gsAround = words.around;
