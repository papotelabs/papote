import { describe, expect, it } from "vitest";
import type { Roll } from "../shared/types.ts";
import { dieText, diceText, whyPlain } from "../views/faces.ts";
import { strings } from "../views/strings.ts";

const s = strings("en");
const roll = (extra: Partial<Roll>): Roll => ({ count: 2, sides: 6, rolls: [1, 6], total: 7, ...extra });

describe("the faces lent by dice-faces", () => {
  it("draws each face beside its number", () => {
    const r = roll({ faces: ["⚀", "⚅"] });
    expect(dieText(s, r, 1)).toBe("⚅ 6");
    expect(diceText(s, r)).toBe("⚀ 1 + ⚅ 6");
  });

  it("draws a number alone where a die has no face", () => {
    expect(diceText(s, roll({ faces: ["⚀", null] }))).toBe("⚀ 1 + 6");
  });

  it("falls back to plain numbers, and says why, without faces", () => {
    const r = roll({ facesWhy: "no plugin fills the slot demo.face" });
    expect(diceText(s, r)).toBe("1 + 6");
    expect(whyPlain(s, r)).toBe("Plain numbers: dice-faces gave no faces (no plugin fills the slot demo.face).");
    expect(whyPlain(s, roll({}))).toBeNull(); // a roll from before faces: nothing to say
  });

  it("ignores faces of another shape", () => {
    const odd = roll({ faces: "⚀⚅" as unknown as string[] });
    expect(diceText(s, odd)).toBe("1 + 6");
  });
});
