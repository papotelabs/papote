// The screencast reader's state (wiki: Browser plugin › Piece 9 as built): one stream of one
// page for one view, started while the view is on screen and connected, stopped when it is
// hidden, unmounted or the socket drops, and started again after a reconnection (the server's
// streams die with the socket). Each frame is drawn by the caller's `draw`, then acknowledged:
// the server sends the next only after that, so a slow screen never queues frames. A resize
// restarts the stream at the new size once the box holds still (there is no resize method); for
// an agent's page the size also follows the page's own (ui/lib/Screencast.tsx, screencastLayout.ts).
// A change of Papote's theme restarts it too, so the person's tabs take the new colour scheme.
// No DOM here: the component (ui/lib/Screencast.tsx) feeds it the box, visibility and readiness.

import type { BrowserColorScheme } from "@bindings/BrowserColorScheme";
import type { BrowserFrameMeta } from "@bindings/BrowserFrameMeta";
import type { BrowserPageOwner } from "@bindings/BrowserPageOwner";
import type { ScreencastFrameParams } from "@bindings/ScreencastFrameParams";
import type { ScreencastLiveParams } from "@bindings/ScreencastLiveParams";
import { createStore, type SetStoreFunction } from "solid-js/store";
import { RpcFailure, codes, type Methods } from "../api/rpc";
import { themeMode } from "./theme";

/** The page a view streams, named as `plugin.call` names a view (decision 16). */
export interface ScreencastTarget {
  workspace: string;
  plugin: string;
  /** `<slot>:<id>` of where the view is mounted (`shell.tab:browser`). */
  view: string;
  page: BrowserPageOwner;
  /** JPEG quality 1–100; the server's 70 when absent. */
  quality?: number;
}

/** The input relay's methods (piece 10): the person's input to the stream's page. */
export type RelayMethod = "screencast.mouse" | "screencast.key" | "screencast.text";

/** A relay method's params without `stream`, which the reader adds. */
export type RelayParams<M extends RelayMethod> = Omit<Methods[M]["params"], "stream">;

/** The stream's size in device pixels: the drawing area times `devicePixelRatio`. */
export interface StreamSize {
  width: number;
  height: number;
  /** The ratio they were multiplied by; the server divides by it to size the person's page in CSS pixels. */
  dpr?: number;
}

/** What the connection must offer the reader; `Connection` fits, tests pass a fake. */
export interface ScreencastPort {
  isReady(): boolean;
  request<M extends "screencast.start" | "screencast.ack" | "screencast.stop" | "screencast.takeOver" | RelayMethod>(
    method: M,
    params: Methods[M]["params"],
  ): Promise<Methods[M]["result"]>;
  onScreencastFrame(handler: (frame: ScreencastFrameParams) => void): () => void;
  onScreencastLive(handler: (live: ScreencastLiveParams) => void): () => void;
}

/**
 * - `paused`: not on screen (or no size yet), nothing streams;
 * - `disconnected`: the socket is down, the stream starts again once it is back;
 * - `starting`: `screencast.start` asked, no answer yet;
 * - `streaming`: the stream runs (see `live` for whether its page is open);
 * - `refused`: the server refused the stream (`error` says why); tried again by `retry`.
 */
export type ScreencastPhase = "paused" | "disconnected" | "starting" | "streaming" | "refused";

export interface ScreencastState {
  phase: ScreencastPhase;
  /** Whether the page is open: `false` while the stream waits for it; `null` before any answer. */
  live: boolean | null;
  /** The server's words when it refused the stream. */
  error: string | null;
  /** The last drawn frame's page metadata (the input relay maps clicks with it). */
  meta: BrowserFrameMeta | null;
  /** Whether a frame has been drawn since the target was set: the canvas has a picture. */
  hasPicture: boolean;
  /** The server's words when it last refused the person's input (piece 10); `null` once one goes through. */
  inputError: string | null;
  /** Whether this stream holds its agent's page (taken over, piece 13): the page takes input. */
  held: boolean;
}

