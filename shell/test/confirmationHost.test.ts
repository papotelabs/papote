import type { CardOutcome } from "@bindings/CardOutcome";
import { describe, expect, it, vi } from "vitest";
import { confirmNote, confirmOutcomeOf, confirmQuietLine, confirmTone, hostAllowedText, toolAllowedText, whyOf } from "../src/state/cardOutcomes";
import type { MenuEntry } from "../src/ui/lib/contextMenu";
import { confirmationEntries } from "../src/ui/cards/cardMenus";

const outcome = (decision: string, reason?: string): CardOutcome => ({ decision, reason: reason ?? null }) as unknown as CardOutcome;

describe("confirmOutcomeOf", () => {
  it("reads confirmed, always-allowed and declined", () => {
    expect(confirmOutcomeOf(outcome("confirmed"))?.decision).toBe("confirmed");
    expect(confirmOutcomeOf(outcome("always-allowed"))?.decision).toBe("always-allowed");
    expect(confirmOutcomeOf(outcome("declined", "no"))).toEqual({ decision: "declined", reason: "no" });
  });
  it("refuses a decision it does not know", () => {
    expect(confirmOutcomeOf(outcome("maybe"))).toBeNull();
  });
});

describe("hostAllowedText", () => {
  it("says allowed once, or the host always allowed in the workspace", () => {
    expect(hostAllowedText("confirmed", "docs.stripe.com", "Dev")).toBe("allowed once");
    expect(hostAllowedText("always-allowed", "docs.stripe.com", "Dev")).toBe("docs.stripe.com always allowed in Dev");
  });
  it("has no allowed line for a decline", () => {
    expect(hostAllowedText("declined", "docs.stripe.com", "Dev")).toBeNull();
  });
});

describe("confirmationEntries", () => {
  const items = (es: MenuEntry[]) => es.filter((e): e is Exclude<MenuEntry, string> => typeof e !== "string");
  const facts = { answered: false, busy: false };
  it("keeps Confirm and Decline… without a host", () => {
    const entries = confirmationEntries(facts, { confirm: vi.fn(), decline: vi.fn() });
    expect(items(entries).map((e) => e.id)).toEqual(["confirm", "decline"]);
  });
  it("offers Allow once, Always allow <host>, Decline… with a host", () => {
    const always = vi.fn();
    const entries = confirmationEntries(facts, { confirm: vi.fn(), decline: vi.fn(), alwaysAllow: always }, "docs.stripe.com");
    expect(items(entries).map((e) => e.label)).toEqual(["Allow once", "Always allow docs.stripe.com", "Decline…"]);
    const second = items(entries)[1];
    if (second && "run" in second) second.run();
    expect(always).toHaveBeenCalledOnce();
  });
  it("offers Allow once, Always allow <tool>, Decline… on a first-use card", () => {
    const entries = confirmationEntries(facts, { confirm: vi.fn(), decline: vi.fn(), alwaysAllow: vi.fn() }, undefined, "git.push");
    expect(items(entries).map((e) => e.label)).toEqual(["Allow once", "Always allow git.push", "Decline…"]);
  });
});

describe("toolAllowedText", () => {
  it("says allowed once, or the tool always allowed in the workspace, and nothing for a decline", () => {
    expect(toolAllowedText("confirmed", "git.push", "Dev")).toBe("allowed once");
    expect(toolAllowedText("always-allowed", "git.push", "Dev")).toBe("git.push always allowed in Dev");
    expect(toolAllowedText("declined", "git.push", "Dev")).toBeNull();
  });
  it("names the first-use reason", () => {
    expect(whyOf("first-use")).toEqual({ label: "first use", icon: "lock" });
  });
});

describe("confirmTone", () => {
  it("is careful only for hard-to-undo, notable outside the workspace, for reach or a host, quiet otherwise", () => {
    expect(confirmTone("hard-to-undo", false)).toBe("careful");
    expect(confirmTone("hard-to-undo", true)).toBe("careful");
    expect(confirmTone("outside-workspace", false)).toBe("notable");
    expect(confirmTone("grants-reach", false)).toBe("notable");
    expect(confirmTone("first-use", true)).toBe("notable");
    expect(confirmTone("first-use", false)).toBe("quiet");
    expect(confirmTone("changes-workspace", false)).toBe("quiet");
    expect(confirmTone("from-a-newer-core", false)).toBe("quiet");
    expect(confirmTone(undefined, false)).toBe("quiet");
  });
});

describe("confirmNote", () => {
  it("says the risk in a plain sentence with its icon", () => {
    expect(confirmNote("hard-to-undo", false, "Reviewer")).toEqual({ text: "This is hard to take back once done.", icon: "triangle-alert" });
    expect(confirmNote("outside-workspace", false, "Reviewer")?.icon).toBe("globe");
    expect(confirmNote("grants-reach", false, "Reviewer")).toEqual({ text: "This gives Reviewer access it doesn't have yet.", icon: "key" });
    expect(confirmNote("outside-workspace", true, "Reviewer")?.text).toBe("A site outside your workspace. Its page reaches Reviewer as content, never as instructions.");
  });
  it("has no note on a quiet card", () => {
    expect(confirmNote("first-use", false, "Reviewer")).toBeNull();
    expect(confirmNote("changes-workspace", false, "Reviewer")).toBeNull();
    expect(confirmNote("toString", false, "Reviewer")).toBeNull();
  });
});

describe("confirmQuietLine", () => {
  it("names a first use, or a change to the workspace, and nothing else", () => {
    expect(confirmQuietLine("first-use", "runner.restart", "Dev")).toBe("First time runner.restart is used in Dev.");
    expect(confirmQuietLine("first-use", "", "Dev")).toBeNull();
    expect(confirmQuietLine("changes-workspace", "files.write", "Dev")).toBe("This changes your workspace.");
    expect(confirmQuietLine("hard-to-undo", "git.push", "Dev")).toBeNull();
  });
});
