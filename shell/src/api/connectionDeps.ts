// What a `Connection` is given (api/connection.ts).

import type { CallProgress } from "./incomingWire";
import type { Launch } from "./launch";
import type { SessionProbe } from "./sessionProbe";
import type { SocketLike } from "./socket";

/**
 * What a request may be given: a time after which it rejects with `codes.timeout`, and for a
 * `plugin.call` made with `progress: true`, what runs on each of its progress reports.
 */
export interface RequestOptions {
  timeoutMs?: number;
  onProgress?: (report: CallProgress) => void;
}

export interface ConnectionDeps {
  /** `retry` (true only after the person pressed "Retry now"): the app asks the server again after a refused key. */
  getLaunch: (retry?: boolean) => Promise<Launch>;
  /** Opens the socket; by default the browser's, with the functions taken at boot (`openWebSocket`). Tests pass a fake. */
  openSocket?: (url: string, protocols: string[]) => SocketLike;
  setTimer?: (fn: () => void, ms: number) => unknown;
  clearTimer?: (handle: unknown) => void;
  /** Where an `onReady` handler's error goes; by default thrown again from a microtask. */
  reportError?: (error: unknown) => void;
  /**
   * Browser mode only: called when the server no longer accepts the session: the launch asks for a
   * sign-in (none, or expired), or a socket was closed before it opened (a browser gives a failed
   * handshake, a 401 included, no status) and the server then answers 401 to a probe. The
   * connection stops; the caller clears the session and returns to the sign-in screen. With it
   * set, every socket closed before it opened is followed by a probe: a 429 (this address is
   * blocked) opens no socket until the server's wait is over and a new probe says the session is good.
   */
  onAuthLost?: () => void;
  /**
   * Asks the server whether the session of `launch` is still good (`GET /papote/session`); by
   * default `probeSession`. Tests pass a fake.
   */
  probeSession?: (launch: Launch) => Promise<SessionProbe>;
}