export interface ReaderTimers {
  later: (fn: () => void, ms: number) => unknown;
  cancel: (handle: unknown) => void;
}

/** How long the box must hold its new size before the stream starts again at it (chosen). */
export const RESIZE_SETTLE_MS = 250;
/** The server's bounds of `maxWidth` and `maxHeight` (Piece 9 as built, the protocol table). */
export const STREAM_BOUNDS = { minSide: 16, maxWidth: 3840, maxHeight: 2160 } as const;

/** A box in CSS pixels as a stream size in device pixels, within the server's bounds; `null` for an empty box. */
export function streamSizeOf(cssWidth: number, cssHeight: number, dpr: number): StreamSize | null {
  if (![cssWidth, cssHeight].every((n) => n > 0)) return null;
  const ratio = Number.isFinite(dpr) && dpr > 0 ? dpr : 1;
  const clamp = (v: number, max: number) => Math.min(max, Math.max(STREAM_BOUNDS.minSide, Math.round(v * ratio)));
  return { width: clamp(cssWidth, STREAM_BOUNDS.maxWidth), height: clamp(cssHeight, STREAM_BOUNDS.maxHeight), dpr: ratio };
}

const sameSize = (a: StreamSize, b: StreamSize) => a.width === b.width && a.height === b.height;

/** Whether two page owners name the same page: the person's active tab, one numbered tab, or one conversation's page. */
export function samePage(a: BrowserPageOwner, b: BrowserPageOwner): boolean {
  if (a === "person" || b === "person") return a === b;
  if ("tab" in a || "tab" in b) return "tab" in a && "tab" in b && a.tab === b.tab;
  return a.conversation === b.conversation;
}

/** Whether two targets are the same stream's: one view of one page, at one quality. */
export function sameTarget(a: ScreencastTarget, b: ScreencastTarget): boolean {
  return a.workspace === b.workspace && a.plugin === b.plugin && a.view === b.view && a.quality === b.quality && samePage(a.page, b.page);
}

/** The stream asked or running: `stream` is null until `screencast.start` answers. */
interface Current {
  token: number;
  target: ScreencastTarget;
  size: StreamSize;
  stream: number | null;
  /** The last frame number handled, so an older or repeated one is ignored. */
  lastFrame: number;
}

const browserTimers: ReaderTimers = {
  later: (fn, ms) => setTimeout(fn, ms),
  cancel: (handle) => {
    clearTimeout(handle as ReturnType<typeof setTimeout>);
  },
};

export class ScreencastReader {
  readonly state: ScreencastState;
  private readonly set: SetStoreFunction<ScreencastState>;
  private target: ScreencastTarget | null = null;
  private size: StreamSize | null = null;
  private visible = true;
  /** Papote's theme as drawn, sent with each start; the component feeds its changes. */
  private scheme: BrowserColorScheme = themeMode();
  private ready: boolean;
  private disposed = false;
  private current: Current | null = null;
  private token = 0;
  /** A frame that came before its stream's `screencast.start` answer, kept until it comes. */
  private early: ScreencastFrameParams | null = null;
  /** `screencast.live` notices that came before the start answer, the latest per stream. */
  private readonly earlyLive = new Map<number, boolean>();
  private resizeTimer: unknown = null;
  private readonly unlisten: (() => void)[];

  constructor(
    private readonly port: ScreencastPort,
    /** Draws one frame on the canvas; resolves once drawn (or once drawing failed). */
    private readonly draw: (frame: ScreencastFrameParams) => Promise<void>,
    private readonly timers: ReaderTimers = browserTimers,
  ) {
    this.ready = port.isReady();
    const [state, set] = createStore<ScreencastState>({
      phase: this.ready ? "paused" : "disconnected",
      live: null,
      error: null,
      meta: null,
      hasPicture: false,
      inputError: null,
      held: false,
    });
    this.state = state;
    this.set = set;
    this.unlisten = [
      port.onScreencastFrame((frame) => { this.onFrame(frame); }),
      port.onScreencastLive((live) => { this.onLive(live); }),
    ];
  }

