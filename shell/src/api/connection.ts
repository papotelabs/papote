// The one WebSocket to papote-server: the token in the subprotocol, `hello`, JSON-RPC requests,
// the server's notifications (patches, plugin events, notices, bell entries) and reconnecting
// when the socket drops. Components never use it directly: they read the stores of state/ and
// call its actions.

import type { HelloResult } from "@bindings/HelloResult";
import { createSignal, type Accessor } from "solid-js";
import { openWebSocket, type SocketLike } from "./socket";
import { MALFORMED_HELLO_REASON, MalformedHello, askHello } from "./helloAnswer";
import { LaunchUnavailable, SignInRequired, isLoopbackHost, launchFailureText, type Launch } from "./launch";
import { probeSession, type SessionProbe } from "./sessionProbe";
import { REFUSED_AFTER, type ConnectionDeps, type RequestOptions } from "./connectionDeps";
import { PushedEvents, type Pushed } from "./connectionEvents";
import { cnt } from "./connectionStrings";
import { parseIncoming, type CallProgress } from "./incomingWire";
import { API_VERSION, RpcFailure, codes, encodeRequest, type Method, type Methods } from "./rpc";

export type ConnectionStatus =
  | { kind: "connecting" }
  | { kind: "ready"; server: HelloResult }
  /** `fix`: the setting that may mend it (a remote backend that does not accept the key: the Remote backend setting). */
  | { kind: "reconnecting"; attempt: number; reason: string; fix?: "remote-backend" }
  | { kind: "failed"; reason: string }
  /** After `stop()`, until `start()`: no socket is open and nothing reconnects. */
  | { kind: "stopped" };

export { openWebSocket, type SocketLike } from "./socket";
export { REFUSED_AFTER, type ConnectionDeps, type RequestOptions } from "./connectionDeps";
/** The subprotocol papote-server selects; the token travels as a second entry. */
export const PROTOCOL = "papote.v1";
const BACKOFF_MS = [300, 1000, 2000, 4000, 8000];
const MAX_BACKOFF_MS = 10000;
/** The pace against a remote backend that keeps refusing: 3 a minute, under its 5 failed credentials. */
export const SLOW_RETRY_MS = 20000;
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
  /** A remote backend closed {@link REFUSED_AFTER} sockets before opening: retries are slow until one opens. */
  private slow = false;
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
  }

  /** Opens the socket; reconnects by itself until `stop`. */
  start(): void {
    if (!this.stopped) return;
    this.stopped = false;
    this.run += 1;
    this.attempt = 0;
    this.neverOpened = 0;
    this.slow = false;
    this.setStatus({ kind: "connecting" });
    void this.open();
  }

  /** Closes the socket; the status is `stopped` until `start`, and nothing reconnects meanwhile. */
  stop(): void {
    this.stopped = true;
    this.run += 1;
    this.neverOpened = 0;
    this.slow = false;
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

  private async open(): Promise<void> {
    const run = this.run;
    let launch: Launch;
    try {
      launch = await this.deps.getLaunch();
    } catch (error) {
      if (run !== this.run) return;
      if (error instanceof LaunchUnavailable) {
        this.setStatus({ kind: "failed", reason: error.message });
        this.stopped = true;
        if (error instanceof SignInRequired) this.onAuthLost?.();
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
      this.slow = false;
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
          if (launch.remote === true || !isLoopbackHost(new URL(launch.url).hostname)) {
            // The desktop app at a remote backend: a wrong or rotated key looks like this, and so
            // does a server that reboots. Keep trying, slowly, and offer the key's setting.
            this.slow = true;
          }
        }
        if (this.slow) {
          this.retrySlowly();
          return;
        }
      }
      this.retryAfterClose();
    };
  }

  /**
   * Retries a remote backend that keeps closing sockets before they open, one attempt per
   * {@link SLOW_RETRY_MS} (under the server's 5 failed credentials a minute per IP).
   */
  private retrySlowly(): void {
    this.attempt += 1;
    this.setStatus({ kind: "reconnecting", attempt: this.attempt, reason: cnt("key.refused"), fix: "remote-backend" });
    this.timer = this.deps.setTimer(() => {
      this.timer = null;
      void this.open();
    }, SLOW_RETRY_MS);
  }

  /** Skips the wait of a pending retry and opens the socket now; nothing when none is waiting. */
  retryNow(): void {
    if (this.stopped || this.timer === null) return;
    this.deps.clearTimer(this.timer);
    this.timer = null;
    void this.open();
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
