// The screencast's methods and notifications (wiki: Browser plugin › Piece 9 as built, "The
// protocol the shell implements"; piece 10 adds the input relay's `.mouse`, `.key`, `.text`): `screencast.start`, `.ack` and `.stop`, and the server's
// `screencast.frame` and `screencast.live`. A stream is its connection's: its frames come to this
// socket only, with no `seq` (frames are not state), and no stream survives a reconnection.
// What comes off the wire is untrusted: a message that does not read as its type is dropped.

import type { BrowserFrameMeta } from "@bindings/BrowserFrameMeta";
import type { ScreencastAckParams } from "@bindings/ScreencastAckParams";
import type { ScreencastFrameParams } from "@bindings/ScreencastFrameParams";
import type { ScreencastKeyParams } from "@bindings/ScreencastKeyParams";
import type { ScreencastMouseParams } from "@bindings/ScreencastMouseParams";
import type { ScreencastTextParams } from "@bindings/ScreencastTextParams";
import type { ScreencastLiveParams } from "@bindings/ScreencastLiveParams";
import type { ScreencastStartParams } from "@bindings/ScreencastStartParams";
import type { ScreencastStartResult } from "@bindings/ScreencastStartResult";
import type { ScreencastStopParams } from "@bindings/ScreencastStopParams";
import type { ScreencastStopResult } from "@bindings/ScreencastStopResult";
import { isRecord } from "./patch";

/** The screencast's methods, merged into `Methods`. */
export interface ScreencastMethods {
  /** Streams `page` for `view` of `plugin`; `-32001`, `-32002` or `-32602` when the view may not show it. */
  "screencast.start": { params: ScreencastStartParams; result: ScreencastStartResult };
  /** The frame is drawn: the next may come. `-32001` for a stream that is not this connection's, or stopped. */
  "screencast.ack": { params: ScreencastAckParams; result: Record<string, never> };
  /** The page is hidden or its view closed. */
  "screencast.stop": { params: ScreencastStopParams; result: ScreencastStopResult };
  /** The person's mouse event on the stream's page (piece 10); `-32002` for an agent's page. */
  "screencast.mouse": { params: ScreencastMouseParams; result: Record<string, never> };
  /** The person's key event on the stream's page; `-32602` for a browser shortcut. */
  "screencast.key": { params: ScreencastKeyParams; result: Record<string, never> };
  /**
   * Takes over (`on`) the agent's page the stream watches, or releases it (piece 13): while
   * held, the page takes the person's input and its agent's calls answer `page-in-use`.
   * Stopping the stream releases it. `-32602` for the person's own page; `-32002` when another
   * window holds it.
   */
  "screencast.takeOver": { params: { stream: number; on: boolean }; result: { held: boolean } };
  /** Text inserted at the page's caret (an input method's result, a paste). */
  "screencast.text": { params: ScreencastTextParams; result: Record<string, never> };
}

/** The screencast's pushed messages, part of `Incoming`. */
export type ScreencastIncoming =
  /** One frame of a stream of this connection (`screencast.frame`): no `seq`. */
  | { kind: "screencast-frame"; frame: ScreencastFrameParams }
  /** A stream's page opened or closed (`screencast.live`): no `seq`. */
  | { kind: "screencast-live"; live: ScreencastLiveParams };

const isNumber = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);

function metaOf(value: unknown): BrowserFrameMeta | null {
  if (!isRecord(value)) return null;
  const { offsetTop, pageScaleFactor, deviceWidth, deviceHeight, scrollOffsetX, scrollOffsetY, timestamp } = value;
  if (
    !isNumber(offsetTop) || !isNumber(pageScaleFactor) || !isNumber(deviceWidth) || !isNumber(deviceHeight) ||
    !isNumber(scrollOffsetX) || !isNumber(scrollOffsetY)
  ) {
    return null;
  }
  const meta: BrowserFrameMeta = { offsetTop, pageScaleFactor, deviceWidth, deviceHeight, scrollOffsetX, scrollOffsetY };
  if (isNumber(timestamp)) meta.timestamp = timestamp;
  return meta;
}

/** A `screencast.frame`, when it reads as one: an image type and base64 text, a frame number. */
export function screencastFrameOf(value: unknown): ScreencastFrameParams | null {
  if (!isRecord(value) || !isNumber(value.stream) || !isNumber(value.frame)) return null;
  const { mime, data } = value;
  if (typeof mime !== "string" || !mime.startsWith("image/") || typeof data !== "string" || data === "") return null;
  const meta = metaOf(value.meta);
  return meta ? { stream: value.stream, frame: value.frame, mime, data, meta } : null;
}

/** A `screencast.live`, when it reads as one. */
export function screencastLiveOf(value: unknown): ScreencastLiveParams | null {
  if (!isRecord(value) || !isNumber(value.stream) || typeof value.live !== "boolean") return null;
  return { stream: value.stream, live: value.live };
}

/**
 * A `screencast.*` notification parsed, `null` for one that does not read as its type, and
 * `undefined` for a message of another method.
 */
export function screencastIncomingOf(method: unknown, params: unknown): ScreencastIncoming | null | undefined {
  if (method === "screencast.frame") {
    const frame = screencastFrameOf(params);
    return frame ? { kind: "screencast-frame", frame } : null;
  }
  if (method === "screencast.live") {
    const live = screencastLiveOf(params);
    return live ? { kind: "screencast-live", live } : null;
  }
  return undefined;
}
