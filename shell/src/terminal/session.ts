// One terminal's stream (wiki: Terminal widget, "Attaching", "Size", "Input"): attaches to a
// session on a `TerminalWire`, paints the snapshot held off screen (phase `replaying`), writes live
// output once a frame and acks what xterm parsed, sends input and the holder's size. A viewer
// draws the holder's size and may take the hold ("Hold here"). A dropped socket leaves the phase
// `detached` until the wire is ready again, then attaches with `from`, the offset of everything
// received, so the ring resumes it and nothing is painted twice. The screen is an interface over
// xterm, so this runs in a test with no DOM. The view hears `state`, `ready`, `holder`, `resize`
// and `exit`, never a byte.

import type { TerminalPhase } from "@papote/plugin";
import { createStore } from "solid-js/store";
import { createResizeSettler, type Cells, type SettleTimers } from "./fit";
import { inputPieces } from "./input";
import { createWriteQueue } from "./writeQueue";
import {
  NO_SOCKET,
  refusalOf,
  type TerminalLoss,
  type TerminalSink,
  type TerminalStateNote,
  type TerminalStream,
  type TerminalWire,
} from "./wire";

/** What the session needs of xterm. */
export interface TermScreen {
  write(data: Uint8Array, parsed: () => void): void;
  resize(cols: number, rows: number): void;
}

export type Emit = (name: string, payload: unknown) => void;

export interface SessionDeps {
  wire: TerminalWire;
  screen: TermScreen;
  emit: Emit;
  /** Runs `fn` at the next animation frame; answers a cancel. */
  frame: (fn: () => void) => () => void;
  timers?: SettleTimers;
}

/** `idle`: no session named, the placeholder shows. */
export type SessionPhase = TerminalPhase | "idle";

export interface SessionState {
  phase: SessionPhase;
  /** The core's words for `refused`. */
  message: string | null;
  holder: boolean;
  /** Another widget holds the session. */
  heldElsewhere: boolean;
  /** The session's size: the holder's box, or for a viewer the holder's size. */
  cols: number;
  rows: number;
  exitCode: number | null;
}

/** What the widget asked to show, kept for a resume and for Try again. */
interface Wanted {
  session: string;
  readOnly: boolean;
}

