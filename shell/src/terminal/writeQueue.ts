// Output into xterm (wiki: Terminal widget, "Very long output" and "Flow control"): chunks are
// gathered and written once per animation frame, never per message, and each write is acked with
// the offset it reaches only once xterm has parsed it (its write callback), not on receipt.
// A snapshot chunk is not output: its `seq` is where live output continues, and it occupies no
// offsets, so it moves the end to its `seq` and no further.

import type { TerminalChunk } from "./wire";

export interface WriteQueueDeps {
  /** xterm's `write(data, callback)`. */
  write: (data: Uint8Array, parsed: () => void) => void;
  /** The offset parsed so far (exclusive). */
  ack: (seq: number) => void;
  /** Runs `fn` at the next frame; answers a cancel. */
  frame: (fn: () => void) => () => void;
}

/** Joins `chunks` into one array. */
export function joined(chunks: Uint8Array[]): Uint8Array {
  if (chunks.length === 1 && chunks[0]) return chunks[0];
  const out = new Uint8Array(chunks.reduce((n, c) => n + c.length, 0));
  let at = 0;
  for (const c of chunks) {
    out.set(c, at);
    at += c.length;
  }
  return out;
}

/** The offset a chunk brings the output to. */
export function chunkEnd(chunk: TerminalChunk): number {
  return chunk.snapshot === true ? chunk.seq : chunk.seq + chunk.data.length;
}

export function createWriteQueue(deps: WriteQueueDeps) {
  let held: Uint8Array[] = [];
  let end = 0;
  let cancel: (() => void) | null = null;
  let disposed = false;
  /** Bumped by `restart`: a write of the old output that xterm parses later acks nothing. */
  let epoch = 0;
  const flush = () => {
    cancel = null;
    if (disposed || held.length === 0) return;
    const data = joined(held);
    const reached = end;
    const mine = epoch;
    held = [];
    deps.write(data, () => { if (!disposed && mine === epoch) deps.ack(reached); });
  };
  return {
    push(chunk: TerminalChunk): void {
      if (disposed) return;
      held.push(chunk.data);
      end = Math.max(end, chunkEnd(chunk));
      cancel ??= deps.frame(flush);
    },
    /** Writes what is held now (the snapshot's end, before going live). */
    flush(): void {
      cancel?.();
      flush();
    },
    /** The offset of everything received so far: what a resume asks `from`. */
    end(): number {
      return end;
    },
    /** A new session or a fresh snapshot: offsets count from 0 again, and what is held is dropped. */
    restart(): void {
      cancel?.();
      cancel = null;
      held = [];
      end = 0;
      epoch += 1;
    },
    dispose(): void {
      disposed = true;
      cancel?.();
      held = [];
    },
  };
}
