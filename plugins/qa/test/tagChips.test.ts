// The tag chips above the scenario list: which tags one line holds (views/tagChips.ts), and the chips
// the tab draws, with the "+N more" and "Show less" chips and the state they toggle.

import { describe, expect, it } from "vitest";
import { act, boot } from "./harness.ts";
import { signIn } from "./fixtures.ts";
import { tagChips } from "../views/tagChips.ts";

const many = Array.from({ length: 20 }, (_, i) => `tag-${String(i).padStart(2, "0")}`);
const none = new Set<string>();

describe("tagChips", () => {
  it("shows nothing for no tags", () => {
    expect(tagChips([], none, false)).toEqual({ shown: [], hidden: 0, toggle: null });
  });

  it("shows every tag, with no toggle, when they all fit one line", () => {
    expect(tagChips(["auth", "smoke", "billing"], none, false)).toEqual({ shown: ["auth", "smoke", "billing"], hidden: 0, toggle: null });
    expect(tagChips(["auth", "smoke"], none, true).toggle).toBeNull();
  });

  it("collapsed, shows the first tags that fit and counts the hidden ones", () => {
    const r = tagChips(many, none, false);
    expect(r.shown).toEqual(many.slice(0, r.shown.length));
    expect(r.shown.length).toBeGreaterThan(0);
    expect(r.shown.length).toBeLessThan(many.length);
    expect(r.hidden).toBe(many.length - r.shown.length);
    expect(r.toggle).toBe("more");
  });

  it("always shows a chosen tag, even one that would be hidden, in its place", () => {
    const r = tagChips(many, new Set(["tag-19", "tag-18"]), false);
    expect(r.shown).toContain("tag-19");
    expect(r.shown).toContain("tag-18");
    expect(r.shown).toEqual(many.filter((t) => r.shown.includes(t)));
    expect(r.hidden).toBe(many.length - r.shown.length);
  });

  it("shows every chosen tag even when they alone overflow the line", () => {
    const r = tagChips(many, new Set(many), false);
    expect(r.shown).toEqual(many);
    expect(r.hidden).toBe(0);
  });

  it("expanded, shows every tag and a Show less toggle", () => {
    expect(tagChips(many, none, true)).toEqual({ shown: many, hidden: 0, toggle: "less" });
  });
});

describe("the tag chips of the tab", () => {
  const rig = () => boot({ scenarios: [{ ...signIn, tags: many }] });
  // The ignore dialog's reason chips are in the tree too: they are not tags.
  const reasons = new Set(["Works as intended", "Spec is out of date", "Won't fix", "Duplicate"]);
  const tagLabels = (shell: Awaited<ReturnType<typeof rig>>["shell"]) => shell.all("ui-chip").map((c) => String(c.props.label)).filter((l) => !reasons.has(l));

  it("draws one line of chips and a +N more chip, then every tag and Show less, then one line again", async () => {
    const { shell } = await rig();
    const collapsed = tagLabels(shell);
    const more = collapsed.find((l) => l.startsWith("+"));
    expect(more).toMatch(/^\+\d+ more$/);
    expect(collapsed.length).toBeLessThan(many.length);
    expect(Number(/\d+/.exec(more!)![0]) + collapsed.length - 1).toBe(many.length);
    await act(shell, shell.one("ui-chip", { label: more! }));
    expect(tagLabels(shell)).toEqual([...many, "Show less"]);
    await act(shell, shell.one("ui-chip", { label: "Show less" }));
    expect(tagLabels(shell)).toEqual(collapsed);
  });

  it("keeps a chosen tag visible and stays expanded when a tag is toggled", async () => {
    const { shell } = await rig();
    const more = tagLabels(shell).find((l) => l.startsWith("+"))!;
    await act(shell, shell.one("ui-chip", { label: more }));
    await act(shell, shell.one("ui-chip", { label: "tag-19" }));
    expect(shell.one("ui-chip", { label: "tag-19" }).props.selected).toBe(true);
    expect(tagLabels(shell)).toContain("Show less");
    await act(shell, shell.one("ui-chip", { label: "Show less" }));
    expect(tagLabels(shell)).toContain("tag-19");
  });

  it("draws no more or less chip when the tags fit", async () => {
    const { shell } = await boot();
    expect(tagLabels(shell)).toEqual(["auth", "billing", "smoke"]);
  });
});
