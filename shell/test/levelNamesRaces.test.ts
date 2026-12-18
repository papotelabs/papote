// The names kept per workspace (state/levels.ts) hold against a late read, a save while the first
// read is on its way, and a failed read.

import { describe, expect, it, vi } from "vitest";

interface Pending {
  resolve: (v: { levels: { id: string; name: string; description: string }[] }) => void;
  reject: (e: Error) => void;
}
const fake = vi.hoisted(() => ({ pending: [] as unknown[] }));

vi.mock("../src/state/client", () => ({
  connection: {
    request: () => new Promise((resolve, reject) => { fake.pending.push({ resolve, reject }); }),
    onReady: () => () => undefined,
  },
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

import { levelNameIn, levelSaved, loadLevelNames } from "../src/state/levels";

const answer = (name: string) => ({ levels: [{ id: "mine", name, description: "" }] });
const next = (): Pending => fake.pending.shift() as Pending;

describe("level names races", () => {
  it("a save while the first read is pending does not throw, and the old read does not overwrite it", async () => {
    const first = loadLevelNames("a");
    const entry = { id: "mine", name: "B", description: "" } as Parameters<typeof levelSaved>[1];
    expect(() => { levelSaved("a", entry); }).not.toThrow();
    next().resolve(answer("A"));
    await first;
    expect(levelNameIn("a", "mine")).not.toBe("A");
    next().resolve(answer("B"));
    await Promise.resolve();
    await Promise.resolve();
    expect(levelNameIn("a", "mine")).toBe("B");
  });

  it("a failed read is asked again by the next list", async () => {
    const first = loadLevelNames("b");
    next().reject(new Error("down"));
    await first;
    const again = loadLevelNames("b");
    next().resolve(answer("C"));
    await again;
    expect(levelNameIn("b", "mine")).toBe("C");
  });
});