export function createTerminalSession(deps: SessionDeps) {
  const [state, setState] = createStore<SessionState>({
    phase: "idle", message: null, holder: false, heldElsewhere: false, cols: 0, rows: 0, exitCode: null,
  });
  let stream: TerminalStream | null = null;
  /** Bumped on each attach and detach: what an older attach delivers late is dropped. */
  let generation = 0;
  let acked = 0;
  let replayed = false;
  let answered = false;
  /** `ready` is told once per attach, though a stream that fell behind replays again. */
  let readyTold = false;
  /** The size the box gives, in cells; the next attach asks for it, and the holder sends it. */
  let box: Cells | null = null;
  let wanted: Wanted | null = null;
  /** Set while the socket is down: attach again, from `resumeFrom`, once the wire is ready. */
  let waiting = false;
  let resumeFrom: number | undefined;
  /**
   * This window asked to hold and was seated as a viewer (the server may not have seen its old
   * socket close yet, after a reload): it takes the hold once nobody holds. Cleared on holding.
   */
  let claiming = false;

  const setPhase = (phase: SessionPhase, message: string | null = null) => {
    if (state.phase === phase && state.message === message) return;
    setState({ phase, message });
    if (phase !== "idle") deps.emit("state", message === null ? { phase } : { phase, message });
  };

  const queue = createWriteQueue({
    write: (data, parsed) => { deps.screen.write(data, parsed); },
    ack: (seq) => {
      acked = seq;
      stream?.ack(seq);
    },
    frame: deps.frame,
  });

  const settler = createResizeSettler((cells) => {
    if (!stream || !state.holder) return;
    stream.resize(cells.cols, cells.rows);
    setState({ cols: cells.cols, rows: cells.rows });
    deps.emit("resize", cells);
  }, deps.timers);

  /** Both the answer and the start's end are in: the stream is live. */
  const goLive = () => {
    if (!answered || !replayed || !stream) return;
    if (state.phase === "attaching" || state.phase === "replaying") setPhase("live");
    if (readyTold) return;
    readyTold = true;
    const a = stream.attached;
    deps.emit("ready", { stream: a.stream, holder: state.holder, cols: state.cols, rows: state.rows, seq: a.seq });
  };

  const ended = (exitCode: number | undefined) => {
    setState({ exitCode: exitCode ?? null });
    setPhase("ended");
    deps.emit("exit", { code: exitCode ?? null });
  };

  /** The session's size is `cols × rows`: a viewer draws at it; the holder only notes it. */
  const sized = (cols: number, rows: number) => {
    settler.known({ cols, rows });
    if (!state.holder) deps.screen.resize(cols, rows);
    if (cols === state.cols && rows === state.rows) return;
    setState({ cols, rows });
    deps.emit("resize", { cols, rows });
  };

  /** This widget gained or lost the hold. Gaining it, its box sets the size. */
  const held = (holder: boolean, elsewhere: boolean) => {
    const changed = holder !== state.holder;
    setState({ holder, heldElsewhere: elsewhere });
    if (holder) claiming = false;
    // Nobody holds now: the seat that was ahead of this window's own (its old connection, after a reload) is gone.
    else if (claiming && !elsewhere) stream?.hold();
    if (!changed) return;
    deps.emit("holder", { holding: holder });
    if (holder && box) {
      deps.screen.resize(box.cols, box.rows);
      settler.update(box);
    } else if (!holder) {
      settler.dispose();
      deps.screen.resize(state.cols, state.rows);
    }
  };

  const lost = (why: TerminalLoss) => {
    stream = null;
    settler.dispose();
    waiting = why === "dropped";
    // Only a stream whose start was all received can resume: a cut snapshot is asked again.
    resumeFrom = waiting && replayed ? queue.end() : undefined;
    setPhase("detached");
  };

  const sinkFor = (mine: number): TerminalSink => ({
    data: (chunk) => {
      if (mine !== generation) return;
      if (chunk.snapshot === true && state.phase === "attaching") setPhase("replaying");
      queue.push(chunk);
    },
    replayed: () => {
      if (mine !== generation) return;
      queue.flush();
      replayed = true;
      goLive();
    },
    state: (note: TerminalStateNote) => {
      if (mine !== generation) return;
      if (note.holder !== undefined) held(note.holder, note.heldElsewhere ?? false);
      if (note.cols !== undefined && note.rows !== undefined) sized(note.cols, note.rows);
      if (note.state === "ended" && state.phase !== "ended") ended(note.exitCode);
    },
    lost: (why) => {
      if (mine !== generation) return;
      lost(why);
    },
  });

  /** Lets go of the current stream, if any. */
  const detach = () => {
    generation += 1;
    claiming = false;
    settler.dispose();
    stream?.detach();
    stream = null;
  };

  /** The box now holds `cells`: the holder's screen takes it at once, the core once it holds still. */
  const fit = (cells: Cells): void => {
    const first = !box;
    box = { ...cells };
    // An attach held back for lack of a size starts now.
    if (first && !stream && wanted && wanted.session !== "" && state.phase === "idle") void start(wanted, undefined);
    if (stream && !state.holder) return;
    deps.screen.resize(cells.cols, cells.rows);
    if (stream) settler.update(cells);
    else setState({ cols: cells.cols, rows: cells.rows });
  };

  /** Attaches to `want`: a resume from `from`, or a fresh start (the snapshot) without it. */
  const start = async (want: Wanted, from: number | undefined): Promise<void> => {
    detach();
    waiting = false;
    resumeFrom = undefined;
    if (want.session === "" || !box) {
      setPhase("idle");
      return;
    }
    const mine = generation;
    if (from === undefined) {
      // A new start counts offsets from 0; the snapshot begins with `ESC c`, so xterm needs no reset.
      queue.restart();
      acked = 0;
    }
    replayed = false;
    answered = false;
    readyTold = false;
    setState({ exitCode: null });
    setPhase("attaching");
    const asked = { ...box };
    const request = { session: want.session, cols: asked.cols, rows: asked.rows, mode: want.readOnly ? "view" as const : "hold" as const };
    try {
      const s = await deps.wire.attach(from === undefined ? request : { ...request, from }, sinkFor(mine));
      if (mine !== generation) {
        s.detach();
        return;
      }
      stream = s;
      answered = true;
      const a = s.attached;
      if (acked > 0) s.ack(acked);
      // A viewer draws the holder's size; the holder's box sets it.
      claiming = !want.readOnly && !a.holder;
      setState({ holder: a.holder, heldElsewhere: a.heldElsewhere, cols: a.cols, rows: a.rows });
      if (claiming && !a.heldElsewhere) s.hold();
      deps.screen.resize(a.cols, a.rows);
      deps.emit("holder", { holding: a.holder });
      if (a.holder) {
        settler.known({ cols: a.cols, rows: a.rows });
        if (box.cols !== a.cols || box.rows !== a.rows) fit(box);
      }
      goLive();
      if (a.state === "ended") ended(a.exitCode);
    } catch (err) {
      if (mine !== generation) return;
      const r = refusalOf(err);
      if (r.code === NO_SOCKET) {
        // The socket is down: wait for it rather than refuse; a cut start is asked whole again.
        waiting = true;
        resumeFrom = from;
        setPhase("detached");
        return;
      }
      setPhase("refused", r.message);
      deps.emit("error", { code: "refused", message: r.message });
    }
  };

  // eslint-disable-next-line solid/reactivity -- a handler: it reads the state when the socket is back
  const unready = deps.wire.onReady?.(() => {
    if (waiting && wanted) void start(wanted, resumeFrom);
  });

  return {
    state,
    /** Attaches to `session` at the box's size: `hold` unless `readOnly`. Resolves once answered or refused. */
    attach(session: string, readOnly: boolean): Promise<void> {
      wanted = { session, readOnly };
      return start(wanted, undefined);
    },
    fit,
    /** What the person typed or pasted, as bytes; dropped unless this widget holds a live session. */
    input(bytes: Uint8Array): void {
      if (!stream || !state.holder || state.phase !== "live" || bytes.length === 0) return;
      for (const piece of inputPieces(bytes)) stream.input(piece);
    },
    /** "Hold here": this widget takes the hold; `pty.state` then says so. */
    hold(): void {
      if (stream && !state.holder) stream.hold();
    },
    /** Lets go (hidden): no resume until `attach` again. */
    detach(): void {
      detach();
      waiting = false;
      setPhase("detached");
    },
    dispose(): void {
      detach();
      waiting = false;
      unready?.();
      queue.dispose();
    },
  };
}

export type TerminalSession = ReturnType<typeof createTerminalSession>;
