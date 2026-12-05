// The counted words of the update surfaces (relative times, the install waiting for turns), by key,
// in one place (the shell has no i18n layer yet: wiki, UI component guidelines, "What exists").

import { plural } from "./catalog";

const EN = {
  "ago.minute.one": "{count} minute ago",
  "ago.minute.other": "{count} minutes ago",
  "ago.hour.one": "{count} hour ago",
  "ago.hour.other": "{count} hours ago",
  "ago.day.one": "{count} day ago",
  "ago.day.other": "{count} days ago",
  "wait.one": "Installs when {count} conversation finishes",
  "wait.other": "Installs when {count} conversations finish",
  "running.one": "{count} conversation is running",
  "running.other": "{count} conversations are running",
} as const;

const forms = EN as Readonly<Record<string, string>>;

/** `1 minute ago`, `3 days ago`. */
export function agoText(count: number, unit: "minute" | "hour" | "day"): string {
  return plural(forms, `ago.${unit}`, count);
}

/** `Installs when 2 conversations finish`. */
export function installWaits(count: number): string {
  return plural(forms, "wait", count);
}

/** `1 conversation is running`, `3 conversations are running`. */
export function runningHeadingText(count: number): string {
  return plural(forms, "running", count);
}
