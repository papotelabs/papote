// A `browser:` link (or the URL check panel's thumbnail, which asks through the same `?open=`)
// that arrives while the person has no tab open: the Browser tab makes a first tab, and the address
// asked for waits in that tab's bar, opened only on the person's Enter.

import { describe, expect, it, vi } from "vitest";
import { backend, calls, field, lifecycle, note, opened, send, settled, shell, start, tabNodes, type World } from "./harness.ts";

lifecycle();

const empty = (): World => ({ tabs: [], active: null });

describe("a link's address, with no tab open", () => {
  it.each(["https://docs.rs/serde", "http://localhost:8080/admin/delete?id=7"])("waits in the bar of the first tab made for it: %s", async (url) => {
    await start(backend(empty()), { open: url });
    await vi.waitFor(() => { expect(calls("page.tab_new")).toHaveLength(1); });
    await vi.waitFor(() => { expect(tabNodes()).toHaveLength(1); });
    await settled();
    expect(field().props.value).toBe(url);
    expect(note()).toContain("press Enter to open it");
    expect(opened()).toEqual([]);
    // A later read of the tabs (the new tab's own empty address) never replaces it.
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(field().props.value).toBe(url);
    expect(note()).toContain("press Enter to open it");
    expect(opened()).toEqual([]);
    await send(field(), "submit", { value: url });
    expect(opened()).toEqual([url]);
  });

  it("is kept when the context comes again later, with the first tab still being made", async () => {
    await start(backend(empty()));
    shell.context({ open: "https://example.org/x" });
    await vi.waitFor(() => { expect(tabNodes()).toHaveLength(1); });
    await settled();
    expect(field().props.value).toBe("https://example.org/x");
    expect(opened()).toEqual([]);
  });
});
