// "Copy output" (ui/dock/menuCopies.ts): reads at most MAX_COPY_LINES, and stops at a page that
// does not move on, so a server whose `next` never ends cannot keep it reading.

import { beforeEach, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted(() => ({
  request: vi.fn<(method: string, params: { from: number; to: number }) => Promise<unknown>>(),
}));

vi.mock("../src/state/client", () => ({
  connection: { request: fakes.request },
  messageOf: (error: unknown) => (error instanceof Error ? error.message : String(error)),
}));
vi.mock("../src/state/toasts", () => ({ toasts: { pushView: () => undefined } }));

const { MAX_COPY_LINES, readOutput } = await import("../src/ui/dock/menuCopies");

beforeEach(() => { fakes.request.mockReset(); });

describe("reading a command's output to copy it", () => {
  it("stops at MAX_COPY_LINES and says how many lines there are", async () => {
    const total = MAX_COPY_LINES * 3;
    fakes.request.mockImplementation((_m, p) => Promise.resolve({ from: p.from, to: p.to, totalLines: total, text: "x" }));
    const read = await readOutput("c1", "o1");
    expect(read.lines).toBe(MAX_COPY_LINES);
    expect(read.total).toBe(total);
    expect(fakes.request.mock.calls.length).toBeLessThanOrEqual(10);
  });

  it("stops at a page that does not move on", async () => {
    // A server that always answers the first page, and always says there is more.
    fakes.request.mockResolvedValue({ from: 1, to: 10, totalLines: 1_000_000, text: "x" });
    const read = await readOutput("c1", "o1");
    expect(fakes.request.mock.calls.length).toBeLessThanOrEqual(2);
    expect(read.lines).toBeLessThanOrEqual(MAX_COPY_LINES);
  });
});
