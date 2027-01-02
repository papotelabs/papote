// The bell's server notifications read defensively (wiki: Backend design, "As built in the MVP: the
// methods", row 190): `notification` (one entry, sent to every connection after `hello`),
// `notifications.read` (entries that became read), `notifications.dismissed` (entries removed) and
// `notifications.settled` (needs-you entries whose card settled). A field that does not read as its type is left
// out when optional, and the whole message dropped when required; nothing here throws.

import type { CardStatus } from "@bindings/CardStatus";
import type { FileAccess } from "@bindings/FileAccess";
import type { LinkChangedParams } from "@bindings/LinkChangedParams";
import type { MissingProgram } from "@bindings/MissingProgram";
import type { NotificationKind } from "@bindings/NotificationKind";
import type { NotificationParams } from "@bindings/NotificationParams";
import type { NotificationSettled } from "@bindings/NotificationSettled";
import type { NotificationsDismissedParams } from "@bindings/NotificationsDismissedParams";
import type { NotificationsReadParams } from "@bindings/NotificationsReadParams";
import type { NotificationsSettledParams } from "@bindings/NotificationsSettledParams";
import type { PluginAutoUpdatedParams } from "@bindings/PluginAutoUpdatedParams";
import type { UpdateChange } from "@bindings/UpdateChange";
import type { NotifyAction } from "@bindings/NotifyAction";
import type { Refusal } from "@bindings/Refusal";
import type { RefusedResource } from "@bindings/RefusedResource";
import { isRecord, membersOf } from "./json";

export const NOTIFICATION_KINDS = membersOf<NotificationKind>({ "needs-you": true, notify: true, "turn-finished": true, notice: true, "plugin-updated": true });
const RESOURCES = membersOf<RefusedResource>({ file: true, program: true, network: true, secret: true });
const ACCESSES = membersOf<FileAccess>({ read: true, write: true });
/** The statuses a settled card can have (never `pending`). */
const SETTLED: readonly CardStatus[] = ["answered", "declined", "expired"];

function isKind(value: unknown): value is NotificationKind {
  return (NOTIFICATION_KINDS as readonly unknown[]).includes(value);
}

function isResource(value: unknown): value is RefusedResource {
  return (RESOURCES as readonly unknown[]).includes(value);
}

function isAccess(value: unknown): value is FileAccess {
  return (ACCESSES as readonly unknown[]).includes(value);
}

/** What was refused, when it reads as a refusal; an unknown access is left out. */
export function refusalOf(value: unknown): Refusal | null {
  if (!isRecord(value) || typeof value.plugin !== "string" || typeof value.target !== "string" || !isResource(value.resource)) {
    return null;
  }
  const refused: Refusal = { plugin: value.plugin, resource: value.resource, target: value.target };
  if (isAccess(value.access)) refused.access = value.access;
  return refused;
}

function isSettledStatus(value: unknown): value is CardStatus {
  return (SETTLED as readonly unknown[]).includes(value);
}

function isCount(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value);
}

/** A needs-you's card once settled: its status and time; a summary that is not text is left out. */
export function settledOf(value: unknown): NotificationSettled | null {
  if (!isRecord(value) || !isSettledStatus(value.status) || !isCount(value.at)) return null;
  const settled: NotificationSettled = { status: value.status, at: value.at };
  if (typeof value.summary === "string" && value.summary !== "") settled.summary = value.summary;
  return settled;
}

/** A count from the server, never below 0. */
function countOf(value: number): number {
  return Math.max(0, Math.floor(value));
}

/**
 * A notify's button: a label with exactly one of `link`, `command` and `app`. An `app` this
 * shell does not know (a newer core) drops the button.
 */
export function actionOf(value: unknown): NotifyAction | null {
  if (!isRecord(value) || typeof value.label !== "string") return null;
  const link = typeof value.link === "string" ? value.link : null;
  const command = typeof value.command === "string" ? value.command : null;
  const hasApp = value.app !== undefined;
  if ([link !== null, command !== null, hasApp].filter(Boolean).length !== 1) return null;
  if (link !== null) return { label: value.label, link };
  if (command !== null) return { label: value.label, command };
  return value.app === "dev-restart" ? { label: value.label, app: value.app } : null;
}

const CHANGES: readonly UpdateChange[] = ["patch", "minor", "major"];

