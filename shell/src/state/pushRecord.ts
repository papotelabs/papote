// What this browser keeps of its push subscription, in localStorage under one key, so every window
// of the origin shares it: whether the person wants it on, the server's id for it (a new one at each
// `push.subscribe`), a fingerprint of the endpoint (to see that the browser's subscription changed
// without keeping it) and the preferences last sent. Never the endpoint nor the keys. Bound to the
// server it was made with: a record of another server reads as none. Pure but for the storage.

import { isRecord } from "../api/json";
import { pushIdOf } from "../api/pushWire";
import { readStoredJson, writeStored } from "./browserStorage";

/** localStorage's key. */
export const PUSH_RECORD_KEY = "papote.push";

export interface PushRecord {
  /** The person turned push on for this device. */
  on: boolean;
  /** The subscription's id on the server; null when none is kept. */
  id: string | null;
  /** SHA-256 of the endpoint the id was made with, hex; null with no id. */
  ep: string | null;
  /** The preferences last sent with that id, as JSON; null when none was. */
  sent: string | null;
}

export const NO_RECORD: PushRecord = { on: false, id: null, ep: null, sent: null };

const FINGERPRINT = /^[0-9a-f]{16,64}$/;

/** A stored value as the record of `server`; none when it does not read or is another server's. */
export function parseRecord(value: unknown, server: string): PushRecord {
  if (!isRecord(value) || value.v !== 1 || value.server !== server) return { ...NO_RECORD };
  const id = pushIdOf(value.id);
  const ep = typeof value.ep === "string" && FINGERPRINT.test(value.ep) ? value.ep : null;
  const sent = typeof value.sent === "string" && value.sent.length <= 65_536 ? value.sent : null;
  return { on: value.on === true, id, ep: id === null ? null : ep, sent: id === null ? null : sent };
}

/** The record as stored. */
export function serializeRecord(r: PushRecord, server: string): string {
  return JSON.stringify({ v: 1, server, on: r.on, id: r.id, ep: r.ep, sent: r.sent });
}

export interface RecordStore {
  read(): PushRecord;
  /** Answers false when the storage refused. */
  write(r: PushRecord): boolean;
}

/** The record of `server` in `storage` (localStorage by default). */
export function recordStore(server: string, storage?: Storage | null): RecordStore {
  return {
    read: () => parseRecord(readStoredJson(PUSH_RECORD_KEY, storage), server),
    write: (r) => writeStored(PUSH_RECORD_KEY, serializeRecord(r, server), storage),
  };
}

/** The endpoint's fingerprint: SHA-256, hex. Never the endpoint itself. */
export async function endpointFingerprint(endpoint: string, digest: SubtleCrypto["digest"] = (a, d) => crypto.subtle.digest(a, d)): Promise<string> {
  const hash = await digest("SHA-256", new TextEncoder().encode(endpoint));
  return Array.from(new Uint8Array(hash), (b) => b.toString(16).padStart(2, "0")).join("");
}
