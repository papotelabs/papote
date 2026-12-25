// The one WebSocket to papote-server: the token in the subprotocol, `hello`, JSON-RPC requests,
// the server's notifications (patches, plugin events, notices, bell entries) and reconnecting
// when the socket drops. Components never use it directly: they read the stores of state/ and
// call its actions.

import type { HelloResult } from "@bindings/HelloResult";
import { createSignal, type Accessor } from "solid-js";
import { openWebSocket, type SocketLike } from "./socket";
import { MALFORMED_HELLO_REASON, MalformedHello, askHello } from "./helloAnswer";
import { LaunchUnavailable, SignInRequired, launchFailureText, type Launch } from "./launch";
import { LaunchRefused } from "./launchError";
import { probeSession, type SessionProbe } from "./sessionProbe";
import { REFUSED_AFTER, type ConnectionDeps, type RequestOptions } from "./connectionDeps";
import { PushedEvents, type Pushed } from "./connectionEvents";
import { cnt } from "./connectionStrings";
import { parseIncoming, type CallProgress } from "./incomingWire";
import { API_VERSION, RpcFailure, codes, encodeRequest, type Method, type Methods } from "./rpc";

export type ConnectionStatus =
  | { kind: "connecting" }
  | { kind: "ready"; server: HelloResult }
  /**
   * `fix`: the setting that may mend it (a remote backend that refused the key: the Remote backend
   * setting). `until`: when the next attempt may be made (a server that blocked this address), epoch ms.
   */
  | { kind: "reconnecting"; attempt: number; reason: string; fix?: "remote-backend"; until?: number }
  | { kind: "failed"; reason: string }
  /** After `stop()`, until `start()`: no socket is open and nothing reconnects. */
  | { kind: "stopped" };

export { openWebSocket, type SocketLike } from "./socket";
export { REFUSED_AFTER, type ConnectionDeps, type RequestOptions } from "./connectionDeps";
/** The subprotocol papote-server selects; the token travels as a second entry. */
export const PROTOCOL = "papote.v1";
const BACKOFF_MS = [300, 1000, 2000, 4000, 8000];
const MAX_BACKOFF_MS = 10000;
/** The pace after a launch the app could not make sense of or a setting that is broken: 3 a minute. */
export const SLOW_RETRY_MS = 20000;
/** How long a server that blocked this address is left alone when it says no time (`too-many` with no `retryAfterS`). */
export const BLOCKED_WAIT_S = 60;
/** The least time between two presses of "Retry now", so a person cannot get their own address blocked. */
export const RETRY_NOW_GAP_MS = 5000;
/** A server that took the socket but does not answer `hello` in this time is closed, and retried. */
export const HELLO_TIMEOUT_MS = 10000;

interface Pending {
  resolve: (value: unknown) => void;
  reject: (error: RpcFailure) => void;
  /** The timer of a request given a time limit, cleared when it settles. */
  timer: unknown;
  /** Its progress reports' handler (`plugin.callProgress` naming it), gone when it settles. */
  onProgress?: (report: CallProgress) => void;
}

/** Where an error of a handler goes by default: thrown again from a microtask, so it reaches the window's console. */
function throwLater(error: unknown): void {
  queueMicrotask(() => {
    throw error;
  });
}

export class Connection extends PushedEvents {
  readonly status: Accessor<ConnectionStatus>;
  private readonly setStatus: (status: ConnectionStatus) => void;
  private readonly deps: Required<Omit<ConnectionDeps, "onAuthLost">>;
  // (probeSession is among them: its default is the real one)
  private readonly onAuthLost: (() => void) | undefined;
  /** Sockets closed in a row without ever opening; zero at each `start` and `stop`. */
  private neverOpened = 0;
  /** A remote backend's socket closed before opening and launch was asked again at once: only once until one opens. */
  private reasked = false;
  /** A refused access key: nothing retries by itself, only "Retry now" does. */
  private parked = false;
  /** When "Retry now" may next be used (epoch ms): after a press, and while a blocked address waits. Reactive. */
  readonly retryAt: Accessor<number>;
  private readonly setRetryAt: (at: number) => void;
  private socket: SocketLike | null = null;
  private nextId = 1;
  private readonly pending = new Map<number, Pending>();
  private readonly readyHandlers = new Set<() => void>();
  private readonly lostHandlers = new Set<() => void>();
  private attempt = 0;
  private timer: unknown = null;
  private stopped = true;
  /** Bumped by each `start` and `stop`, so an `open` a stop overtook never opens a socket. */
  private run = 0;

