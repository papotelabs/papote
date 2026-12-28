// Settings › Notifications' words for push on this device: why it cannot work, and what a press
// came to. Pure.

import type { PushRefusal } from "@bindings/PushRefusal";
import type { PushNote, PushView } from "./push";
import { ns, type NotificationSettingsKey } from "./notificationStrings";
import type { DeviceBlock } from "./pushSupport";

type Why = Extract<PushView, { kind: "blocked" }>["why"];

const WHY: Record<Why, NotificationSettingsKey> = {
  "no-https": "why.no-https",
  "ios-install": "why.ios-install",
  "ios-old": "why.ios-old",
  "no-push": "why.no-push",
  blocked: "why.blocked",
  "not-remote": "why.not-remote",
  "no-https-origin": "why.no-https-origin",
  "secret-store-locked": "why.secret-store-locked",
  "secret-store-unavailable": "why.secret-store-unavailable",
  "store-unavailable": "why.store-unavailable",
  "unknown-push-service": "why.unknown-push-service",
  "bad-endpoint": "why.bad-endpoint",
  "bad-keys": "why.bad-keys",
  "session-ended": "why.session-ended",
  unavailable: "why.unavailable",
};

/** Why push cannot work here, and what to do; `host` names an unknown push service. */
export function whyWords(why: DeviceBlock | PushRefusal | "unavailable", host?: string): string {
  return ns(WHY[why], { host: host ?? "" });
}

/** What a press came to, in words; `bad` when it is a failure. */
export function noteWords(note: PushNote): { text: string; bad: boolean } {
  switch (note.kind) {
    case "test":
      return { text: ns(`test.${note.outcome}`), bad: note.outcome !== "delivered" };
    case "test-failed":
      return { text: ns("test.failed", { error: note.message }), bad: true };
    case "dismissed":
      return { text: ns("device.dismissed"), bad: true };
    case "refused":
      return { text: whyWords(note.why, note.host), bad: true };
    case "failed":
      return { text: ns("device.failed", { error: note.message }), bad: true };
    case "off-untold":
      return { text: ns("device.offFailed"), bad: false };
  }
}
