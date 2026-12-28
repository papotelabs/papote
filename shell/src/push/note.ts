// What a push shows: its payload (crates/papote-server/src/push/payload.rs, version 1) read and
// checked, then the notification's words and place made with the shell's own functions
// (`desktopText`, `entryHref`), so a pushed notification says what the page's own would. Every push
// shows one (iOS and Chrome revoke a subscription whose pushes show nothing): a payload that does
// not read, or of a version this worker does not know, shows a plain "Papote" one. Pure.

import type { NotificationKind } from "@bindings/NotificationKind";
import type { NotificationParams } from "@bindings/NotificationParams";
import type { PushPayload } from "@bindings/PushPayload";
import { NOTIFICATION_KINDS } from "../api/notificationWire";
import { desktopText, entryHref } from "../state/bellLinks";
import { nt } from "../state/notificationStrings";
import { CONVERSATION_ID, SLUG, settingsHref } from "../state/routes";
import { isEntryId, pushClick, safeHref, type PushClick } from "./message";

/** The payload version this worker reads. */
export const PAYLOAD_VERSION = 1;

/** The longest text taken from a payload (the server cuts it to 140 characters; a link to 512). */
const TEXT_MAX = 2048;

/** A notification to show: its words, its tag (the entry's id, as the page's own uses), and what its click sends. */
export interface PushNote {
  title: string;
  body: string | null;
  tag: string;
  click: PushClick;
}

/** The tag of a test push, and of one that did not read: each replaces the last of its kind. */
export const TEST_TAG = "papote-test";
export const GENERIC_TAG = "papote";

function text(value: unknown): string | undefined {
  return typeof value === "string" && value.length <= TEXT_MAX ? value : undefined;
}

function isKind(value: unknown): value is NotificationKind {
  return (NOTIFICATION_KINDS as readonly unknown[]).includes(value);
}

/**
 * The payload, checked: version 1, every field of the right shape (a field that is not is left
 * out, as the server leaves it out). Null when it is not a version 1 payload.
 */
export function readPayload(data: unknown): PushPayload | null {
  if (typeof data !== "object" || data === null || Array.isArray(data)) return null;
  const d = data as Record<string, unknown>;
  if (d.v !== PAYLOAD_VERSION) return null;
  const p: PushPayload = { v: PAYLOAD_VERSION };
  if (d.test === true) p.test = true;
  if (isEntryId(d.id)) p.id = d.id;
  if (isKind(d.kind)) p.kind = d.kind;
  if (typeof d.workspace === "string" && SLUG.test(d.workspace)) p.workspace = d.workspace;
  if (typeof d.conversation === "string" && CONVERSATION_ID.test(d.conversation)) p.conversation = d.conversation;
  const workspaceName = text(d.workspaceName);
  if (workspaceName !== undefined) p.workspaceName = workspaceName;
  const title = text(d.title);
  if (title !== undefined) p.title = title;
  const body = text(d.body);
  if (body !== undefined) p.body = body;
  const link = text(d.link);
  if (link !== undefined) p.link = link;
  return p;
}

/** A push's data as JSON (`PushMessageData.json()`, which throws on what is not JSON); null when there is none or it does not read. */
export function payloadOfEvent(data: { json(): unknown } | null | undefined): PushPayload | null {
  if (data === null || data === undefined) return null;
  try {
    return readPayload(data.json());
  } catch {
    return null;
  }
}

/** The plain notification of a push that did not read. */
export function genericNote(): PushNote {
  return { title: nt("desk.papote"), body: nt("push.genericBody"), tag: GENERIC_TAG, click: pushClick(null, "/") };
}

/** The bell entry a payload stands for, as `desktopText` and `entryHref` read one. */
function entryOf(p: PushPayload, id: string, kind: NotificationKind): NotificationParams {
  const n: NotificationParams = { id, kind, title: p.title ?? "", read: false, at: 0 };
  if (p.workspace !== undefined) n.workspace = p.workspace;
  if (p.conversation !== undefined) n.conversation = p.conversation;
  if (p.body !== undefined) n.body = p.body;
  if (p.link !== undefined) n.action = { label: "", link: p.link };
  return n;
}

/**
 * What a push shows. The text is shown when the payload carries it (Show the text on, and it fit);
 * without it, only the workspace and the kind, as the page's own notification says. A test push
 * leads to Settings › Notifications; an entry, where opening it from the bell does.
 */
export function noteOf(p: PushPayload | null): PushNote {
  if (p === null) return genericNote();
  if (p.test === true) {
    return { title: nt("push.testTitle"), body: nt("push.testBody"), tag: TEST_TAG, click: pushClick(null, settingsHref("papote/notifications")) };
  }
  if (p.id === undefined || p.kind === undefined) return genericNote();
  const n = entryOf(p, p.id, p.kind);
  const words = desktopText(n, p.title !== undefined, p.workspaceName ?? p.workspace ?? null);
  const href = safeHref(entryHref(n)) ?? "/";
  return { title: words.title, body: words.body, tag: p.id, click: pushClick(p.id, href) };
}
