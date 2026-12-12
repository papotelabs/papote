// What a terminal widget needs from a session's stream (wiki: Terminal widget, "Attaching"),
// shaped on the core's `pty.*` family: attach with a size and a mode, bytes in with their offset
// (`seq`), acks once xterm has parsed them, input, resize, "Hold here" and the session's state.
// Bytes are bytes here: base64 is the reader's business. The real reader is `serverWire.ts`;
// `fakeWire.ts` is a scripted local echo for the harness and the tests, and `unavailableWire`
// refuses.

/** `pty.attach`'s request, less what the shell adds from where it mounted the node (workspace, plugin, view). */
export interface TerminalAttach {
  session: string;
  cols: number;
  rows: number;
  /** `hold` sends input and sets the size; `view` does neither. */
  mode: "hold" | "view";
  /** Resume after this offset (a reconnect); absent: the core's snapshot first. */
  from?: number;
}

/** What the core answered: whether this stream holds the session, the offset live output starts at, and the size. */
export interface TerminalAttached {
  stream: string;
  holder: boolean;
  /** Another widget holds the session ("Held elsewhere"). Both false: nobody holds, and `hold()` takes it. */
  heldElsewhere: boolean;
  seq: number;
  state: "running" | "ended";
  exitCode?: number;
  cols: number;
  rows: number;
}

/** A piece of output: `seq` the offset of its first byte in the session's output; `snapshot` while repainting. */
export interface TerminalChunk {
  /** On a snapshot chunk, the offset live output continues at: a snapshot occupies no offsets. */
  seq: number;
  data: Uint8Array;
  snapshot?: boolean;
}

/** The session's state (`pty.state`). */
export interface TerminalStateNote {
  state: "running" | "ended";
  exitCode?: number;
  /** Present when the holder changed, with `heldElsewhere`. */
  holder?: boolean;
  heldElsewhere?: boolean;
  /** Present when the session's size changed: a viewer draws at it. */
  cols?: number;
  rows?: number;
}

/** Why a stream is gone: the socket dropped (attach again with `from`), or the core closed the session (`pty.detached`). */
export type TerminalLoss = "dropped" | "closed";

/** Where a stream delivers what the core sends. */
export interface TerminalSink {
  data(chunk: TerminalChunk): void;
  /** The start (snapshot or ring replay) is complete: what follows is live. May come again. */
  replayed(): void;
  state(note: TerminalStateNote): void;
  /** The stream is gone. */
  lost(why: TerminalLoss): void;
}

/** One attached stream. */
export interface TerminalStream {
  readonly attached: TerminalAttached;
  /** What the person typed or pasted, at most `TERMINAL_INPUT_MAX_BYTES`; the holder only. */
  input(data: Uint8Array): void;
  /** The holder only. */
  resize(cols: number, rows: number): void;
  /** xterm has parsed the output up to `seq` (exclusive). */
  ack(seq: number): void;
  /** "Hold here": this stream takes the hold; every stream of the session hears it by `state`. */
  hold(): void;
  detach(): void;
}

/** Why an attach failed: `-32001` (not this plugin's session), `-1` (no socket), or no wire. */
export interface TerminalRefusal {
  code: number;
  message: string;
}

/** A refusal as an error, what a wire rejects with. */
export class TerminalRefusalError extends Error implements TerminalRefusal {
  constructor(readonly code: number, message: string) {
    super(message);
    this.name = "TerminalRefusalError";
  }
}

/** Attaches to sessions; one per widget. */
export interface TerminalWire {
  /** Resolves with the stream, or rejects with a {@link TerminalRefusal}. */
  attach(request: TerminalAttach, sink: TerminalSink): Promise<TerminalStream>;
  /** Calls `fn` each time the wire can attach again after its socket dropped; answers the stop. */
  onReady?(fn: () => void): () => void;
}

/** Narrows a rejection to a refusal; anything else becomes one with its message. */
export function refusalOf(err: unknown): TerminalRefusal {
  if (typeof err === "object" && err !== null && "code" in err && "message" in err) {
    const { code, message } = err;
    if (typeof code === "number" && typeof message === "string") return { code, message };
  }
  return { code: -32000, message: err instanceof Error ? err.message : String(err) };
}

/** The code of a refusal from the shell itself, not the core: no wire to attach on. */
export const NO_WIRE = -32099;
/** The code of an attach that failed because the socket was down or dropped (`codes.disconnected`). */
export const NO_SOCKET = -1;

/** A wire that refuses every attach with `message`. */
export function unavailableWire(message: string): TerminalWire {
  return { attach: () => Promise.reject(new TerminalRefusalError(NO_WIRE, message)) };
}
