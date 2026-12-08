// The terminal stream's methods and notifications (wiki: Terminal widget, "Attaching"): `pty.attach`,
// `.ack`, `.input`, `.resize`, `.hold`, `.detach`, and the server's `pty.data`, `pty.replayed`,
// `pty.state` and `pty.detached`. A stream is its connection's: its messages come to this socket
// only, with no patch `seq` (the `seq` they carry is an offset in the session's output), and no
// stream survives a reconnection. What comes off the wire is untrusted: a message that does not
// read as its type is dropped.

import type { PtyAckParams } from "@bindings/PtyAckParams";
import type { PtyAttachParams } from "@bindings/PtyAttachParams";
import type { PtyAttachResult } from "@bindings/PtyAttachResult";
import type { PtyDataParams } from "@bindings/PtyDataParams";
import type { PtyDetachParams } from "@bindings/PtyDetachParams";
import type { PtyDetachedParams } from "@bindings/PtyDetachedParams";
import type { PtyHoldParams } from "@bindings/PtyHoldParams";
import type { PtyInputParams } from "@bindings/PtyInputParams";
import type { PtyReplayedParams } from "@bindings/PtyReplayedParams";
import type { PtyResizeParams } from "@bindings/PtyResizeParams";
import type { PtyRunState } from "@bindings/PtyRunState";
import type { PtyStateParams } from "@bindings/PtyStateParams";
import { isRecord } from "./json";

type Empty = Record<string, never>;

/** The terminal stream's methods, merged into `Methods`. */
export interface PtyMethods {
  /** `-32001` not this plugin's session (or view, grant, workspace); `-32602` a view not declared. */
  "pty.attach": { params: PtyAttachParams; result: PtyAttachResult };
  /** xterm parsed up to `seq`; `-32001` for a stream not this connection's. */
  "pty.ack": { params: PtyAckParams; result: Empty };
  /** The holder only (`-32002` for a viewer); at most 64 KiB decoded. */
  "pty.input": { params: PtyInputParams; result: Empty };
  /** The holder only; 20–400 × 5–200 (`-32602` outside). */
  "pty.resize": { params: PtyResizeParams; result: Empty };
  /** "Hold here": this stream takes the hold. */
  "pty.hold": { params: PtyHoldParams; result: Empty };
  "pty.detach": { params: PtyDetachParams; result: Empty };
}

export type PtyMethod = keyof PtyMethods;

/** A `pty.*` notification, read. */
export type PtyNote =
  | { type: "data"; params: PtyDataParams }
  | { type: "replayed"; params: PtyReplayedParams }
  | { type: "state"; params: PtyStateParams }
  | { type: "detached"; params: PtyDetachedParams };

/** The terminal's pushed messages, part of `Incoming`. */
export type PtyIncoming = { kind: "pty"; note: PtyNote };

const isOffset = (v: unknown): v is number => typeof v === "number" && Number.isSafeInteger(v) && v >= 0;
const isStream = (v: unknown): v is string => typeof v === "string" && v !== "";
const isRunState = (v: unknown): v is PtyRunState => v === "running" || v === "ended";
const isCount = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v > 0 && v <= 0xffff;

function dataOf(p: Record<string, unknown>): PtyDataParams | null {
  const { stream, seq, data, snapshot } = p;
  if (!isStream(stream) || !isOffset(seq) || typeof data !== "string") return null;
  if (snapshot !== undefined && typeof snapshot !== "boolean") return null;
  return snapshot === true ? { stream, seq, data, snapshot } : { stream, seq, data };
}

function stateOf(p: Record<string, unknown>): PtyStateParams | null {
  const { stream, state, exitCode, holder, heldElsewhere, cols, rows } = p;
  if (!isStream(stream) || !isRunState(state)) return null;
  const out: PtyStateParams = { stream, state };
  if (typeof exitCode === "number" && Number.isInteger(exitCode)) out.exitCode = exitCode;
  if (typeof holder === "boolean") {
    out.holder = holder;
    out.heldElsewhere = heldElsewhere === true;
  }
  if (isCount(cols) && isCount(rows)) {
    out.cols = cols;
    out.rows = rows;
  }
  return out;
}

/** A `pty.attach` answer, when it reads as one; `null` otherwise. */
export function ptyAttachedOf(value: unknown): PtyAttachResult | null {
  if (!isRecord(value)) return null;
  const { stream, holder, heldElsewhere, seq, state, exitCode, cols, rows } = value;
  if (!isStream(stream) || typeof holder !== "boolean" || typeof heldElsewhere !== "boolean") return null;
  if (!isOffset(seq) || !isRunState(state) || !isCount(cols) || !isCount(rows)) return null;
  const out: PtyAttachResult = { stream, holder, heldElsewhere, seq, state, cols, rows };
  if (typeof exitCode === "number" && Number.isInteger(exitCode)) out.exitCode = exitCode;
  return out;
}

/**
 * A `pty.*` notification parsed, `null` for one that does not read as its type, and `undefined`
 * for a message of another method.
 */
export function ptyIncomingOf(method: unknown, params: unknown): PtyIncoming | null | undefined {
  if (typeof method !== "string" || !method.startsWith("pty.")) return undefined;
  if (!isRecord(params)) return null;
  let note: PtyNote | null;
  switch (method) {
    case "pty.data": {
      const p = dataOf(params);
      note = p && { type: "data", params: p };
      break;
    }
    case "pty.replayed": {
      const { stream, seq } = params;
      note = isStream(stream) && isOffset(seq) ? { type: "replayed", params: { stream, seq } } : null;
      break;
    }
    case "pty.state": {
      const p = stateOf(params);
      note = p && { type: "state", params: p };
      break;
    }
    case "pty.detached": {
      const { stream } = params;
      note = isStream(stream) ? { type: "detached", params: { stream } } : null;
      break;
    }
    default:
      return null;
  }
  return note && { kind: "pty", note };
}

/** Standard base64 as bytes; `null` for text that is not base64. */
export function bytesOfBase64(text: string): Uint8Array | null {
  try {
    const bin = atob(text);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i += 1) out[i] = bin.codePointAt(i) ?? 0;
    return out;
  } catch {
    return null;
  }
}

/** Bytes as standard base64. */
export function base64OfBytes(bytes: Uint8Array): string {
  let bin = "";
  const STEP = 0x8000;
  for (let at = 0; at < bytes.length; at += STEP) {
    bin += String.fromCodePoint(...bytes.subarray(at, at + STEP));
  }
  return btoa(bin);
}
