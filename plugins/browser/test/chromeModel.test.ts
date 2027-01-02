// What the window's strip and toolbar show (views/chromeModel.ts), as data: each tab's props in the
// strip, the toolbar's three buttons and the address bar's site mark.

import { describe, expect, it } from "vitest";
import { navButtons, siteMark, stripTabs } from "../views/chromeModel.ts";
import { words } from "../views/strings.ts";
import type { Share } from "../views/tabsModel.ts";
import { modelTab as tab } from "./harness.ts";

const w = words("en");
const name = (c: string) => `@${c}`;
const share = (conversation: string, level: Share["level"]): Share => ({ conversation, level, site: "", duration: "turn" });
const one = (t = tab(), current?: string) => stripTabs([t], current, w, name)[0];

describe("stripTabs", () => {
  it("is empty for no tab", () => {
    expect(stripTabs([], undefined, w, name)).toEqual([]);
  });

  it("gives the person's tab a globe, closable, no mark, current only when named", () => {
    expect(one(tab(), "t1")).toEqual({ key: "t1", label: "localhost:5173", icon: "globe", closable: true, current: true });
    expect(one(tab(), "t2")?.current).toBe(false);
    expect(one(tab(), undefined)?.current).toBe(false);
  });

  it("shows a spinner in place of the icon of a loading tab, an agent's page included", () => {
    expect(one(tab({ loading: true }))?.icon).toBe("loader-circle");
    expect(one(tab({ id: "c_a", agent: "c_a", loading: true }))?.icon).toBe("loader-circle");
  });

  it("gives an agent's page a robot icon and a badge naming the agent, whatever it is shared with", () => {
    const agent = one(tab({ id: "c_a", page: { conversation: "c_a" }, agent: "c_a", shares: [share("c_r", "read")] }));
    expect(agent?.icon).toBe("bot");
    expect(agent?.mark).toEqual({ icon: "bot", text: "@c_a", label: "Opened by an agent: @c_a" });
  });

  // The strip's tab keeps its width and only its title gives way: a name in the mark would cut the title ("Ex…"). The mark's name says who.
  it("marks a tab shared read only with an eye alone, its name naming the reader", () => {
    expect(one(tab({ shares: [share("c_r", "read")] }))?.mark).toEqual({ icon: "eye", label: "Shared with @c_r, read only" });
  });

  it("marks a tab under control with a robot alone, its name naming the controller", () => {
    expect(one(tab({ shares: [share("c_c", "control")] }))?.mark).toEqual({ icon: "bot", label: "@c_c can control this tab" });
  });

  it("marks a tab shared with several by their count, a robot when one controls it, and names each with its level", () => {
    const mark = one(tab({ shares: [share("c_r", "read"), share("c_c", "control")] }))?.mark;
    expect(mark).toEqual({ icon: "bot", text: "2", label: "Shared with 2 conversations: @c_r, read only; @c_c, control" });
  });

  it("names every reader of a tab several read, in the list's order", () => {
    const mark = one(tab({ shares: [share("c_a", "read"), share("c_b", "read"), share("c_c", "read")] }))?.mark;
    expect(mark).toEqual({ icon: "eye", text: "3", label: "Shared with 3 conversations: @c_a, read only; @c_b, read only; @c_c, read only" });
  });

  it("titles a tab by its trimmed title, else its host, else New tab or An agent's page", () => {
    const labels = stripTabs([
      tab({ title: "  Docs  " }),
      tab({ id: "t2", url: "https://docs.rs/serde" }),
      tab({ id: "t3", url: "" }),
      tab({ id: "t4", url: "about:blank", title: "   " }),
      tab({ id: "c_a", agent: "c_a", url: "" }),
      tab({ id: "t5", url: "not a url" }),
      tab({ id: "t6", title: "日本語 · ページ" }),
    ], undefined, w, name).map((t) => t.label);
    expect(labels).toEqual(["Docs", "docs.rs", "New tab", "New tab", "An agent's page", "not a url", "日本語 · ページ"]);
  });

  it("keeps the list's order and one entry per tab, many included", () => {
    const many = Array.from({ length: 50 }, (_, i) => tab({ id: `t${i}` }));
    const out = stripTabs(many, "t49", w, name);
    expect(out.map((t) => t.key)).toEqual(many.map((t) => t.id));
    expect(out.filter((t) => t.current).map((t) => t.key)).toEqual(["t49"]);
  });
});

describe("navButtons", () => {
  it.each([
    [{ canBack: true, canForward: true, canReload: true, busy: false }, false, false, false],
    [{ canBack: false, canForward: true, canReload: true, busy: false }, true, false, false],
    [{ canBack: true, canForward: false, canReload: false, busy: false }, false, true, true],
    [{ canBack: false, canForward: false, canReload: false, busy: false }, true, true, true],
  ])("turns off each button that cannot act: %j", (state, back, forward, reload) => {
    const out = navButtons(w, state);
    expect([out.back.disabled, out.forward.disabled, out.reload.disabled]).toEqual([back, forward, reload]);
  });

  it("shows Reload when idle and Stop while busy, enabled or not as told", () => {
    expect(navButtons(w, { canBack: false, canForward: false, canReload: true, busy: false }).reload).toEqual({ disabled: false, icon: "rotate-cw", label: "Reload" });
    expect(navButtons(w, { canBack: false, canForward: false, canReload: true, busy: true }).reload).toEqual({ disabled: false, icon: "x", label: "Stop" });
    expect(navButtons(w, { canBack: false, canForward: false, canReload: false, busy: true }).reload).toEqual({ disabled: true, icon: "x", label: "Stop" });
  });

  it("words Reload and Stop in the locale's words, English for a locale with none", () => {
    expect(navButtons(words("fr"), { canBack: false, canForward: false, canReload: true, busy: true }).reload.label).toBe("Stop");
  });
});

describe("siteMark", () => {
  it.each([
    ["local", { icon: "monitor", tone: "neutral", word: "siteLocal" }],
    ["secure", { icon: "lock", tone: "success", word: "siteSecure" }],
    ["insecure", { icon: "triangle-alert", tone: "warning", word: "siteInsecure" }],
    ["none", { icon: "globe", tone: "neutral", word: "siteNone" }],
  ] as const)("marks a %s site", (kind, mark) => {
    expect(siteMark(kind)).toEqual(mark);
  });

  it("has words for every mark", () => {
    expect((["local", "secure", "insecure", "none"] as const).map((k) => w.t(siteMark(k).word))).toEqual(["Local", "Secure", "Not secure", "No page"]);
  });
});
