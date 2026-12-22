// The one WebSocket to papote-server: the token in the subprotocol, `hello`, JSON-RPC requests,
// the server's notifications (patches, plugin events, notices, bell entries) and reconnecting
// when the socket drops. Components never use it directly: they read the stores of state/ and
// call its actions.

import type { ExperimentalFlags } from "@bindings/ExperimentalFlags";
import type { GeneralSettingsView } from "@bindings/GeneralSettingsView";
import type { HelloResult } from "@bindings/HelloResult";
import type { LinkChangedParams } from "@bindings/LinkChangedParams";
import type { NoticeParams } from "@bindings/NoticeParams";
import type { NotificationParams } from "@bindings/NotificationParams";
import type { NotificationsReadParams } from "@bindings/NotificationsReadParams";
import type { NotificationsSettledParams } from "@bindings/NotificationsSettledParams";
import type { PatchNotice } from "@bindings/PatchNotice";
import type { PluginEventParams } from "@bindings/PluginEventParams";
import type { PluginInstalledChangedParams } from "@bindings/PluginInstalledChangedParams";
import type { PluginReloadedParams } from "@bindings/PluginReloadedParams";
import type { ScreencastFrameParams } from "@bindings/ScreencastFrameParams";
import type { ScreencastLiveParams } from "@bindings/ScreencastLiveParams";
import type { TurnEndedParams } from "@bindings/TurnEndedParams";
import type { PtyNote } from "./ptyWire";
import { createSignal, type Accessor } from "solid-js";
import { nativeClose, nativeSend, openNativeSocket } from "./guard";
import { MALFORMED_HELLO_REASON, MalformedHello, askHello } from "./helloAnswer";
import { LaunchUnavailable, SERVER_HOST, launchFailureText, type Launch } from "./launch";
import { parseIncoming, type CallProgress, type Incoming } from "./incomingWire";
import { API_VERSION, RpcFailure, codes, encodeRequest, type Method, type Methods } from "./rpc";

export type ConnectionStatus =
  | { kind: "connecting" }
  | { kind: "ready"; server: HelloResult }
  | { kind: "reconnecting"; attempt: number; reason: string }
  | { kind: "failed"; reason: string }
  /** After `stop()`, until `start()`: no socket is open and nothing reconnects. */
  | { kind: "stopped" };

/** What the connection needs of a WebSocket; the browser's fits, tests pass a fake. */
export interface SocketLike {
  send(data: string): void;
  close(code?: number, reason?: string): void;
  onopen: ((event: unknown) => void) | null;
  onmessage: ((event: { data: unknown }) => void) | null;
  onclose: ((event: { code: number; reason: string }) => void) | null;
  onerror: ((event: unknown) => void) | null;
}

/**
 * The browser's WebSocket behind the connection's small socket interface: opened with the
 * constructor guard.ts took at boot, and sent to and closed with its `send` and `close`, so page
 * code of a power plugin that replaces them later never sees the token or the requests.
 */
export function openWebSocket(url: string, protocols: string[]): SocketLike {
  const ws = openNativeSocket(url, protocols);
  const socket: SocketLike = {
    send: (data) => { nativeSend(ws, data); },
    close: (code, reason) => { nativeClose(ws, code, reason); },
    onopen: null,
    onmessage: null,
    onclose: null,
    onerror: null,
  };
  ws.onopen = (event) => socket.onopen?.(event);
  ws.onmessage = (event: MessageEvent<unknown>) => socket.onmessage?.({ data: event.data });
  ws.onclose = (event) => socket.onclose?.({ code: event.code, reason: event.reason });
  ws.onerror = (event) => socket.onerror?.(event);
  return socket;
}

export interface ConnectionDeps {
  getLaunch: () => Promise<Launch>;
  /** Opens the socket; by default the browser's, with the functions taken at boot (`openWebSocket`). Tests pass a fake. */
  openSocket?: (url: string, protocols: string[]) => SocketLike;
  setTimer?: (fn: () => void, ms: number) => unknown;
  clearTimer?: (handle: unknown) => void;
  /** Where an `onReady` handler's error goes; by default thrown again from a microtask. */
  reportError?: (error: unknown) => void;
}

/** The subprotocol papote-server selects; the token travels as a second entry. */
export const PROTOCOL = "papote.v1";
const BACKOFF_MS = [300, 1000, 2000, 4000, 8000];
const MAX_BACKOFF_MS = 10000;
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

/**
 * What a request may be given: a time after which it rejects with `codes.timeout`, and for a
 * `plugin.call` made with `progress: true`, what runs on each of its progress reports.
 */
export interface RequestOptions {
  timeoutMs?: number;
  onProgress?: (report: CallProgress) => void;
}

/** What the server pushes, as opposed to the answer to a request (or a progress report of one). */
type Pushed = Exclude<Incoming, { kind: "response" | "error" | "call-progress" }>;

