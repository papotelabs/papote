// The look an id picks (ui/brand/avatarFace.ts): FNV-1a 32-bit of the id's UTF-8 bytes, figure = h mod 8,
// colouring = ⌊h / 8⌋ mod 5 (an initial's tile takes the colouring alone); the letter it shows.

import { describe, expect, it } from "vitest";
import { AGENT_ICON, AVATAR_COLOURINGS, AVATAR_FIGURE_CHOICES, AVATAR_FIGURES, ROLE_ICONS, agentIconOf, colouringOf, faceOf, fnv1a32, initialOf, workspaceFace } from "../src/ui/brand/avatarFace";
import { iconFor } from "../src/ui/lib/Icon";
import { AVATAR_PAINT } from "../src/ui/brand/avatarLook";
import { FIGURES } from "../src/ui/brand/tangramFigures";

describe("fnv1a32", () => {
  it("matches the reference vectors", () => {
    expect(fnv1a32("")).toBe(0x811c9dc5);
    expect(fnv1a32("a")).toBe(0xe40c292c);
    expect(fnv1a32("foobar")).toBe(0xbf9cf968);
  });

  it("hashes the UTF-8 bytes, not the UTF-16 code units", () => {
    // "é" is the two bytes C3 A9: the same as hashing them one after the other.
    let h = 0x811c9dc5;
    for (const b of [0xc3, 0xa9]) h = Math.imul(h ^ b, 0x01000193);
    expect(fnv1a32("é")).toBe(h >>> 0);
  });

  it("is always an unsigned 32-bit integer", () => {
    for (const id of ["diet-planner", "home-budget", "papote-dev", "x".repeat(500), "日本語"]) {
      const h = fnv1a32(id);
      expect(Number.isInteger(h)).toBe(true);
      expect(h).toBeGreaterThanOrEqual(0);
      expect(h).toBeLessThan(2 ** 32);
    }
  });
});

describe("faceOf", () => {
  it("takes the figure from h mod 8 and the colouring from ⌊h / 8⌋ mod 5", () => {
    // fnv1a32("a") = 0xe40c292c = 3826002220: mod 8 = 4 (heart); ⌊/8⌋ = 478250277, mod 5 = 2 (sage).
    expect(faceOf("a")).toEqual({ figure: "heart", colouring: "sage" });
    // fnv1a32("foobar") = 0xbf9cf968 = 3214735720: mod 8 = 0 (cat); ⌊/8⌋ = 401841965, mod 5 = 0 (fig).
    expect(faceOf("foobar")).toEqual({ figure: "cat", colouring: "fig" });
  });

  it("is deterministic", () => {
    expect(faceOf("diet-planner")).toEqual(faceOf("diet-planner"));
  });

  it("only picks the eight figures and the five colourings, never Papote's", () => {
    const seen = new Set<string>();
    for (let i = 0; i < 2000; i++) {
      const f = faceOf(`ws-${i}`);
      expect(AVATAR_FIGURES).toContain(f.figure);
      expect(AVATAR_COLOURINGS).toContain(f.colouring);
      seen.add(`${f.figure}/${f.colouring}`);
    }
    // All 40 faces turn up over many ids.
    expect(seen.size).toBe(40);
  });

  it("names figures the drawing has", () => {
    for (const f of AVATAR_FIGURE_CHOICES) expect(FIGURES[f]).toBeDefined();
  });
});

describe("colouringOf", () => {
  it("is the face's colouring, so a workspace keeps the colours it had", () => {
    for (const id of ["assistant", "cook", "plugin-dev.writer", "diet-planner"]) expect(colouringOf(id)).toBe(faceOf(id).colouring);
    expect(workspaceFace("diet-planner")).toEqual(faceOf("diet-planner"));
  });
});

describe("avatar look", () => {
  it("edges only the papote figure tile, in --border-strong", () => {
    for (const c of Object.keys(AVATAR_PAINT) as (keyof typeof AVATAR_PAINT)[]) {
      expect(AVATAR_PAINT[c].includes("--border-strong")).toBe(c === "papote");
    }
  });
});

describe("agentIconOf (a ui-avatar bubble's icon)", () => {
  it("gives a name its role's icon, whatever plugin lends it", () => {
    expect(agentIconOf("rust.writer")).toBe("pencil");
    expect(agentIconOf("typescript.writer")).toBe("pencil");
    expect(agentIconOf("typescript.tester")).toBe("flask-conical");
    expect(agentIconOf("rust.reviewer")).toBe("eye");
    expect(agentIconOf("rust.debugger")).toBe("bug");
    expect(agentIconOf("mockups.designer")).toBe("palette");
    expect(agentIconOf("security.investigator")).toBe("shield");
    expect(agentIconOf("docker.engineer")).toBe("hard-hat");
    expect(agentIconOf("writer")).toBe("pencil");
  });
  it("gives a bot to an unknown role, whatever the name", () => {
    expect(agentIconOf("cook")).toBe("bot");
    expect(agentIconOf("plugin-dev.cook")).toBe("bot");
    expect(agentIconOf("toString")).toBe("bot");
  });
  it("reads the last dotted part only, as it did: a hyphen is not a role's edge there", () => {
    expect(agentIconOf("ts-engineer")).toBe("bot");
    expect(agentIconOf("plugin-writer")).toBe("bot");
  });
  it("names only icons the shell draws", () => {
    for (const name of [...Object.values(ROLE_ICONS), AGENT_ICON]) expect(iconFor(name)).not.toBe(iconFor("no-such-icon"));
  });
});

describe("initialOf", () => {
  it("takes the first letter of the last dotted part, upper-cased", () => {
    expect(initialOf("cook")).toBe("C");
    expect(initialOf("plugin-dev.writer")).toBe("W");
    expect(initialOf("diet-planner")).toBe("D");
    expect(initialOf("élise")).toBe("É");
    expect(initialOf("2-flat")).toBe("2");
  });

  it("skips what is not a letter or a digit, and falls back to the whole name, then to ?", () => {
    expect(initialOf("_draft")).toBe("D");
    expect(initialOf("shop.")).toBe("S");
    expect(initialOf("--")).toBe("?");
  });
});
