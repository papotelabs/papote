// Edit… on a saved source: who has it, which badge is locked, what Save sends and where a
// refusal is shown (state/sourceEdit.ts).

import { describe, expect, it } from "vitest";
import {
  badgeLock,
  badgeProblem,
  canEdit,
  editOf,
  isNoChange,
  labelProblem,
  placeRefusal,
  elidedFingerprint,
} from "../src/state/sourceEdit";
import { source } from "./sourceFixtures";

const ROOT = "4f9a 33c1 d7e0 1b2c c21e";
const catalogue = source("papote", { kind: "papote-catalogue", builtIn: true, badge: "Papote", rootFingerprint: ROOT });

describe("sourceEdit", () => {
  it("offers Edit… on saved sources only, not on the catalogue or a derived row", () => {
    expect(canEdit(source("acme"))).toBe(true);
    expect(canEdit(source("mine", { kind: "local-folder" }))).toBe(true);
    expect(canEdit(catalogue)).toBe(false);
    expect(canEdit(source("cli", { derived: true }))).toBe(false);
  });

  it("locks a local folder's badge to local and a Papote root's to Papote", () => {
    const list = [catalogue];
    expect(badgeLock(source("mine", { kind: "local-folder" }), list)).toBe("local");
    expect(badgeLock(source("oct", { kind: "offline-export", rootFingerprint: ROOT }), list)).toBe("papote");
    expect(badgeLock(source("oct", { badge: "Papote", rootFingerprint: "aaaa bbbb" }), [])).toBe("papote");
    expect(badgeLock(source("acme", { rootFingerprint: "7c1e 0a42 a90d", badge: "Acme" }), list)).toBeNull();
    // A dev build's catalogue has no root: nothing matches a missing one.
    expect(badgeLock(source("opr"), [source("papote", { builtIn: true })])).toBeNull();
  });

  it("checks a name's and a badge's length, emptiness and control characters", () => {
    expect(labelProblem("Acme plugins", 60)).toBeNull();
    expect(labelProblem("   ", 60)).toBe("Give it a name.");
    expect(labelProblem("x".repeat(61), 60)).toBe("At most 60 characters.");
    expect(labelProblem(`  ${"x".repeat(60)}  `, 60)).toBeNull();
    expect(labelProblem("é".repeat(30), 30)).toBeNull();
    expect(labelProblem("a\tb", 60)).toBe("It cannot hold a control character.");
    expect(badgeProblem("")).toBeNull();
    expect(badgeProblem("x".repeat(31))).toBe("At most 30 characters.");
  });

  it("sends the trimmed fields that changed, an empty badge as none, never a locked one", () => {
    const acme = source("acme", { name: "Acme internal", badge: "Acme" });
    expect(editOf(acme, " Acme plugins ", "Acme Corp", null)).toEqual({ name: "Acme plugins", badge: "Acme Corp" });
    expect(editOf(acme, "Acme internal", " ", null)).toEqual({ badge: null });
    expect(isNoChange(editOf(acme, "Acme internal ", "Acme", null))).toBe(true);
    const oct = source("oct", { name: "October export", badge: "Papote" });
    expect(editOf(oct, "October", "", "papote")).toEqual({ name: "October" });
  });

  it("puts a refusal under its field, at the foot, or opens the confirmation", () => {
    const both = { name: "Papote Catalogue", badge: "Acme Corp" };
    expect(placeRefusal({ reason: "badge-needs-confirmation", badge: "Acme Corp" }, both, "x")).toEqual({ at: "confirm", badge: "Acme Corp" });
    const reserved = placeRefusal({ reason: "name-reserved", name: "Papote Catalogue" }, both, "x");
    expect(reserved.at).toBe("name");
    expect(reserved).toMatchObject({ text: expect.stringContaining("“Papote Catalogue” is reserved to Papote") as unknown });
    expect(placeRefusal({ reason: "name-reserved", name: "Local" }, { badge: "Local" }, "x").at).toBe("badge");
    expect(placeRefusal({ reason: "bad-name", message: "too long" }, { name: "n" }, "x")).toEqual({ at: "name", text: "too long" });
    expect(placeRefusal({ reason: "bad-name", message: "too long" }, both, "x").at).toBe("form");
    expect(placeRefusal({ reason: "badge-not-allowed", badge: "Mine" }, { badge: "Mine" }, "local only")).toEqual({ at: "badge", text: "local only" });
    expect(placeRefusal({ reason: "unknown-source", id: "acme" }, both, "gone")).toEqual({ at: "form", text: "gone" });
  });

  it("shortens a fingerprint to its first groups and its last", () => {
    expect(elidedFingerprint("7c1e 0a42 9f13 1111 a90d")).toBe("7c1e 0a42 … a90d");
    expect(elidedFingerprint("4f9a 33c1 d7e0 … c21e", 1)).toBe("4f9a … c21e");
    expect(elidedFingerprint("abcd ef01")).toBe("abcd ef01");
  });
});