export class Connection {
  readonly status: Accessor<ConnectionStatus>;
  private readonly setStatus: (status: ConnectionStatus) => void;
  private readonly deps: Required<ConnectionDeps>;
  private socket: SocketLike | null = null;
  private nextId = 1;
  private readonly pending = new Map<number, Pending>();
  /** The handlers of each pushed notification kind; `receive` calls those of the message's kind. */
  private readonly listeners: { [K in Pushed["kind"]]: Set<(message: Extract<Pushed, { kind: K }>) => void> } = {
    patch: new Set(),
    "plugin-event": new Set(),
    notice: new Set(),
    "link-changed": new Set(),
    "plugin-reloaded": new Set(),
    "plugin-installed-changed": new Set(),
    "plugin-sources-changed": new Set(),
    "plugin-updates-changed": new Set(),
    "experimental-changed": new Set(),
    "general-changed": new Set(),
    "turn-ended": new Set(),
    notification: new Set(),
    "notifications-read": new Set(),
    "notifications-settled": new Set(),
    "screencast-frame": new Set(),
    "screencast-live": new Set(),
    pty: new Set(),
  };
  private readonly readyHandlers = new Set<() => void>();
  private readonly lostHandlers = new Set<() => void>();
  private attempt = 0;
  private timer: unknown = null;
  private stopped = true;
  /** Bumped by each `start` and `stop`, so an `open` a stop overtook never opens a socket. */
  private run = 0;

