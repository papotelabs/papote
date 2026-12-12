// Readers of an outcome off the wire (a primitive is not an object: answer "none", never throw),
// the link chip's href, and the forms linkText.ts must keep finding.

import type { CardOutcome } from "@bindings/CardOutcome";
import { describe, expect, it } from "vitest";
import { agentCallState, savedEnd } from "../src/state/agentCall";
import { confirmOutcomeOf, notifyPressed } from "../src/state/cardOutcomes";
import { splitLinks } from "../src/state/linkText";
import { refusedOutcomeOf } from "../src/state/refused";
import linkChipSource from "../src/ui/links/LinkChip.tsx?raw";

const PRIMITIVES = [0, 1, "x", "", true, false, 12n] as unknown as CardOutcome[];

describe("an outcome that is a primitive", () => {
  it("is none for every reader", () => {
    for (const p of PRIMITIVES) {
      expect(confirmOutcomeOf(p)).toBeNull();
      expect(notifyPressed(p)).toBe(false);
      expect(refusedOutcomeOf(p)).toBeNull();
      expect(savedEnd(p)).toBeNull();
      expect(agentCallState(p, undefined)).toBe("running");
    }
  });
});

describe("the link chip's href", () => {
  it("passes through statusLinkRoute, so a non-route is never an href", () => {
    expect(linkChipSource).toMatch(/href=\{statusLinkRoute\(props\.resolved\.route\) \?\? undefined\}/);
    expect(linkChipSource).not.toMatch(/href=\{props\.resolved\.route\}/);
  });
});

describe("the links linkText finds", () => {
  const links = (t: string) => splitLinks(t).filter((s) => s.t === "link");
  it("a wiki link with a label", () => {
    expect(links("see [[file:Page#Heading|the label]] now")).toEqual([{ t: "link", link: "file:Page#Heading", label: "the label" }]);
  });
  it("a Markdown link", () => {
    expect(links("[entry point](file:src/main.rs#16-17)")).toEqual([{ t: "link", link: "file:src/main.rs#16-17", label: "entry point" }]);
  });
  it("a link after a stray opening bracket", () => {
    expect(links("[a [b](file:x)")).toEqual([{ t: "link", link: "file:x", label: "b" }]);
    expect(links("[[ [[file:x]]")).toEqual([{ t: "link", link: "file:x", label: null }]);
  });
  it("stays linear on many open brackets", () => {
    const start = performance.now();
    splitLinks("[[a".repeat(50_000) + "[x](".repeat(50_000));
    expect(performance.now() - start).toBeLessThan(2000);
  });
});
