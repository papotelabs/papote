// A window that asked to hold, and was seated as a viewer because the server still counted its
// own old connection's seat as holder (a reload), takes the hold as soon as that seat is gone.

import { describe, expect, it } from "vitest";
import { createTerminalSession, type TermScreen } from "../src/terminal/session";
import type { TerminalAttached, TerminalSink, TerminalStream, TerminalWire } from "../src/terminal/wire";

function scriptedWire(first: Partial<TerminalAttached>) {
  const log = { holds: 0, inputs: 0, modes: [] as string[] };
  let sink: TerminalSink | null = null;
  const wire: TerminalWire = {
    attach(request, s) {
      sink = s;
      log.modes.push(request.mode);
      const stream: TerminalStream = {
        attached: { stream: "s1", holder: false, heldElsewhere: true, seq: 0, state: "running", cols: 80, rows: 24, ...first },
        input() { log.inputs += 1; },
        resize() { /* not under test */ },
        ack() { /* not under test */ },
        hold() { log.holds += 1; },
        detach() { /* not under test */ },
      };
      queueMicrotask(() => { s.replayed(); });
      return Promise.resolve(stream);
    },
  };
  return { wire, log, sink: () => { if (!sink) throw new Error("not attached"); return sink; } };
}

const screen: TermScreen = { write: (_d, parsed) => { parsed(); }, resize: () => undefined };

async function attached(first: Partial<TerminalAttached>, readOnly = false) {
  const s = scriptedWire(first);
  const session = createTerminalSession({ wire: s.wire, screen, emit: () => undefined, frame: (fn) => { fn(); return () => undefined; } });
  session.fit({ cols: 80, rows: 24 });
  await session.attach("t_1", readOnly);
  await Promise.resolve();
  return { ...s, session };
}

describe("a window that asked to hold, seated behind its own old connection", () => {
  it("shows the banner while another seat holds, then takes the hold once nobody does", async () => {
    const { session, log, sink } = await attached({});
    expect(log.modes).toEqual(["hold"]);
    expect(session.state).toMatchObject({ holder: false, heldElsewhere: true });
    expect(log.holds).toBe(0);

    // The old connection closed: the server tells that nobody holds.
    sink().state({ state: "running", holder: false, heldElsewhere: false });
    expect(log.holds).toBe(1);

    // The server answers the hold: this window holds, no banner, keys go through.
    sink().state({ state: "running", holder: true, heldElsewhere: false });
    expect(session.state).toMatchObject({ holder: true, heldElsewhere: false });
    session.input(new TextEncoder().encode("a"));
    expect(log.inputs).toBe(1);
  });

  it("keeps the banner while a live window holds, and claims nothing", async () => {
    const { session, log, sink } = await attached({});
    sink().state({ state: "running", holder: false, heldElsewhere: true });
    expect(log.holds).toBe(0);
    expect(session.state.heldElsewhere).toBe(true);
  });

  it("does not take the hold again after another window took it from this one", async () => {
    const { log, sink } = await attached({ holder: true, heldElsewhere: false });
    sink().state({ state: "running", holder: false, heldElsewhere: true });
    sink().state({ state: "running", holder: false, heldElsewhere: false });
    expect(log.holds).toBe(0);
  });

  it("a read-only window never claims", async () => {
    const { log, sink } = await attached({ heldElsewhere: false }, true);
    sink().state({ state: "running", holder: false, heldElsewhere: false });
    expect(log.holds).toBe(0);
  });
});