  constructor(deps: ConnectionDeps) {
    super((error) => { (deps.reportError ?? throwLater)(error); });
    this.onAuthLost = deps.onAuthLost;
    this.deps = {
      openSocket: openWebSocket,
      probeSession,
      setTimer: (fn, ms) => setTimeout(fn, ms),
      clearTimer: (handle) => {
        clearTimeout(handle as ReturnType<typeof setTimeout>);
      },
      reportError: throwLater,
      ...deps,
    };
    const [status, setStatus] = createSignal<ConnectionStatus>({ kind: "connecting" });
    this.status = status;
    this.setStatus = setStatus;
    const [retryAt, setRetryAt] = createSignal(0);
    this.retryAt = retryAt;
    this.setRetryAt = setRetryAt;
  }

  /** Forgets what the last run learned about refusals. */
  private resetRun(): void {
    this.neverOpened = 0;
    this.reasked = false;
    this.parked = false;
    this.setRetryAt(0);
  }

  /** Opens the socket; reconnects by itself until `stop`. */
  start(): void {
    if (!this.stopped) return;
    this.stopped = false;
    this.run += 1;
    this.attempt = 0;
    this.resetRun();
    this.setStatus({ kind: "connecting" });
    void this.open();
  }

  /** Closes the socket; the status is `stopped` until `start`, and nothing reconnects meanwhile. */
  stop(): void {
    this.stopped = true;
    this.run += 1;
    this.resetRun();
    this.setStatus({ kind: "stopped" });
    if (this.timer !== null) this.deps.clearTimer(this.timer);
    this.timer = null;
    // Forgotten at once: a request made after `stop` fails rather than going to a closing socket.
    const socket = this.socket;
    this.socket = null;
    socket?.close(1000, "stopped");
    this.drop(cnt("dropped.stopped"));
  }

  isReady(): boolean {
    return this.status().kind === "ready";
  }

  /** Called on every `hello` success, the first and each after a reconnect. */
  onReady(handler: () => void): () => void {
    this.readyHandlers.add(handler);
    return () => this.readyHandlers.delete(handler);
  }

  /** Called when the socket closes or is stopped: what lived on it (a stream) is gone. */
  onLost(handler: () => void): () => void {
    this.lostHandlers.add(handler);
    return () => this.lostHandlers.delete(handler);
  }

  /**
   * Sends a request once `hello` has succeeded; rejects with `RpcFailure` otherwise, and with
   * `codes.timeout` when `opts.timeoutMs` passes without an answer.
   */
  request<M extends Method>(method: M, params: Methods[M]["params"], opts: RequestOptions = {}): Promise<Methods[M]["result"]> {
    if (!this.isReady()) {
      return Promise.reject(
        new RpcFailure({ code: codes.disconnected, message: cnt("request.notConnected") }),
      );
    }
    return this.send(method, params, opts.timeoutMs, opts.onProgress);
  }

  private send<M extends Method>(method: M, params: Methods[M]["params"], timeoutMs?: number, onProgress?: (report: CallProgress) => void): Promise<Methods[M]["result"]> {
    const socket = this.socket;
    if (!socket) {
      return Promise.reject(new RpcFailure({ code: codes.disconnected, message: cnt("request.noSocket") }));
    }
    const id = this.nextId++;
    return new Promise<Methods[M]["result"]>((resolve, reject) => {
      const timer = timeoutMs === undefined ? null : this.deps.setTimer(() => {
        if (!this.pending.delete(id)) return;
        reject(new RpcFailure({ code: codes.timeout, message: cnt("request.timeout", { method }) }));
      }, timeoutMs);
      this.pending.set(id, { resolve: resolve, reject, timer, ...(onProgress ? { onProgress } : {}) });
      try {
        socket.send(encodeRequest(id, method, params));
      } catch {
        this.settle(id);
        reject(new RpcFailure({ code: codes.disconnected, message: cnt("request.notSent") }));
      }
    });
  }

