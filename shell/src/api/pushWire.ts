// Web Push's wire (crates/papote-server/src/push/wire.rs): `push.status`, `push.subscribe`,
// `push.updatePrefs`, `push.unsubscribe`, `push.test` and `push.front`. Every shape is a generated
// binding; the readers below check an answer before the shell believes it, as the other wire
// readers do, and read a refusal's `data` (`-32002` push off or the session ended, `-32602` an
// endpoint or keys refused).

import type { PushFrontParams } from "@bindings/PushFrontParams";
import type { PushIdParams } from "@bindings/PushIdParams";
import type { PushOutcome } from "@bindings/PushOutcome";
import type { PushRefusal } from "@bindings/PushRefusal";
import type { PushStatus } from "@bindings/PushStatus";
import type { PushSubscribeParams } from "@bindings/PushSubscribeParams";
import type { PushSubscribeResult } from "@bindings/PushSubscribeResult";
import type { PushTestResult } from "@bindings/PushTestResult";
import type { PushUnsubscribeResult } from "@bindings/PushUnsubscribeResult";
import type { PushUpdatePrefsParams } from "@bindings/PushUpdatePrefsParams";
import type { PushUpdatePrefsResult } from "@bindings/PushUpdatePrefsResult";
import { isRecord, membersOf } from "./json";

export interface PushMethods {
  /** Whether this browser may subscribe, and the server's key; never refused. */
  "push.status": { params: Record<string, never>; result: PushStatus };
  /** A new id every time, even for the same endpoint: the shell keeps the latest, passing the old as `previous`. */
  "push.subscribe": { params: PushSubscribeParams; result: PushSubscribeResult };
  /** `known: false`: the id is no longer kept, the shell subscribes again. */
  "push.updatePrefs": { params: PushUpdatePrefsParams; result: PushUpdatePrefsResult };
  "push.unsubscribe": { params: PushIdParams; result: PushUnsubscribeResult };
  "push.test": { params: PushIdParams; result: PushTestResult };
  /** A lease of 75 s held per connection; repeated about every 30 s while Papote is in front. */
  "push.front": { params: PushFrontParams; result: Record<string, never> };
}

export const PUSH_REFUSALS = membersOf<PushRefusal>({
  "not-remote": true,
  "no-https-origin": true,
  "secret-store-locked": true,
  "secret-store-unavailable": true,
  "store-unavailable": true,
  "unknown-push-service": true,
  "bad-endpoint": true,
  "bad-keys": true,
  "session-ended": true,
});

export const PUSH_OUTCOMES = membersOf<PushOutcome>({ delivered: true, gone: true, refused: true, unreachable: true, "too-soon": true });

function isRefusal(value: unknown): value is PushRefusal {
  return (PUSH_REFUSALS as readonly unknown[]).includes(value);
}

/** The longest key read: an uncompressed P-256 point is 87 characters of base64url. */
const KEY_MAX = 128;
const BASE64URL = /^[A-Za-z0-9_-]+$/;

/**
 * `push.status`'s answer, checked: available only with a key that reads as base64url; a reason a
 * newer server has and this shell lacks reads as unavailable without one. Null when it is no status.
 */
export function pushStatusOf(value: unknown): PushStatus | null {
  if (!isRecord(value) || typeof value.available !== "boolean") return null;
  if (value.available) {
    const key = value.publicKey;
    if (typeof key !== "string" || key.length > KEY_MAX || !BASE64URL.test(key)) return null;
    return { available: true, publicKey: key };
  }
  return isRefusal(value.reason) ? { available: false, reason: value.reason } : { available: false };
}

/** A subscription id as the server makes them (`ps_` then 26 Crockford base32 characters); null otherwise. */
export function pushIdOf(value: unknown): string | null {
  return typeof value === "string" && /^ps_[0-9A-Za-z]{1,64}$/.test(value) ? value : null;
}

/** `push.subscribe`'s answer: the new id, or null. */
export function subscribedIdOf(value: unknown): string | null {
  return isRecord(value) ? pushIdOf(value.id) : null;
}

/** `push.updatePrefs`'s answer: whether the id is still kept; null when it does not read. */
export function knownOf(value: unknown): boolean | null {
  return isRecord(value) && typeof value.known === "boolean" ? value.known : null;
}

/** `push.test`'s answer: what the test came to; null when it does not read. */
export function testOutcomeOf(value: unknown): PushOutcome | null {
  if (!isRecord(value)) return null;
  const outcome = value.outcome;
  return (PUSH_OUTCOMES as readonly unknown[]).includes(outcome) ? (outcome as PushOutcome) : null;
}

/** A `push.*` refusal's `data`: why, and the push service's host for `unknown-push-service`. */
export interface PushRefused {
  reason: PushRefusal;
  host?: string;
}

/** The `data` of a failed `push.*` call, when it names a reason this shell knows; null otherwise. */
export function pushRefusedOf(error: unknown): PushRefused | null {
  if (!isRecord(error) && !(error instanceof Error)) return null;
  const data = (error as { data?: unknown }).data;
  if (!isRecord(data) || !isRefusal(data.reason)) return null;
  const host = data.host;
  return typeof host === "string" && host !== "" && host.length <= 253 ? { reason: data.reason, host } : { reason: data.reason };
}
