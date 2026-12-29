// How the views word a failed call (views/errors.ts): the core's request name a forwarded refusal
// starts with is dropped, a known reason is said in the person's words, anything else as it came.

import { describe, expect, it } from "vitest";
import { CallError } from "@papote/plugin/view";
import { message, reasonOf, why } from "../views/errors.ts";
import { strings } from "../views/strings.ts";

const w = strings("en");

describe("errors", () => {
  it("drops the core's run.* request name in front of a reason, and only there", () => {
    expect(message(new CallError(-32000, "run.start: no-such-program-f1 was not found on your PATH"))).toBe("no-such-program-f1 was not found on your PATH");
    expect(message(new Error("run.stop: the run already ended"))).toBe("the run already ended");
    expect(message(new Error("the plugin stopped: run.start: x"))).toBe("the plugin stopped: run.start: x");
    expect(message(new Error("runner.json: line 3"))).toBe("runner.json: line 3");
    expect(message("run.forget: gone")).toBe("gone");
  });

  it("says a reason the tab knows in its words, else the message", () => {
    const refused = new CallError(-32000, "run.start: needs ok", { reason: "needs-ok" });
    expect(reasonOf(refused)).toBe("needs-ok");
    expect(why(refused, w)).toBe(w.t("reason.needsOk"));
    expect(why(new CallError(-32000, "run.start: busy", { reason: "other" }), w)).toBe("busy");
    expect(reasonOf(new Error("x"))).toBeNull();
  });
});
