import { describe, expect, it, vi } from "vitest";

const pushed = vi.hoisted(() => ({ calls: [] as unknown[][] }));
vi.mock("../src/state/toasts", () => ({ toasts: { pushView: (...args: unknown[]) => { pushed.calls.push(args); } } }));

const { reportFirstMessageFailure } = await import("../src/state/startFailure");

describe("reportFirstMessageFailure", () => {
  it("says the reason of the failure in a danger toast, without doubling its full stop", () => {
    reportFirstMessageFailure("c1", "No provider is set up.");
    const view = pushed.calls[0]?.[3] as { text: string; tone: string };
    expect(view.tone).toBe("danger");
    expect(view.text).toContain("not sent: No provider is set up. Your text");
  });
});
