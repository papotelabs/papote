// The person's notification settings as the server applies them to a pushed browser (`PushPrefs`):
// the kinds whose System switch is on, whether the text is shown, the quietened workspaces, Do not
// disturb and its nightly hours in this browser's time zone. Pure.

import type { PushPrefs } from "@bindings/PushPrefs";
import { NOTIFICATION_KINDS } from "../api/notificationWire";
import type { NotificationPrefs } from "./notificationPrefs";

/** The browser's IANA time zone (`Europe/Paris`); UTC when it does not say. */
export function browserTimeZone(): string {
  try {
    const zone = new Intl.DateTimeFormat().resolvedOptions().timeZone;
    return typeof zone === "string" && zone !== "" ? zone : "UTC";
  } catch {
    return "UTC";
  }
}

/** What the server is told of `prefs` for this browser. */
export function pushPrefsOf(prefs: NotificationPrefs, timeZone: string): PushPrefs {
  const workspaces: PushPrefs["workspaces"] = {};
  for (const [slug, mode] of Object.entries(prefs.workspaces)) {
    if (mode === "needs-me" || mode === "bell-only") workspaces[slug] = mode;
  }
  return {
    kinds: NOTIFICATION_KINDS.filter((k) => prefs.kinds[k].desktop),
    showText: prefs.showText,
    workspaces,
    dndUntil: prefs.dndUntil,
    nightly: prefs.nightly,
    timeZone,
  };
}