  /** The page to stream; a new one forgets the old picture. */
  setTarget(target: ScreencastTarget | null): void {
    if (target && this.target && sameTarget(target, this.target)) return;
    this.target = target ? { ...target } : null;
    this.set({ hasPicture: false, meta: null, live: null, error: null, inputError: null });
    this.end();
    this.reconcile();
  }

  /** The box's size in device pixels, `null` when it has none (hidden by `display: none`). */
  setSize(size: StreamSize | null): void {
    this.size = size ? { ...size } : null;
    const current = this.current;
    if (current && size && !sameSize(current.size, size)) {
      // Keep streaming at the old size while the box moves; start again once it holds still.
      this.cancelResize();
      this.resizeTimer = this.timers.later(() => {
        this.resizeTimer = null;
        this.end();
        this.reconcile();
      }, RESIZE_SETTLE_MS);
      return;
    }
    // Back to the running stream's size before it restarted: it keeps running.
    if (current && size) this.cancelResize();
    this.reconcile();
  }

  /** Whether the view is on screen (the document shown and the element in sight). */
  setVisible(visible: boolean): void {
    if (visible === this.visible) return;
    this.visible = visible;
    if (visible) this.set("error", null);
    this.reconcile();
  }

  /** Whether the connection is ready; streams die with the socket, so a drop forgets them. */
  setReady(ready: boolean): void {
    if (ready === this.ready) return;
    this.ready = ready;
    if (!ready) this.end();
    else this.set("error", null);
    this.reconcile();
  }

  /**
   * Papote's theme, resolved: the person's tabs take it as their `prefers-color-scheme` from a
   * stream's start, so a change starts the running stream again. Nothing while none runs.
   */
  setColorScheme(scheme: BrowserColorScheme): void {
    if (scheme === this.scheme) return;
    this.scheme = scheme;
    if (!this.current) return;
    this.end();
    this.reconcile();
  }

  /** Asks again after a refusal. */
  retry(): void {
    this.set("error", null);
    this.end();
    this.reconcile();
  }

  /**
   * Sends the person's input to the stream's page (piece 10), in order, without waiting: the
   * server queues it per page. Nothing goes while no stream runs or its page is closed; a
   * refusal (an agent's page, a browser shortcut) is kept in `inputError`, cleared by the next
   * input that goes through. Answers whether it was sent.
   */
  send<M extends RelayMethod>(method: M, params: RelayParams<M>): boolean {
    const stream = this.current?.stream;
    if (this.disposed || stream === null || stream === undefined || this.state.live !== true || !this.port.isReady()) return false;
    const token = this.current?.token;
    const full = { ...params, stream } as Methods[M]["params"];
    this.port.request(method, full).then(
      () => { if (this.current?.token === token && this.state.inputError !== null) this.set("inputError", null); },
      (error: unknown) => {
        if (this.current?.token !== token) return;
        if (error instanceof RpcFailure && error.code === codes.disconnected) return;
        this.set("inputError", error instanceof Error ? error.message : String(error));
      },
    );
    return true;
  }

  /**
   * Takes over the agent's page the stream watches (`on`), or releases it (piece 13). Nothing
   * while no stream runs: a new stream holds nothing (the server released the page with the old
   * one). A refusal is kept in `inputError`.
   */
  takeOver(on: boolean): void {
    const current = this.current;
    const stream = current?.stream;
    if (this.disposed || !current || stream === null || stream === undefined || !this.port.isReady()) return;
    const token = current.token;
    this.port.request("screencast.takeOver", { stream, on }).then(
      (result) => { if (this.current?.token === token) this.set({ held: result.held, inputError: null }); },
      (error: unknown) => {
        if (this.current?.token !== token) return;
        if (error instanceof RpcFailure && error.code === codes.disconnected) return;
        this.set("inputError", error instanceof Error ? error.message : String(error));
      },
    );
  }

