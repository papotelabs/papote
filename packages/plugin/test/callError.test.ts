// A failed `call` rejects with a CallError carrying the handler's own error `data` (wiki: Remote
// rendering, "Calls"), so a view can act on why: `{ reason: "needs-approval" }`.

import { describe, expect, it } from "vitest";
import type { ShellMessage } from "../src/protocol";
import { CallError, createView } from "../src/view/view";
import { fakePort } from "./fakePort";

describe("CallError.data", () => {
  it("is the handler's data when the shell passed an object", async () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const call = v.call("start", { script: "lint" });
    shell({ t: "result", id: 1, ok: false, error: { code: 1, message: "Needs your OK", data: { reason: "needs-approval" } } });
    const error: unknown = await call.catch((e: unknown) => e);
    expect(error).toBeInstanceOf(CallError);
    expect(error).toMatchObject({ code: 1, message: "Needs your OK", data: { reason: "needs-approval" } });
  });

  it("is absent when there was none, or something else came", async () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const none = v.call("start", { script: "dev" });
    const text = v.call("start", { script: "api" });
    shell({ t: "result", id: 1, ok: false, error: { code: 1, message: "x" } });
    // An older or broken shell may send anything: it is not passed on.
    shell({ t: "result", id: 2, ok: false, error: { code: 1, message: "x", data: "needs-approval" } } as unknown as ShellMessage);
    const a: unknown = await none.catch((e: unknown) => e);
    const b: unknown = await text.catch((e: unknown) => e);
    expect((a as CallError).data).toBeUndefined();
    expect((b as CallError).data).toBeUndefined();
  });
});
