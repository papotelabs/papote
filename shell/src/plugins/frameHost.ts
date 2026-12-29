// Render frames (wiki: Diagrams plugin › The core: render frames): a plugin's drawing module run
// in a hidden, sandboxed iframe of the app's `papote-frame` scheme (crates/papote-app/src/
// frame_protocol.rs), which turns a fenced block's text into SVG text. The shell cleans that SVG
// before it meets the page (ui/lib/diagrams/svgClean.ts); nothing the frame says is trusted.
//
// - One frame per workspace, plugin and module, started on the first draw: the loader says
//   `ready`, is sent the module's text (fetched with `plugin.view`, as a view's is), says
//   `loaded`. A frame whose realm is frozen after all is refused: it could not draw Mermaid.
// - One draw at a time, in the order asked; 15 s to start, 10 s a draw. A draw that overruns
//   stops the frame (the next draw starts a new one); so does 5 minutes without a draw.
// - A start that fails (no answer in time, a module that does not load, a frozen realm, a stop
//   meanwhile) fails at once every draw asked before it failed, with its error: a document of ten
//   blocks waits for one start, not ten. A draw asked after the failure starts the frame again.
// - The block's text is at most 256 KiB; the SVG answered at most 2,000,000 characters.
// - Messages are taken only from the frame's own window and an opaque origin, shaped `{ papoteFrame: 1, kind, … }`.
//
// The DOM part (`mountIframe`) is apart from the logic, so the logic is tested without a page.

import { isRecord } from "../api/patch";

export const MAX_FENCE_SOURCE = 256 * 1024;
export const MAX_FRAME_SVG = 2_000_000;
export const FRAME_START_MS = 15_000;
export const FRAME_DRAW_MS = 10_000;
export const FRAME_IDLE_MS = 5 * 60_000;

/** The app's colours and font, so the drawing matches the page (and is drawn again on a theme switch). */
export type FrameTheme = Record<string, string | boolean>;

export interface DrawRequest {
  lang: string;
  source: string;
  theme: FrameTheme;
}

export interface FrameKey {
  workspace: string;
  plugin: string;
  /** The module's path in the plugin (`dist/frames/draw.js`). */
  frame: string;
}

/** A mounted frame: send it a message, take it away. */
export interface FramePort {
  post(message: unknown): void;
  remove(): void;
}

export interface FrameDeps {
  /** The module's text (`plugin.view`). */
  load(key: FrameKey): Promise<string>;
  /** Puts a frame of `url` in the page; `onMessage` hears only what that frame posts. */
  mount(url: string, onMessage: (data: unknown) => void): FramePort;
  setTimeout(run: () => void, ms: number): unknown;
  clearTimeout(handle: unknown): void;
}

/** The loader's address: `http://papote-frame.localhost` on Windows, `papote-frame://localhost` elsewhere. */
export function frameUrl(userAgent: string): string {
  return /Windows/.test(userAgent) ? "http://papote-frame.localhost/" : "papote-frame://localhost/";
}

const message = (kind: string, rest: Record<string, unknown> = {}) => ({ papoteFrame: 1, kind, ...rest });

/** An error the frame sent, as one short line. */
function said(value: unknown, fallback: string): string {
  return typeof value === "string" && value.trim() !== "" ? value.slice(0, 2000) : fallback;
}

/**
 * What a frame's failure is, for who words it to the person (ui/lib/diagrams/MarkdownDiagram.tsx):
 * the frame did not start, was taken away while the draw waited, or the draw overran. Any other
 * error carries the frame's own words (a syntax error) or a limit's.
 */
export type FrameFailure = "start" | "stopped" | "slow";

export class FrameError extends Error {
  constructor(
    readonly kind: FrameFailure,
    message: string,
  ) {
    super(message);
    this.name = "FrameError";
  }
}

const notStarted = (message: string) => new FrameError("start", message);

interface Pending {
  resolve(svg: string): void;
  reject(error: Error): void;
  timer: unknown;
}

class Frame {
  private port: FramePort | null = null;
  private started: Promise<void> | null = null;
  private failStart: ((error: Error) => void) | null = null;
  private readonly pending = new Map<number, Pending>();
  private queue: Promise<unknown> = Promise.resolve();
  private next = 0;
  private idle: unknown = null;
  /** How many draws were asked so far: each one's place in the order. */
  private asked = 0;
  /** The last start that failed, and the last draw asked before it did: the draws up to it fail with it. */
  private failed: { error: Error; upTo: number } | null = null;

