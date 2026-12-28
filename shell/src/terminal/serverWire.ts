// The terminal's real wire (wiki: Terminal widget, "Attaching"; Terminal plugin, step 13): the
// `pty.*` family on the shell's one WebSocket. One router per connection keeps the streams of
// every widget and hands each `pty.*` notification to its stream's sink; each widget gets a
// `TerminalWire` bound to the place its node was mounted (workspace, plugin, view), which the
// shell names, never the view. Streams die with the socket: on a drop every sink hears
// `lost("dropped")`, and the session attaches again with `from` once `hello` succeeds.
// Two orders the server does not keep are kept here: an attach waits until the view's
// `plugin.viewOpened` is answered (a reconnect tells it again), and a stream sends one
// `pty.input` at a time, what is typed meanwhile going out together after it.

import { TERMINAL_INPUT_MAX_BYTES } from "@papote/plugin";
import type { Methods } from "../api/rpc";
import { base64OfBytes, bytesOfBase64, ptyAttachedOf, type PtyMethod, type PtyNote } from "../api/ptyWire";
import {
  NO_SOCKET,
  TerminalRefusalError,
  refusalOf,
  type TerminalAttach,
  type TerminalSink,
  type TerminalStream,
  type TerminalWire,
} from "./wire";
import { windowId } from "./windowId";
import { joined } from "./writeQueue";

/** What the router needs of the connection; `Connection` fits, tests pass a fake. */
export interface PtyPort {
  isReady(): boolean;
  request<M extends PtyMethod>(method: M, params: Methods[M]["params"]): Promise<Methods[M]["result"]>;
  onPty(handler: (note: PtyNote) => void): () => void;
  onReady(handler: () => void): () => void;
  onLost(handler: () => void): () => void;
  /** Settles once the server has answered the view's last `plugin.viewOpened`; absent: nothing to wait for. */
  viewTold?(workspace: string, plugin: string): Promise<void>;
}

/** Where the node was mounted: the shell's own knowledge, never a prop. */
export interface PtyPlace {
  workspace: string;
  plugin: string;
  /** `<slot>:<id>` of the view (`shell.tab:terminal`). */
  view: string;
}

/** The server's bounds of `pty.resize` (`terminal.create`'s): a size outside is `-32602`. */
export const PTY_SIZE = { minCols: 20, maxCols: 400, minRows: 5, maxRows: 200 } as const;

/** The most base64 text kept for streams whose answer is not read yet (a snapshot is about 2 MB). */
const EARLY_MAX_BYTES = 16 * 1024 * 1024;
/** Attaches made again for a stream whose start was cut, before the attach is refused. */
const CUT_RETRIES = 2;

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, Math.round(v)));

/** A request whose answer the widget does not wait on: a refusal (a viewer's late key) changes nothing. */
const quietly = (p: Promise<unknown>) => { p.catch(() => undefined); };

/**
 * Sends a stream's input one `pty.input` at a time, in the order typed: the server answers each
 * once its bytes are written, and runs each request in a task of its own, so two in flight could
 * swap. What is typed while one is in flight goes out next, joined up to the 64 KiB a request
 * carries. Pieces arrive whole characters already (input.ts), so joining them splits none.
 */
export function createInputSender(send: (data: Uint8Array) => Promise<unknown>, max = TERMINAL_INPUT_MAX_BYTES) {
  let waiting: Uint8Array[] = [];
  let busy = false;
  let stopped = false;
  const pump = () => {
    if (busy || stopped || waiting.length === 0) return;
    const take: Uint8Array[] = [];
    let size = 0;
    while (waiting.length > 0) {
      const next = waiting[0];
      if (!next || (take.length > 0 && size + next.length > max)) break;
      take.push(next);
      size += next.length;
      waiting.shift();
    }
    busy = true;
    void send(joined(take)).catch(() => undefined).finally(() => {
      busy = false;
      pump();
    });
  };
  return {
    push(data: Uint8Array): void {
      if (stopped || data.length === 0) return;
      waiting.push(data);
      pump();
    },
    stop(): void {
      stopped = true;
      waiting = [];
    },
  };
}

export interface PtyRouter {
  /** A wire for the widgets of `place`. */
  wire(place: PtyPlace): TerminalWire;
  /** How many streams are attached (tests, and the harness's readout). */
  readonly size: number;
  dispose(): void;
}

