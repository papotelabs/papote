// What a tab keeps while another is shown: what was typed in it, and a call that failed meanwhile.

import { describe, expect, it, vi } from "vitest";
import { backend, field, hasButton, lifecycle, note, person, send, settled, share, shareWorld, shell, slowCalls, start, strip, type World } from "./harness.ts";

lifecycle();

const world = (): World => ({ tabs: [person(1), person(2)], active: "t1" });

describe("a tab shown again", () => {
  it("shows the address typed in it, not the address of the tab shown meanwhile", async () => {
    await start(backend(world()));
    await send(field(), "input", { value: "draft.test" });
    await send(strip(), "select", { key: "t2" });
    expect(field().props.value).toBe("http://localhost:5172/");
    await send(strip(), "select", { key: "t1" });
    expect(field().props.value).toBe("draft.test");
  });

  it("shows the failure of an open that failed while it was hidden", async () => {
    const slow = slowCalls();
    await start(backend(world(), { "page.open": slow.handler }));
    shell.event(field(), "submit", { value: "docs.rs" });
    await vi.waitFor(() => { expect(hasButton("Stop")).toBe(true); });
    // The open is held: the strip is driven by events, which do not wait for it.
    shell.event(strip(), "select", { key: "t2" });
    await vi.waitFor(() => { expect(field().props.value).toBe("http://localhost:5172/"); });
    slow.pending[0]?.reject(new Error("the core is gone"));
    await vi.waitFor(() => { expect(shell.calls.filter((c) => c.handler === "page.tab_activate")).toHaveLength(1); });
    shell.event(strip(), "select", { key: "t1" });
    await vi.waitFor(() => { expect(note()).toContain("the core is gone"); });
  });
});

describe("a shared tab when the locale and the size change together", () => {
  it("loses its share chip in a narrow window, and has it again when wide", async () => {
    await start(backend(shareWorld({ tabs: [person(1, { shares: [share("control")] })] })));
    expect(shell.all("ui-chip")).toHaveLength(1);
    const init = (locale: string, size: "compact" | "regular") => { shell.post({ t: "init", api: 1, slot: "shell.tab", context: { tab: "browser", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale, size }); };
    init("fr", "compact");
    await settled();
    expect(shell.all("ui-chip")).toEqual([]);
    init("en", "regular");
    await settled();
    expect(shell.all("ui-chip")).toHaveLength(1);
  });
});