/** A `plugin-updated` entry's update, when it reads as one; Undo needs its plugin. */
export function pluginUpdatedOf(value: unknown): PluginAutoUpdatedParams | null {
  if (!isRecord(value) || typeof value.plugin !== "string" || value.plugin === "") return null;
  const { name, from, to, source, change } = value;
  if (typeof name !== "string" || typeof from !== "string" || typeof to !== "string" || typeof source !== "string") return null;
  const kind = CHANGES.find((c) => c === change);
  if (kind === undefined) return null;
  return { plugin: value.plugin, name, from, to, source, change: kind, security: value.security === true };
}

/** A missing program (a `notice`'s or a bell entry's), when it reads as one. */
export function missingProgramOf(value: unknown): MissingProgram | null {
  if (!isRecord(value)) return null;
  const { plugin, program, reason } = value;
  return typeof plugin === "string" && typeof program === "string" && typeof reason === "string" ? { plugin, program, reason } : null;
}

/** One bell entry; null without its id, kind, title, time or read flag. */
export function notificationOf(value: unknown): NotificationParams | null {
  if (
    !isRecord(value) ||
    typeof value.id !== "string" ||
    !isKind(value.kind) ||
    typeof value.title !== "string" ||
    typeof value.at !== "number" ||
    !Number.isFinite(value.at) ||
    typeof value.read !== "boolean"
  ) {
    return null;
  }
  const n: NotificationParams = { id: value.id, kind: value.kind, title: value.title, at: value.at, read: value.read };
  if (typeof value.workspace === "string") n.workspace = value.workspace;
  if (typeof value.conversation === "string") n.conversation = value.conversation;
  if (typeof value.card === "string") n.card = value.card;
  if (typeof value.body === "string" && value.body !== "") n.body = value.body;
  const action = actionOf(value.action);
  if (action) n.action = action;
  const refused = refusalOf(value.refused);
  if (refused) n.refused = refused;
  const settled = settledOf(value.settled);
  if (settled) n.settled = settled;
  if (value.secretStoreLocked === true) n.secretStoreLocked = true;
  const missing = missingProgramOf(value.programMissing);
  if (missing) n.programMissing = missing;
  const updated = pluginUpdatedOf(value.pluginUpdated);
  if (updated) n.pluginUpdated = updated;
  return n;
}

/** Ids that are text and the server's counts after: what `notifications.read` and `notifications.dismissed` carry. */
function idsAndCounts(value: unknown): { ids: string[]; unread: number; needsYou: number } | null {
  if (!isRecord(value) || !Array.isArray(value.ids) || !isCount(value.unread) || !isCount(value.needsYou)) return null;
  return {
    ids: value.ids.filter((id): id is string => typeof id === "string"),
    unread: countOf(value.unread),
    needsYou: countOf(value.needsYou),
  };
}

/** `notifications.read` (and the mark methods' answer): its ids that are text, and the counts. */
export function notificationsReadOf(value: unknown): NotificationsReadParams | null {
  return idsAndCounts(value);
}

/** `notifications.dismissed` (and `notifications.dismiss`'s answer): the ids removed that are text, and the counts after. */
export function notificationsDismissedOf(value: unknown): NotificationsDismissedParams | null {
  return idsAndCounts(value);
}

/** `notifications.settled`: its ids that are text (none: dropped), what they carry, the count. */
export function notificationsSettledOf(value: unknown): NotificationsSettledParams | null {
  if (!isRecord(value) || !Array.isArray(value.ids) || !isCount(value.needsYou)) return null;
  const settled = settledOf(value.settled);
  const ids = value.ids.filter((id): id is string => typeof id === "string");
  if (!settled || ids.length === 0) return null;
  return { ids, settled, needsYou: countOf(value.needsYou) };
}

const isStrings = (v: unknown): v is string[] => Array.isArray(v) && v.every((s) => typeof s === "string");

/** A `link.changed`: its lists kept only when they read as lists of strings. */
export function linkChangedOf(value: unknown): LinkChangedParams | null {
  if (!isRecord(value) || typeof value.workspace !== "string" || typeof value.plugin !== "string") return null;
  const change: LinkChangedParams = { workspace: value.workspace, plugin: value.plugin };
  if (isStrings(value.schemes)) change.schemes = value.schemes;
  if (isStrings(value.links)) change.links = value.links;
  return change;
}
