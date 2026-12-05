// The "dice" card's view (cards/dice.ts) against a stand-in shell: the roll it draws from the card's
// data, the faces and why they are missing, a card it cannot read, and the new words on a locale change.

import { describe, expect, it, vi } from "vitest";
import { FakeShell } from "./fakeShell.ts";

const SLOT = "shell.card";

async function start(data: unknown): Promise<FakeShell> {
  const shell = new FakeShell();
  shell.install();
  vi.resetModules();
  await import("../cards/dice.ts");
  shell.init(SLOT, { id: "c_1", kind: "dice", data });
  await shell.settle();
  expect(shell.refused).toEqual([]);
  return shell;
}

describe("the dice card", () => {
  it("draws the dice, each die and the total", async () => {
    const shell = await start({ count: 2, sides: 6, rolls: [4, 5], total: 9 });
    expect(shell.text()).toContain("2d6");
    expect(shell.text()).toContain("4 5");
    expect(shell.text()).toContain("Total 9");
    expect(shell.all("ui-badge")).toHaveLength(3);
  });

  it("draws the faces dice-faces lent, and says why they are missing", async () => {
    const withFaces = await start({ count: 1, sides: 6, rolls: [3], total: 3, faces: ["⚂"] });
    expect(withFaces.text()).toContain("⚂ 3");
    const without = await start({ count: 1, sides: 6, rolls: [3], total: 3, facesWhy: "not installed" });
    expect(without.text()).toContain("Plain numbers: dice-faces gave no faces (not installed).");
  });

  it("says so when the card's data is not a roll", async () => {
    const shell = await start({ count: 2 });
    expect(shell.text()).toBe("This roll cannot be shown.");
  });

  it("is drawn again when the locale changes", async () => {
    const shell = await start({ count: 1, sides: 6, rolls: [3], total: 3 });
    shell.post({ t: "init", api: 1, slot: SLOT, context: { id: "c_1", kind: "dice", data: {} }, theme: { mode: "light", tokens: {} }, locale: "fr", size: "regular" });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.text()).toContain("Total 3");
    expect(shell.all("ui-stack")).toHaveLength(1);
  });
});