  /** Takes request `id` out of the waiting ones, its timer cleared; undefined when it was not there. */
  private settle(id: number): Pending | undefined {
    const waiting = this.pending.get(id);
    if (!waiting) return undefined;
    this.pending.delete(id);
    if (waiting.timer !== null) this.deps.clearTimer(waiting.timer);
    return waiting;
  }

  /** Opens the socket. `retry`: the person pressed "Retry now", so the app may ask the server again after a refused key. */
  private async open(retry = false): Promise<void> {
    const run = this.run;
    let launch: Launch;
    try {
      launch = await (retry ? this.deps.getLaunch(true) : this.deps.getLaunch());
    } catch (error) {
      if (run !== this.run) return;
      if (error instanceof LaunchUnavailable) {
        this.setStatus({ kind: "failed", reason: error.message });
        this.stopped = true;
        if (error instanceof SignInRequired) this.onAuthLost?.();
      } else if (error instanceof LaunchRefused) {
        this.launchRefused(error);
      } else {
        // The app says why (the sidecar would not start, it is restarting…): show its words.
        this.retry(launchFailureText(error));
      }
      return;
    }
    // Stopped meanwhile, or stopped and started again: that later start opens its own socket.
    if (this.stopped || run !== this.run) return;

    let socket: SocketLike;
    try {
      // The token goes only here, in Sec-WebSocket-Protocol: never in the URL or a log.
      socket = this.deps.openSocket(launch.url, [PROTOCOL, `token.${launch.token}`]);
    } catch {
      this.retry(cnt("retry.socket"));
      return;
    }
    this.socket = socket;
    let opened = false;
    socket.onopen = () => {
      opened = true;
      this.neverOpened = 0;
      this.reasked = false;
      void this.hello(socket);
    };
    socket.onmessage = (event) => {
      if (this.socket === socket && typeof event.data === "string") this.receive(event.data);
    };
    socket.onerror = () => undefined; // onclose follows and handles it
    socket.onclose = () => {
      if (this.socket !== socket) return;
      this.socket = null;
      this.drop(cnt("dropped.lost"));
      if (!opened && !this.stopped) {
        this.neverOpened += 1;
        if (this.neverOpened >= REFUSED_AFTER) {
          this.neverOpened = 0;
          if (this.onAuthLost) {
            // A browser gives a failed handshake no status: ask the server before signing out.
            void this.checkSession(launch, run);
            return;
          }
        }
        if (launch.remote === true && !this.reasked) {
          // A remote backend's socket that never opened may be a session that died (a 401 has no
          // status in a browser's WebSocket): the app checks its session, so ask launch again at once, this once.
          this.reasked = true;
          void this.open();
          return;
        }
      }
      this.retryAfterClose();
    };
  }

  /**
   * What each refusal of a remote backend's launch does: a refused key waits for the person, a
   * blocked address waits as long as the server says, an unreachable server backs off as usual
   * (an outage never asks for the key), anything else is shown and retried slowly.
   */
  private launchRefused(refused: LaunchRefused): void {
    if (refused.kind === "unreachable") {
      this.retry(launchFailureText(refused));
      return;
    }
    this.attempt += 1;
    if (refused.kind === "wrong-key") {
      this.parked = true;
      this.setStatus({ kind: "reconnecting", attempt: this.attempt, reason: cnt("key.wrong"), fix: "remote-backend" });
    } else if (refused.kind === "too-many") {
      const wait = (refused.retryAfterS ?? BLOCKED_WAIT_S) * 1000;
      const until = Date.now() + wait;
      this.setRetryAt(until);
      this.setStatus({ kind: "reconnecting", attempt: this.attempt, reason: cnt("key.tooMany"), until });
      this.wait(wait);
    } else {
      this.setStatus({ kind: "reconnecting", attempt: this.attempt, reason: launchFailureText(refused) });
      this.wait(SLOW_RETRY_MS);
    }
  }

  /** Opens again after `ms`. */
  private wait(ms: number): void {
    this.timer = this.deps.setTimer(() => {
      this.timer = null;
      void this.open();
    }, ms);
  }

  /**
   * "Retry now": opens the socket at once, asking the app to ask the server again after a refused
   * key. Nothing while stopped, nothing within {@link RETRY_NOW_GAP_MS} of the last press or while a
   * blocked address waits, and nothing when no retry waits for it.
   */
  retryNow(): void {
    if (this.stopped || Date.now() < this.retryAt()) return;
    if (this.timer === null && !this.parked) return;
    if (this.timer !== null) this.deps.clearTimer(this.timer);
    this.timer = null;
    this.parked = false;
    this.setRetryAt(Date.now() + RETRY_NOW_GAP_MS);
    void this.open(true);
  }