  constructor(
    private readonly key: FrameKey,
    private readonly url: string,
    private readonly deps: FrameDeps,
  ) {}

  draw(request: DrawRequest): Promise<string> {
    if (request.source.length > MAX_FENCE_SOURCE) return Promise.reject(new Error("The block is over 256 KiB."));
    const place = ++this.asked;
    const run = async () => {
      // Asked before a start failed: it waited on that start, and fails with it rather than start again.
      if (this.failed !== null && place <= this.failed.upTo) throw this.failed.error;
      this.started ??= this.start();
      await this.started;
      return this.send(request);
    };
    const done = this.queue.then(run, run);
    this.queue = done.catch(() => undefined);
    this.touch();
    return done;
  }

  /** Takes the frame away; what waits on it fails with `why`. */
  stop(why: Error = new FrameError("stopped", "The render frame was stopped.")): void {
    if (this.idle !== null) this.deps.clearTimeout(this.idle);
    this.idle = null;
    this.port?.remove();
    this.port = null;
    this.started = null;
    this.failStart?.(why);
    this.failStart = null;
    for (const p of this.pending.values()) {
      this.deps.clearTimeout(p.timer);
      p.reject(why);
    }
    this.pending.clear();
  }

  private touch(): void {
    if (this.idle !== null) this.deps.clearTimeout(this.idle);
    this.idle = this.deps.setTimeout(() => { this.idle = null; this.stop(); }, FRAME_IDLE_MS);
  }

  private start(): Promise<void> {
    const source = this.deps.load(this.key);
    // A failed fetch is told when the loader is ready; until then it is not unhandled.
    source.catch(() => undefined);
    const started = new Promise<void>((resolve, reject) => {
      const timer = this.deps.setTimeout(() => { this.stop(notStarted("The render frame did not start in 15 s.")); }, FRAME_START_MS);
      const settle = (error: Error | null) => {
        this.deps.clearTimeout(timer);
        this.failStart = null;
        if (error === null) resolve();
        else reject(error);
      };
      this.failStart = (error) => { settle(error); };
      this.port = this.deps.mount(this.url, (data) => {
        if (!isRecord(data) || data.papoteFrame !== 1) return;
        switch (data.kind) {
          case "ready":
            if (data.frozen === true) {
              this.stop(notStarted("The render frame's Object.prototype is frozen: it cannot draw."));
              return;
            }
            source.then(
              (text) => { this.port?.post(message("load", { source: text })); },
              (error: unknown) => { this.stop(notStarted(`The render frame's module could not be fetched: ${error instanceof Error ? error.message : String(error)}`)); },
            );
            return;
          case "loaded":
            settle(null);
            return;
          case "failed":
            this.stop(notStarted(`The render frame's module did not load: ${said(data.error, "no reason given")}`));
            return;
          case "drawn":
            this.settle(data);
            return;
        }
      });
    });
    // A start that failed fails the draws asked so far (`draw`), and is tried again by one asked later.
    started.catch((error: unknown) => {
      if (this.started === started) this.started = null;
      this.failed = { error: error instanceof Error ? error : notStarted(String(error)), upTo: this.asked };
    });
    return started;
  }

  private send(request: DrawRequest): Promise<string> {
    return new Promise((resolve, reject) => {
      const id = ++this.next;
      const timer = this.deps.setTimeout(() => {
        this.pending.delete(id);
        const slow = new FrameError("slow", "Drawing took longer than 10 s.");
        reject(slow);
        this.stop(slow);
      }, FRAME_DRAW_MS);
      this.pending.set(id, { resolve, reject, timer });
      this.port?.post(message("draw", { id, lang: request.lang, source: request.source, theme: request.theme }));
    });
  }

  private settle(data: Record<string, unknown>): void {
    const id = data.id;
    if (typeof id !== "number") return;
    const p = this.pending.get(id);
    if (!p) return;
    this.pending.delete(id);
    this.deps.clearTimeout(p.timer);
    if (typeof data.svg === "string") {
      if (data.svg.length > MAX_FRAME_SVG) p.reject(new Error("The drawing is over 2 MB."));
      else p.resolve(data.svg);
    } else {
      p.reject(new Error(said(data.error, "The render frame answered no drawing.")));
    }
  }
}