  /** Stops the stream and stops listening; the reader is done. */
  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    this.end();
    for (const stop of this.unlisten) stop();
  }

  private reconcile(): void {
    const { target, size } = this;
    if (this.disposed) return;
    if (!this.ready || !this.visible || !target || !size) {
      this.end();
      this.set("phase", this.ready ? "paused" : "disconnected");
      return;
    }
    // Running already, or refused and not asked again (each retry, reconnection, return to
    // screen or new target clears `error`).
    if (this.current || this.state.error !== null) return;
    this.begin(target, size);
  }

  private begin(target: ScreencastTarget, size: StreamSize): void {
    const token = ++this.token;
    const current: Current = { token, target, size, stream: null, lastFrame: -1 };
    this.current = current;
    this.early = null;
    this.earlyLive.clear();
    this.set("phase", "starting");
    const params = {
      workspace: target.workspace,
      plugin: target.plugin,
      view: target.view,
      page: target.page,
      maxWidth: size.width,
      maxHeight: size.height,
      ...(size.dpr === undefined ? {} : { devicePixelRatio: size.dpr }),
      ...(target.quality === undefined ? {} : { quality: target.quality }),
      colorScheme: this.scheme,
    };
    this.port.request("screencast.start", params).then(
      (result) => {
        if (this.current?.token !== token) {
          // Hidden, resized or unmounted meanwhile: this stream is nobody's.
          this.stopStream(result.stream);
          return;
        }
        current.stream = result.stream;
        // A notice sent after the server built its answer is newer than `result.live`.
        const live = this.earlyLive.get(result.stream) ?? result.live;
        this.earlyLive.clear();
        this.set({ phase: "streaming", live });
        const early = this.early;
        this.early = null;
        if (early) this.onFrame(early);
      },
      (error: unknown) => {
        if (this.current?.token !== token) return;
        this.current = null;
        if (error instanceof RpcFailure && error.code === codes.disconnected) {
          // The socket dropped: `setReady(false)` follows and the reconnection starts it again.
          this.set("phase", "disconnected");
          return;
        }
        this.set({ phase: "refused", error: error instanceof Error ? error.message : String(error) });
      },
    );
  }

  /** Forgets the current stream, telling the server when the socket is still up. */
  private end(): void {
    this.cancelResize();
    this.early = null;
    this.earlyLive.clear();
    // The server releases a taken page with its stream.
    if (this.state.held) this.set("held", false);
    const current = this.current;
    if (!current) return;
    this.current = null;
    this.token += 1;
    if (current.stream !== null) this.stopStream(current.stream);
  }

  private stopStream(stream: number): void {
    if (!this.ready || !this.port.isReady()) return;
    this.port.request("screencast.stop", { stream }).catch(() => undefined);
  }

  private cancelResize(): void {
    if (this.resizeTimer !== null) this.timers.cancel(this.resizeTimer);
    this.resizeTimer = null;
  }

  private onFrame(frame: ScreencastFrameParams): void {
    const current = this.current;
    if (!current) return;
    if (current.stream === null) {
      // Before `screencast.start` answered: may be this stream's. Only the latest is kept.
      this.early = frame;
      return;
    }
    if (frame.stream !== current.stream || frame.frame <= current.lastFrame) return;
    current.lastFrame = frame.frame;
    const stream = current.stream;
    const token = current.token;
    void this.draw(frame)
      .catch(() => undefined)
      .then(() => {
        // Stopped while drawing: no acknowledgement for a stream that is gone.
        if (this.current?.token !== token) return;
        this.set({ meta: frame.meta, hasPicture: true });
        // Even a frame that would not decode is acknowledged, or the stream would stall on it.
        this.port.request("screencast.ack", { stream, frame: frame.frame }).catch(() => undefined);
      });
  }

  private onLive(live: ScreencastLiveParams): void {
    const current = this.current;
    if (!current) return;
    if (current.stream === null) {
      // Before `screencast.start` answered: may be this stream's, applied with the answer.
      this.earlyLive.set(live.stream, live.live);
      return;
    }
    if (current.stream !== live.stream) return;
    this.set("live", live.live);
  }
}
