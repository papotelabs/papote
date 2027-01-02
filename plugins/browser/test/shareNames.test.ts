// A tab shared with several conversations: the banner and the chip name each one with its level,
// Stop sharing says whom it stops, and Allow control says who gets it. In a narrow window the share
// chip gives way, so the address bar keeps its room.

import { describe, expect, it } from "vitest";
import { bannerOf, chipOf } from "../views/banner.ts";
import { words } from "../views/strings.ts";
import { backend, calls, field, lifecycle, menuItem, modelTab, person, rightClick, send, settled, share, shareWorld, shell, start, tabByLabel } from "./harness.ts";

lifecycle();

const w = words("en");
const names: Record<string, string> = { c_fixlayout: "Claude · Fix layout", c_other: "Codex · Tests", c_third: "Gemini · Docs" };
const nameOf = (id: string): string => names[id] ?? id;
const buttons = () => shell.all("ui-button").map((b) => shell.text(b));

describe("bannerOf and chipOf", () => {
  it("name the controller and the reader, each with its level", () => {
    const tab = modelTab({ shares: [share("read", { conversation: "c_other" }), share("control")] });
    const banner = bannerOf(tab, w, nameOf);
    expect(banner?.title).toBe("Claude · Fix layout can control this page");
    expect(banner?.text).toContain("Codex · Tests can also see it, read only.");
    expect(banner?.actions.map((a) => a.label)).toEqual(["Stop sharing with both conversations"]);
    expect(chipOf(tab, w, nameOf)?.text).toBe("Claude · Fix layout · control, Codex · Tests · read only");
  });

  it("name a lone reader in the chip, and say whom Stop sharing and Allow control are for", () => {
    const tab = modelTab({ shares: [share("read")] });
    expect(chipOf(tab, w, nameOf)?.text).toBe("Claude · Fix layout · read only");
    const banner = bannerOf(tab, w, nameOf);
    expect(banner?.actions).toEqual([
      { kind: "allow", conversation: "c_fixlayout", label: "Allow Claude · Fix layout to control" },
      { kind: "stop", label: "Stop sharing with Claude · Fix layout" },
    ]);
  });

  it("give each of several readers an Allow control of its own, and count those Stop sharing ends", () => {
    const tab = modelTab({ shares: [share("read"), share("read", { conversation: "c_other" }), share("read", { conversation: "c_third" })] });
    const banner = bannerOf(tab, w, nameOf);
    expect(banner?.text).toBe("Claude · Fix layout, Codex · Tests, Gemini · Docs see this page, read only. They cannot click or type.");
    expect(banner?.actions.map((a) => a.label)).toEqual([
      "Allow Claude · Fix layout to control",
      "Allow Codex · Tests to control",
      "Allow Gemini · Docs to control",
      "Stop sharing with all 3 conversations",
    ]);
  });
});

describe("a tab one conversation controls and another reads", () => {
  const both = () => shareWorld({ tabs: [person(1, { shares: [share("control"), share("read", { conversation: "c_other" })] }), person(2)] });

  it("names both in the banner and the chip, and Stop sharing ends both", async () => {
    await start(backend(both()));
    const banner = shell.one("ui-callout");
    expect(shell.text(banner)).toContain("Codex · Tests can also see it, read only.");
    expect(shell.one("ui-chip").props.label).toBe("Claude · Fix layout · control, Codex · Tests · read only");
    // The strip's mark is a count, so the title and the × keep their room; its name says every share.
    expect(tabByLabel("Page 1").props.mark).toEqual({ icon: "bot", text: "2", label: "Shared with 2 conversations: Claude · Fix layout, control; Codex · Tests, read only" });
    expect(buttons()).toEqual(["Stop sharing with both conversations"]);
    await send(shell.byText("ui-button", "Stop sharing with both conversations"), "press");
    expect(calls("page.unshare")).toEqual([{ tab: "t1" }]);
  });
});

describe("the tab's menu", () => {
  it("says Stop sharing ends every share when the tab has several, with the banner's words", async () => {
    await start(backend(shareWorld({ tabs: [person(1, { shares: [share("control"), share("read", { conversation: "c_other" })] }), person(2, { shares: [share("read")] })] })));
    await rightClick("t2");
    expect(menuItem("Stop sharing").props.label).toBe("Stop sharing");
    await rightClick("t1");
    expect(shell.all("ui-menu-item").map((i) => i.props.label)).not.toContain("Stop sharing");
    await send(menuItem("Stop sharing with both conversations"), "select");
    expect(calls("page.unshare")).toEqual([{ tab: "t1" }]);
  });
});

describe("a tab two conversations read", () => {
  it("gives control only to the reader whose Allow control is pressed", async () => {
    await start(backend(shareWorld({ tabs: [person(1, { shares: [share("read"), share("read", { conversation: "c_other", duration: "turn" })] })] })));
    expect(buttons()).toEqual(["Allow Claude · Fix layout to control", "Allow Codex · Tests to control", "Stop sharing with both conversations"]);
    await send(shell.byText("ui-button", "Allow Codex · Tests to control"), "press");
    expect(calls("page.share")).toEqual([{ tab: "t1", conversation: "c_other", level: "control", duration: "turn" }]);
  });
});

describe("a shared tab in a narrow window", () => {
  const compact = (size: "compact" | "regular") => {
    shell.post({ t: "init", api: 1, slot: "shell.tab", context: { tab: "browser", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size });
  };

  it("drops the share chip from the toolbar, keeps the address bar and the banner, and brings the chip back when wide again", async () => {
    await start(backend(shareWorld({ tabs: [person(1, { shares: [share("control")] })] })));
    expect(shell.one("ui-chip").props).toMatchObject({ label: "Claude · Fix layout · control", maxWidth: 16 });
    compact("compact");
    await settled();
    expect(shell.all("ui-chip")).toEqual([]);
    expect(field().props).toMatchObject({ grow: true, value: "http://localhost:5171/" });
    expect(shell.one("ui-callout").props.title).toBe("Claude · Fix layout can control this page");
    compact("regular");
    await settled();
    expect(shell.one("ui-chip").props.label).toBe("Claude · Fix layout · control");
  });
});