  private retryAfterClose(): void {
    const status = this.status();
    if (!this.stopped && status.kind !== "failed") {
      this.retry(cnt(status.kind === "ready" ? "retry.lost" : "retry.refused"));
    }
  }

  /**
   * After {@link REFUSED_AFTER} sockets closed before opening: probes the session. Only a 401 signs
   * out; a 200 (an outage), a 429 or a network error keeps the session and keeps retrying.
   */
  private async checkSession(launch: Launch, run: number): Promise<void> {
    this.setStatus({ kind: "reconnecting", attempt: this.attempt + 1, reason: cnt("session.checking") });
    let verdict: SessionProbe;
    try {
      verdict = await this.deps.probeSession(launch);
    } catch {
      verdict = "unknown";
    }
    if (this.stopped || run !== this.run || !this.onAuthLost) return;
    if (verdict === "refused") {
      this.stopped = true;
      this.run += 1;
      this.setStatus({ kind: "failed", reason: cnt("session.refused") });
      this.onAuthLost();
      return;
    }
    this.retryAfterClose();
  }

  private async hello(socket: SocketLike): Promise<void> {
    let server: HelloResult;
    try {
      // A server that took the socket but never answers: the timeout closes it, and onclose retries.
      server = await askHello(() => this.send("hello", { api: API_VERSION }, HELLO_TIMEOUT_MS));
      if (server.api !== API_VERSION) throw new Error(`api ${server.api}`);
    } catch (error) {
      if (this.socket !== socket) return;
      const malformed = error instanceof MalformedHello;
      const mismatch = malformed || (error instanceof RpcFailure ? error.code === codes.hello : true);
      if (mismatch) {
        const reason = malformed ? MALFORMED_HELLO_REASON : cnt("api.mismatch", { api: API_VERSION });
        this.setStatus({ kind: "failed", reason });
        this.stopped = true;
        socket.close(1000, "api mismatch");
      } else if (error instanceof RpcFailure && error.code !== codes.disconnected) {
        // Any other refusal of `hello` (an internal error, an answer that cannot be read):
        // closing makes onclose retry, rather than staying "connecting" for good.
        socket.close(1000, "hello failed");
      }
      // A lost socket during hello: onclose retries.
      return;
    }
    if (this.socket !== socket) return;
    this.attempt = 0;
    this.setStatus({ kind: "ready", server });
    // Outside the `try`: a handler that throws is its own bug, not an API mismatch, and the
    // handlers after it still run.
    this.each(this.readyHandlers, undefined);
  }

  private receive(text: string): void {
    const message = parseIncoming(text);
    if (!message) return;
    if (message.kind === "call-progress") {
      const { requestId, ...report } = message.report;
      const onProgress = typeof requestId === "number" ? this.pending.get(requestId)?.onProgress : undefined;
      if (onProgress) this.each([onProgress], report);
      return;
    }
    if (message.kind !== "response" && message.kind !== "error") {
      // The table maps the kind to its handlers; the cast joins what the mapped type keeps apart.
      this.each(this.listeners[message.kind] as unknown as Set<(message: Pushed) => void>, message);
      return;
    }
    const waiting = this.settle(message.id);
    if (!waiting) return;
    if (message.kind === "response") waiting.resolve(message.result);
    else waiting.reject(new RpcFailure(message.error));
  }

  /** Fails every request still waiting: their answers will never come. */
  private drop(reason: string): void {
    const pending = [...this.pending.keys()].map((id) => this.settle(id));
    for (const p of pending) p?.reject(new RpcFailure({ code: codes.disconnected, message: reason }));
    this.each(this.lostHandlers, undefined);
  }

  private retry(reason: string): void {
    if (this.stopped) return;
    const delay = BACKOFF_MS[this.attempt] ?? MAX_BACKOFF_MS;
    this.attempt += 1;
    this.setStatus({ kind: "reconnecting", attempt: this.attempt, reason });
    this.timer = this.deps.setTimer(() => {
      this.timer = null;
      void this.open();
    }, delay);
  }
}
