// The calls that just failed in a view (view/recentFailures.ts): what a failure toast told without a
// cause carries.

import { describe, expect, it } from "vitest";
import { CallError } from "../src/view/viewTypes";
import { createRecentFailures, QUOTED_FAILURE_MS, RECENT_FAILURE_MS, RECENT_FAILURES_MAX } from "../src/view/recentFailures";

function clock() {
  let t = 0;
  return { now: () => t, pass: (ms: number) => { t += ms; } };
}

describe("createRecentFailures", () => {
  it("keeps the newest few; a quoted one is found among them, newest first", () => {
    const c = clock();
    const f = createRecentFailures(c.now);
    for (let i = 0; i < RECENT_FAILURES_MAX + 1; i++) f.note(new CallError(-32000, `failure number ${i}`));
    c.pass(RECENT_FAILURE_MS + 1);
    expect(f.causeFor("Could not: failure number 0")).toBeUndefined();
    expect(f.causeFor("Could not: failure number 1")).toBe("failure number 1");
    c.pass(QUOTED_FAILURE_MS);
    expect(f.causeFor("Could not: failure number 1")).toBeUndefined();
  });

  it("a short message is only taken while it is the latest, within a second", () => {
    const c = clock();
    const f = createRecentFailures(c.now);
    f.note(new Error("exit 2"));
    expect(f.causeFor("The scan failed")).toBe("exit 2");
    c.pass(RECENT_FAILURE_MS + 1);
    expect(f.causeFor("The scan failed: exit 2")).toBeUndefined();
  });

  it("keeps nothing for a decline, a cancel, a closed view or a message-less error", () => {
    const f = createRecentFailures(() => 0);
    f.note(new CallError("declined", "Declined."));
    f.note(new CallError("cancelled", "Cancelled."));
    f.note(new CallError("disposed", "The view was closed."));
    f.note({ message: "   " });
    f.note(42);
    expect(f.causeFor("Anything")).toBeUndefined();
    f.note({ code: -32000, message: " plain object " });
    expect(f.causeFor("Anything")).toBe("plain object");
    f.note("a string thrown");
    expect(f.causeFor("Anything")).toBe("a string thrown");
  });

  it("reads the time from the clock by default", () => {
    const f = createRecentFailures();
    f.note(new Error("exit 2"));
    expect(f.causeFor("The scan failed")).toBe("exit 2");
  });
});