/** Every render frame of the page, by workspace, plugin and module. */
export class FrameHost {
  private readonly frames = new Map<string, Frame>();

  constructor(
    private readonly deps: FrameDeps,
    private readonly url: string,
  ) {}

  /** Draws `request` with `key`'s module: its SVG text, not yet cleaned. */
  draw(key: FrameKey, request: DrawRequest): Promise<string> {
    const id = `${key.workspace}\n${key.plugin}\n${key.frame}`;
    let frame = this.frames.get(id);
    if (!frame) {
      frame = new Frame(key, this.url, this.deps);
      this.frames.set(id, frame);
    }
    return frame.draw(request);
  }

  /** Stops `plugin`'s frames (every workspace when none is named): it was reloaded or removed. */
  stopPlugin(plugin: string, workspace?: string): void {
    for (const [id, frame] of this.frames) {
      const [ws, p] = id.split("\n");
      if (p === plugin && (workspace === undefined || ws === workspace)) {
        frame.stop();
        this.frames.delete(id);
      }
    }
  }
}

/** How a message event from a sandboxed frame names its opaque origin. */
export const OPAQUE_ORIGIN = "null";

/**
 * A `message` listener that hears only the frame: the event must come from the frame's own window
 * (`frame()`, read at each event: it is null until the iframe is in the page and after it is gone)
 * and from an opaque origin. The window is the real check: every sandboxed frame shares the origin
 * "null", so the origin alone tells nothing; it is checked too so that a frame that somehow lost
 * its sandbox (an `allow-same-origin` added by mistake) is refused rather than trusted.
 */
export function frameListener(frame: () => unknown, onMessage: (data: unknown) => void): (event: MessageEvent<unknown>) => void {
  return (event) => {
    if (event.origin !== OPAQUE_ORIGIN) return;
    const own = frame();
    if (own === null || own === undefined || event.source !== own) return;
    onMessage(event.data);
  };
}

/** The DOM's frame: hidden, sandboxed to scripts only, out of the tab order and of the accessibility tree. */
export function mountIframe(url: string, onMessage: (data: unknown) => void): FramePort {
  const iframe = document.createElement("iframe");
  iframe.setAttribute("sandbox", "allow-scripts");
  iframe.setAttribute("aria-hidden", "true");
  iframe.setAttribute("tabindex", "-1");
  iframe.title = "Render frame";
  iframe.dataset.renderFrame = "";
  // Laid out (Mermaid measures its text) but never seen nor hit.
  iframe.style.cssText = "position:fixed;inset-inline-start:-20000px;inset-block-start:0;inline-size:1600px;block-size:1200px;border:0;visibility:hidden;pointer-events:none;";
  // The frame loads once, the loader's document. A second `load` means it navigated away (a plugin's
  // script did it): from then on it hears nothing more and is not heard. Best effort, not a wall:
  // the page cannot see a sandboxed frame navigate before its `load`, and the new document keeps
  // the same window and the opaque origin "null", so what it posts, and what is posted to it,
  // between the navigation and that `load` still goes through. What holds whatever document is
  // there is the sandbox (scripts only, never the shell's origin) and the frame's being the
  // plugin's own renderer: it is sent only the plugin's module and the block's text.
  let loads = 0;
  let navigatedAway = false;
  iframe.addEventListener("load", () => {
    loads += 1;
    if (loads > 1) navigatedAway = true;
  });
  const listener = frameListener(() => iframe.contentWindow, (data) => { if (!navigatedAway) onMessage(data); });
  window.addEventListener("message", listener);
  iframe.src = url;
  document.body.appendChild(iframe);
  const frame: FramePort = {
    // The frame's origin is opaque, and an opaque origin has no name to target: postMessage(m,
    // "null") throws a SyntaxError, so "*" is the only target that reaches it. The message goes to
    // this iframe's window alone, whose sandbox attribute holds across any navigation. What is sent
    // is the plugin's own module and the block's text, nothing of the page's.
    post: (m) => { iframe.contentWindow?.postMessage(m, "*"); },
    remove: () => {
      window.removeEventListener("message", listener);
      iframe.remove();
    },
  };
  // Once its navigation away is seen (above, best effort) it gets nothing more.
  return { ...frame, post: (m) => { if (!navigatedAway) frame.post(m); } };
}