  constructor(deps: ConnectionDeps) {
    this.deps = {
      openSocket: openWebSocket,
      setTimer: (fn, ms) => setTimeout(fn, ms),
      clearTimer: (handle) => {
        clearTimeout(handle as ReturnType<typeof setTimeout>);
      },
      reportError: (error) => {
        queueMicrotask(() => {
          throw error;
        });
      },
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
    this.setStatus({ kind: "connecting" });
    void this.open();
  }

  /** Closes the socket; the status is `stopped` until `start`, and nothing reconnects meanwhile. */
  stop(): void {
    this.stopped = true;
    this.run += 1;
    this.setStatus({ kind: "stopped" });
    if (this.timer !== null) this.deps.clearTimer(this.timer);
    this.timer = null;
    // Forgotten at once: a request made after `stop` fails rather than going to a closing socket.
    const socket = this.socket;
    this.socket = null;
    socket?.close(1000, "stopped");
    this.drop("The connection was stopped.");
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

  onPatch(handler: (notice: PatchNotice) => void): () => void {
    return this.listen("patch", (message) => {
      handler(message.notice);
    });
  }

  /**
   * A plugin backend told its views something (`plugin.event`). An event, not state: it has no
   * `seq`, and one sent while the socket was down is not replayed.
   */
  onPluginEvent(handler: (event: PluginEventParams) => void): () => void {
    return this.listen("plugin-event", (message) => {
      handler(message.event);
    });
  }

  /**
   * Something for the person in a watched workspace (`notice`), shown once as a toast: not a
   * patch, no `seq`, and one sent while the socket was down is not replayed.
   */
  onNotice(handler: (notice: NoticeParams) => void): () => void {
    return this.listen("notice", (message) => {
      handler(message.notice);
    });
  }

  /** A scheme owner's resolved links to forget (`link.changed`): no `seq`, not replayed. */
  onLinkChanged(handler: (change: LinkChangedParams) => void): () => void {
    return this.listen("link-changed", (message) => {
      handler(message.change);
    });
  }

  /**
   * A plugin was read again and restarted (`plugin.reloaded`), sent to every connection: no
   * `seq`, not replayed. Its open views load again.
   */
  onPluginReloaded(handler: (reloaded: PluginReloadedParams) => void): () => void {
    return this.listen("plugin-reloaded", (message) => {
      handler(message.reloaded);
    });
  }

  /**
   * An installed plugin was installed, undone or removed (`plugin.installedChanged`), from this
   * window or another: no `seq`, not replayed. The plugins snapshots are read again.
   */
  onPluginInstalledChanged(handler: (changed: PluginInstalledChangedParams) => void): () => void {
    return this.listen("plugin-installed-changed", (message) => {
      handler(message.changed);
    });
  }

  /** The plugin sources or their update settings changed (`plugin.sourcesChanged`): read `plugin.sources` again. */
  onPluginSourcesChanged(handler: () => void): () => void {
    return this.listen("plugin-sources-changed", () => {
      handler();
    });
  }

  /** The plugin update offers changed (`plugin.updatesChanged`): read `plugin.updates` again. */
  onPluginUpdatesChanged(handler: (count: number) => void): () => void {
    return this.listen("plugin-updates-changed", (message) => {
      handler(message.count);
    });
  }

  /** A flag of Settings › Experimental changed (`experimental.changed`): every flag, as stored now. */
  onExperimentalChanged(handler: (flags: ExperimentalFlags) => void): () => void {
    return this.listen("experimental-changed", (message) => {
      handler(message.flags);
    });
  }

  /** Settings › General changed (`general.changed`): the view as stored now. */
  onGeneralChanged(handler: (view: GeneralSettingsView) => void): () => void {
    return this.listen("general-changed", (message) => {
      handler(message.view);
    });
  }

  /**
   * A bell entry (`notification`), sent to every connection after `hello`: not a patch, no
   * `seq`; one sent while the socket was down is found again with `notifications.list`.
   */
  onNotification(handler: (notification: NotificationParams) => void): () => void {
    return this.listen("notification", (message) => {
      handler(message.notification);
    });
  }

  /** Bell entries that became read, in this window or another (`notifications.read`). */
  onNotificationsRead(handler: (read: NotificationsReadParams) => void): () => void {
    return this.listen("notifications-read", (message) => {
      handler(message.read);
    });
  }

  /** Needs-you entries whose card settled, answered in any window or stopped (`notifications.settled`). */
  onNotificationsSettled(handler: (settled: NotificationsSettledParams) => void): () => void {
    return this.listen("notifications-settled", (message) => {
      handler(message.settled);
    });
  }

  /** A frame of one of this connection's streams (`screencast.frame`): no `seq`, not replayed. */
  onScreencastFrame(handler: (frame: ScreencastFrameParams) => void): () => void {
    return this.listen("screencast-frame", (message) => { handler(message.frame); });
  }

  /** A terminal stream's message (`pty.data`, `.replayed`, `.state`, `.detached`): this connection's only. */
  onPty(handler: (note: PtyNote) => void): () => void {
    return this.listen("pty", (message) => { handler(message.note); });
  }

  /** A stream's page opened or closed (`screencast.live`). */
  onScreencastLive(handler: (live: ScreencastLiveParams) => void): () => void {
    return this.listen("screencast-live", (message) => { handler(message.live); });
  }

  /** A turn of a conversation in a watched workspace ended (`turn.ended`), for its plugins' views: no `seq`, not replayed. */
  onTurnEnded(handler: (ended: TurnEndedParams) => void): () => void {
    return this.listen("turn-ended", (message) => { handler(message.ended); });
  }

  private listen<K extends Pushed["kind"]>(kind: K, handler: (message: Extract<Pushed, { kind: K }>) => void): () => void {
    const handlers: Set<(message: Extract<Pushed, { kind: K }>) => void> = this.listeners[kind];
    handlers.add(handler);
    return () => handlers.delete(handler);
  }

  /**
   * Sends a request once `hello` has succeeded; rejects with `RpcFailure` otherwise, and with
   * `codes.timeout` when `opts.timeoutMs` passes without an answer.
   */
  request<M extends Method>(method: M, params: Methods[M]["params"], opts: RequestOptions = {}): Promise<Methods[M]["result"]> {
    if (!this.isReady()) {
      return Promise.reject(
        new RpcFailure({ code: codes.disconnected, message: "Not connected to Papote's backend." }),
      );
    }
    return this.send(method, params, opts.timeoutMs, opts.onProgress);
  }

  private send<M extends Method>(method: M, params: Methods[M]["params"], timeoutMs?: number, onProgress?: (report: CallProgress) => void): Promise<Methods[M]["result"]> {
    const socket = this.socket;
    if (!socket) {
      return Promise.reject(new RpcFailure({ code: codes.disconnected, message: "No socket." }));
    }
    const id = this.nextId++;
    return new Promise<Methods[M]["result"]>((resolve, reject) => {
      const timer = timeoutMs === undefined ? null : this.deps.setTimer(() => {
        if (!this.pending.delete(id)) return;
        reject(new RpcFailure({ code: codes.timeout, message: `No answer to ${method} came in time.` }));
      }, timeoutMs);
      this.pending.set(id, { resolve: resolve, reject, timer, ...(onProgress ? { onProgress } : {}) });
      try {
        socket.send(encodeRequest(id, method, params));
      } catch {
        this.settle(id);
        reject(new RpcFailure({ code: codes.disconnected, message: "The request could not be sent." }));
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

  /** Runs each handler with `arg`; one that throws goes to `reportError`, and the others still run. */
  private each<T>(handlers: Iterable<(arg: T) => void>, arg: T): void {
    for (const handler of handlers) {
      try {
        handler(arg);
      } catch (error) {
        this.deps.reportError(error);
      }
    }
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
      socket = this.deps.openSocket(`ws://${SERVER_HOST}:${launch.port}`, [PROTOCOL, `token.${launch.token}`]);
    } catch {
      this.retry("The socket could not be opened.");
      return;
    }
    this.socket = socket;
    socket.onopen = () => void this.hello(socket);
    socket.onmessage = (event) => {
      if (this.socket === socket && typeof event.data === "string") this.receive(event.data);
    };
    socket.onerror = () => undefined; // onclose follows and handles it
    socket.onclose = () => {
      if (this.socket !== socket) return;
      this.socket = null;
      this.drop("The connection to Papote's backend was lost.");
      const status = this.status();
      if (!this.stopped && status.kind !== "failed") {
        this.retry(status.kind === "ready" ? "The connection was lost." : "The backend refused or did not answer.");
      }
    };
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
        const reason = malformed ? MALFORMED_HELLO_REASON : `This shell speaks API ${API_VERSION}; the backend does not. Update Papote.`;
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