export function createPtyRouter(port: PtyPort): PtyRouter {
  const sinks = new Map<string, TerminalSink>();

  /** Attaches asked and not yet answered. */
  let asking = 0;
  /**
   * Notes of a stream not known yet, kept while an attach is asked: a socket may hand several
   * frames over in one task, so the start can be read before the answer's continuation runs.
   */
  let early: PtyNote[] = [];
  let earlyBytes = 0;
  /** Streams whose early notes passed the cap and were dropped: their start is incomplete. */
  const cut = new Set<string>();

  const deliver = (sink: TerminalSink, note: PtyNote) => {
    switch (note.type) {
      case "data": {
        const data = bytesOfBase64(note.params.data);
        if (!data) return;
        sink.data(note.params.snapshot === true ? { seq: note.params.seq, data, snapshot: true } : { seq: note.params.seq, data });
        return;
      }
      case "replayed":
        sink.replayed();
        return;
      case "state": {
        const { state, exitCode, holder, heldElsewhere, cols, rows } = note.params;
        sink.state({ state, exitCode, holder, heldElsewhere, cols, rows });
        return;
      }
      case "detached":
        sinks.delete(note.params.stream);
        sink.lost("closed");
        return;
    }
  };

  const onNote = (note: PtyNote) => {
    const sink = sinks.get(note.params.stream);
    if (sink) {
      deliver(sink, note);
      return;
    }
    if (asking === 0) return;
    earlyBytes += note.type === "data" ? note.params.data.length : 0;
    // A stream that floods before its answer is read is cut: its attach is made again (`attach`).
    if (earlyBytes <= EARLY_MAX_BYTES) early.push(note);
    else cut.add(note.params.stream);
  };

  /** Forgets `stream`'s early notes, and their bytes. */
  const forgetEarly = (stream: string) => {
    early = early.filter((n) => n.params.stream !== stream);
    earlyBytes = early.reduce((n, e) => n + (e.type === "data" ? e.params.data.length : 0), 0);
    cut.delete(stream);
  };

  /** Hands `stream`'s early notes to its sink, in order, and forgets them. */
  const takeEarly = (stream: string, sink: TerminalSink) => {
    const mine = early.filter((n) => n.params.stream === stream);
    early = early.filter((n) => n.params.stream !== stream);
    for (const note of mine) {
      if (sinks.get(stream) !== sink) return;
      deliver(sink, note);
    }
  };

  const doneAsking = () => {
    asking -= 1;
    if (asking === 0) {
      early = [];
      earlyBytes = 0;
      cut.clear();
    }
  };

  const onLost = () => {
    const gone = [...sinks.values()];
    sinks.clear();
    early = [];
    earlyBytes = 0;
    cut.clear();
    for (const sink of gone) sink.lost("dropped");
  };

  const unlisten = [port.onPty(onNote), port.onLost(onLost)];

  const attach = async (place: PtyPlace, request: TerminalAttach, sink: TerminalSink, retries = CUT_RETRIES): Promise<TerminalStream> => {
    if (!port.isReady()) throw new TerminalRefusalError(NO_SOCKET, "Not connected to Papote's backend.");
    let answer: unknown;
    asking += 1;
    try {
      await port.viewTold?.(place.workspace, place.plugin);
      answer = await port.request("pty.attach", { ...place, ...request, window: windowId() });
    } catch (err) {
      doneAsking();
      const r = refusalOf(err);
      throw new TerminalRefusalError(r.code, r.message);
    }
    const attached = ptyAttachedOf(answer);
    if (!attached) {
      doneAsking();
      throw new TerminalRefusalError(-32603, "The server's answer to pty.attach could not be read.");
    }
    const stream = attached.stream;
    // Its start was cut (notes dropped over the cap, `replayed` among them): that stream could never
    // go live, so it is let go and the attach made again.
    if (cut.has(stream)) {
      forgetEarly(stream);
      doneAsking();
      quietly(port.request("pty.detach", { stream }));
      if (retries <= 0) throw new TerminalRefusalError(-32603, "The terminal sent more than could be kept before its attach was answered.");
      return attach(place, request, sink, retries - 1);
    }
    sinks.set(stream, sink);
    // What came before the answer was read goes first, once the caller has the stream.
    queueMicrotask(() => {
      takeEarly(stream, sink);
      doneAsking();
    });
    const live = () => sinks.get(stream) === sink;
    const typed = createInputSender((data) => (live() ? port.request("pty.input", { stream, data: base64OfBytes(data) }) : Promise.resolve()));
    return {
      attached,
      input(data) {
        if (live()) typed.push(data);
      },
      resize(cols, rows) {
        if (!live()) return;
        quietly(port.request("pty.resize", {
          stream,
          cols: clamp(cols, PTY_SIZE.minCols, PTY_SIZE.maxCols),
          rows: clamp(rows, PTY_SIZE.minRows, PTY_SIZE.maxRows),
        }));
      },
      ack(seq) {
        if (live()) quietly(port.request("pty.ack", { stream, seq }));
      },
      hold() {
        if (live()) quietly(port.request("pty.hold", { stream }));
      },
      detach() {
        typed.stop();
        if (!live()) return;
        sinks.delete(stream);
        quietly(port.request("pty.detach", { stream }));
      },
    };
  };

  return {
    wire: (place) => {
      const at = { ...place };
      return {
        attach: (request, sink) => attach(at, request, sink),
        // After every handler of the `hello`, so the views' new `viewOpened` is sent first.
        onReady: (fn) => port.onReady(() => { queueMicrotask(fn); }),
      };
    },
    get size() {
      return sinks.size;
    },
    dispose() {
      for (const stop of unlisten) stop();
      sinks.clear();
    },
  };
}
