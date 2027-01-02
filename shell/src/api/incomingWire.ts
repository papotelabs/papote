// What arrives on the WebSocket, read (wiki: Agent protocol): answers to requests, which settle
// their request whatever their shape, and the notifications the server pushes, each read from its
// params; a frame the shell does not read is dropped. The methods and codes are in rpc.ts.

import type { ExperimentalFlags } from "@bindings/ExperimentalFlags";
import type { InstalledChange } from "@bindings/InstalledChange";
import type { LinkChangedParams } from "@bindings/LinkChangedParams";
import type { NoticeParams } from "@bindings/NoticeParams";
import type { NotificationParams } from "@bindings/NotificationParams";
import type { NotificationsDismissedParams } from "@bindings/NotificationsDismissedParams";
import type { NotificationsReadParams } from "@bindings/NotificationsReadParams";
import type { NotificationsSettledParams } from "@bindings/NotificationsSettledParams";
import type { PatchNotice } from "@bindings/PatchNotice";
import type { PluginCallProgressParams } from "@bindings/PluginCallProgressParams";
import type { PluginEventParams } from "@bindings/PluginEventParams";
import type { PluginInstalledChangedParams } from "@bindings/PluginInstalledChangedParams";
import type { PluginReloadedParams } from "@bindings/PluginReloadedParams";
import type { RpcError } from "@bindings/RpcError";
import { experimentalFlagsOf } from "./experimentalWire";
import { generalChangedOf, type GeneralIncoming } from "./generalWire";
import { nativeParse } from "./bootNative";
import { isRecord, membersOf } from "./json";
import { linkChangedOf, missingProgramOf, notificationOf, notificationsDismissedOf, notificationsReadOf, notificationsSettledOf, refusalOf } from "./notificationWire";
import { turnEndedOf, type PluginAsksIncoming } from "./pluginAsksWire";
import { isPatchNotice } from "./patch";
import { providersChangedOf, type ProvidersIncoming } from "./providersWire";
import { ptyIncomingOf, type PtyIncoming } from "./ptyWire";
import { codes } from "./rpc";
import { screencastIncomingOf, type ScreencastIncoming } from "./screencastWire";

/** What arrived on the socket, sorted. Anything else is ignored. */
export type Incoming =
  | { kind: "response"; id: number; result: unknown }
  | { kind: "error"; id: number; error: RpcError }
  | { kind: "patch"; notice: PatchNotice }
  /** A plugin backend's `view.event`, for that plugin's views: not a patch, no `seq`. */
  | { kind: "plugin-event"; event: PluginEventParams }
  /** Something for the person in a workspace, outside any conversation, shown as a toast: no `seq`. */
  | { kind: "notice"; notice: NoticeParams }
  /** A scheme owner's links to forget (`link.changed`): not a patch, no `seq`. */
  | { kind: "link-changed"; change: LinkChangedParams }
  /** A plugin read again (`plugin.reloaded`), sent to every connection: not a patch, no `seq`. */
  | { kind: "plugin-reloaded"; reloaded: PluginReloadedParams }
  /** An installed plugin was installed, undone or removed (`plugin.installedChanged`), to every connection: no `seq`. */
  | { kind: "plugin-installed-changed"; changed: PluginInstalledChangedParams }
  /** A source's list, order, state or the update settings changed (`plugin.sourcesChanged {}`): no `seq`. */
  | { kind: "plugin-sources-changed" }
  /** The plugin update offers changed (`plugin.updatesChanged { count }`): read `plugin.updates` again; no `seq`. */
  | { kind: "plugin-updates-changed"; count: number }
  /** A flag of Settings › Experimental changed (`experimental.changed`, every flag), to every connection: no `seq`. */
  | { kind: "experimental-changed"; flags: ExperimentalFlags }
  /** A bell entry, sent to every connection (`notification`): no `seq`, listed again on reconnect. */
  | { kind: "notification"; notification: NotificationParams }
  /** Entries that became read in any window (`notifications.read`). */
  | { kind: "notifications-read"; read: NotificationsReadParams }
  /** Entries removed in any window (`notifications.dismissed`). */
  | { kind: "notifications-dismissed"; dismissed: NotificationsDismissedParams }
  /** Needs-you entries whose card settled, in any window (`notifications.settled`). */
  | { kind: "notifications-settled"; settled: NotificationsSettledParams }
  /** A progress report of a `plugin.call` this connection made with `progress: true` (`plugin.callProgress`), before its answer. */
  | { kind: "call-progress"; report: PluginCallProgressParams }
  | GeneralIncoming
  | ProvidersIncoming
  | PluginAsksIncoming
  | ScreencastIncoming
  /** A terminal stream's message (`pty.*`), to this connection only: no patch `seq`. */
  | PtyIncoming;

function isRpcError(value: unknown): value is RpcError {
  return isRecord(value) && typeof value.code === "number" && typeof value.message === "string";
}

function isPluginEvent(value: unknown): value is PluginEventParams {
  return (
    isRecord(value) &&
    typeof value.workspace === "string" &&
    typeof value.plugin === "string" &&
    typeof value.name === "string"
  );
}

/**
 * A `notice`: its workspace and title, and what was refused, the locked store or the missing
 * program only when they read as such (else left out).
 */
export function noticeOf(value: unknown): NoticeParams | null {
  if (!isRecord(value) || typeof value.workspace !== "string" || typeof value.title !== "string") return null;
  const notice: NoticeParams = { workspace: value.workspace, title: value.title };
  if (typeof value.body === "string") notice.body = value.body;
  const refused = refusalOf(value.refused);
  if (refused) notice.refused = refused;
  if (value.secretStoreLocked === true) notice.secretStoreLocked = true;
  const missing = missingProgramOf(value.programMissing);
  if (missing) notice.programMissing = missing;
  return notice;
}

