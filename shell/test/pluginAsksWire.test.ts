// The wire of a view's asks (api/pluginAsksWire.ts): `turn.ended` read from what the server pushes,
// anything else dropped.

import { describe, expect, it } from "vitest";
import { parseIncoming } from "../src/api/incomingWire";
import { turnEndedOf } from "../src/api/pluginAsksWire";

const ended = { workspace: "dev", conversation: "c_1", turn: "r_1", outcome: "completed" };

describe("turn.ended", () => {
  it("reads its workspace, conversation, turn and outcome", () => {
    expect(turnEndedOf(ended)).toEqual(ended);
    for (const outcome of ["closed", "stopped"]) expect(turnEndedOf({ ...ended, outcome })?.outcome).toBe(outcome);
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "turn.ended", params: ended }))).toEqual({ kind: "turn-ended", ended });
  });

  it("drops an outcome it does not know, a name missing, or more than it reads", () => {
    expect(turnEndedOf({ ...ended, outcome: "failed" })).toBeNull();
    expect(turnEndedOf({ ...ended, workspace: "" })).toBeNull();
    expect(turnEndedOf({ ...ended, conversation: 3 })).toBeNull();
    expect(turnEndedOf({ workspace: "dev", conversation: "c_1", outcome: "completed" })).toBeNull();
    expect(turnEndedOf(null)).toBeNull();
    expect(turnEndedOf({ ...ended, extra: true })).toEqual(ended);
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "turn.ended", params: { ...ended, outcome: 1 } }))).toBeNull();
  });
});