const INSTALLED_CHANGES = membersOf<InstalledChange>({ installed: true, undone: true, uninstalled: true });

/** A `plugin.installedChanged`, when it reads as one. */
export function installedChangedOf(value: unknown): PluginInstalledChangedParams | null {
  if (!isRecord(value) || typeof value.plugin !== "string" || value.plugin === "") return null;
  const change = INSTALLED_CHANGES.find((c) => c === value.change);
  if (change === undefined) return null;
  const version = typeof value.version === "string" ? value.version : null;
  return { plugin: value.plugin, change, version };
}

/** Why a request failed when the backend's answer to it had no readable result or error. */
export const MALFORMED = "The backend sent an answer the shell could not read.";

/** What an answer (a frame with a numeric `id`) settles: it settles its request whatever its shape, or the caller would wait for good on a malformed one. */
function parseAnswer(message: Record<string, unknown>, id: number): Incoming {
  const malformed: Incoming = { kind: "error", id, error: { code: codes.internal, message: MALFORMED } };
  if ("error" in message) return isRpcError(message.error) ? { kind: "error", id, error: message.error } : malformed;
  return "result" in message ? { kind: "response", id, result: message.result } : malformed;
}

function pluginReloadedOf(params: unknown): Incoming | null {
  if (!isRecord(params) || typeof params.plugin !== "string" || params.plugin === "") return null;
  return { kind: "plugin-reloaded", reloaded: { plugin: params.plugin } };
}

function updatesChangedOf(params: unknown): Incoming | null {
  if (!isRecord(params) || typeof params.count !== "number" || !Number.isInteger(params.count) || params.count < 0) return null;
  return { kind: "plugin-updates-changed", count: params.count };
}

function pluginEventOf(params: unknown): Incoming | null {
  if (!isPluginEvent(params)) return null;
  const { workspace, plugin, name, data } = params;
  return { kind: "plugin-event", event: { workspace, plugin, name, data: data ?? null } };
}

/** A progress report as its call's caller hears it: `plugin.callProgress` without the request id. */
export type CallProgress = Omit<PluginCallProgressParams, "requestId">;

const isAmount = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value) && value >= 0;

/** A `plugin.callProgress`: its request id and `progress` (a finite number ≥ 0) or none; `total` and `message` kept only when they read. */
export function callProgressOf(value: unknown): PluginCallProgressParams | null {
  if (!isRecord(value) || !isAmount(value.progress)) return null;
  const { requestId } = value;
  if (typeof requestId !== "number" && typeof requestId !== "string") return null;
  const report: PluginCallProgressParams = { requestId, progress: value.progress };
  if (isAmount(value.total)) report.total = value.total;
  if (typeof value.message === "string") report.message = value.message;
  return report;
}

/** Wraps a reader of a notification's params as a reader of an `Incoming`: a params that does not read is dropped. */
function reading<T>(read: (params: unknown) => T | null, make: (value: T) => Incoming): (params: unknown) => Incoming | null {
  return (params) => {
    const value = read(params);
    return value === null ? null : make(value);
  };
}

/** The notifications the server pushes, by method, each read from its params (`null`: it did not read). */
const NOTIFICATIONS: ReadonlyMap<string, (params: unknown) => Incoming | null> = new Map([
  ["patch", (params) => (isPatchNotice(params) ? { kind: "patch", notice: params } : null)],
  ["plugin.event", pluginEventOf],
  ["plugin.callProgress", reading(callProgressOf, (report) => ({ kind: "call-progress", report }))],
  ["link.changed", reading(linkChangedOf, (change) => ({ kind: "link-changed", change }))],
  ["plugin.reloaded", pluginReloadedOf],
  ["plugin.installedChanged", reading(installedChangedOf, (changed) => ({ kind: "plugin-installed-changed", changed }))],
  ["plugin.sourcesChanged", () => ({ kind: "plugin-sources-changed" })],
  ["plugin.updatesChanged", updatesChangedOf],
  ["experimental.changed", reading(experimentalFlagsOf, (flags) => ({ kind: "experimental-changed", flags }))],
  ["general.changed", reading(generalChangedOf, (view) => ({ kind: "general-changed", view }))],
  ["providers.changed", reading(providersChangedOf, (view) => ({ kind: "providers-changed", view }))],
  ["notice", reading(noticeOf, (notice) => ({ kind: "notice", notice }))],
  ["notification", reading(notificationOf, (notification) => ({ kind: "notification", notification }))],
  ["notifications.read", reading(notificationsReadOf, (read) => ({ kind: "notifications-read", read }))],
  ["notifications.dismissed", reading(notificationsDismissedOf, (dismissed) => ({ kind: "notifications-dismissed", dismissed }))],
  ["notifications.settled", reading(notificationsSettledOf, (settled) => ({ kind: "notifications-settled", settled }))],
  ["turn.ended", reading(turnEndedOf, (ended) => ({ kind: "turn-ended", ended }))],
]);

/** Parses one text frame; `null` for anything that is not a response, an error or a notification the shell reads (`NOTIFICATIONS`, or a screencast message). */
export function parseIncoming(text: string): Incoming | null {
  let message: unknown;
  try {
    message = nativeParse(text);
  } catch {
    return null;
  }
  if (!isRecord(message)) return null;
  if (typeof message.id === "number") return parseAnswer(message, message.id);
  const cast = screencastIncomingOf(message.method, message.params);
  if (cast !== undefined) return cast;
  const pty = ptyIncomingOf(message.method, message.params);
  if (pty !== undefined) return pty;
  if (typeof message.method !== "string") return null;
  return NOTIFICATIONS.get(message.method)?.(message.params) ?? null;
}
