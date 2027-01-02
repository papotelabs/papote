// QA f_01MB9T0Z01MAY520BZBM5Y0RTW: at 400 px the address bar showed "https://exa…", the host cut.
// The toolbar wraps: where the bar has too little room, the shell puts it on a second line with the
// menu after it (a `grow` field in a `wrap` row keeps a basis it is not squeezed below). The bar
// stays the same node whatever the size, so a resize never takes the focus or the typed text, and
// its value is the whole address, to edit or copy.

import { describe, expect, it } from "vitest";
import type { Node } from "./fakeShell.ts";
import { backend, field, lifecycle, person, send, settled, shell, start } from "./harness.ts";

lifecycle();

const size = (to: "compact" | "regular") => {
  shell.post({ t: "init", api: 1, slot: "shell.tab", context: { tab: "browser", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: to });
};
const parentOf = (n: Node): Node => shell.find("ui-row", (r) => r.children.includes(n.id));
const labelOf = (id: string): unknown => shell.nodes.get(id)?.props.label;
const world = () => ({ tabs: [person(1, { url: "https://example.com/some/page", active: true })], active: "t1" });

describe("the toolbar", () => {
  it("wraps, the bar growing in it between the site mark and the menu, with the whole address", async () => {
    await start(backend(world()));
    const toolbar = parentOf(field());
    expect(toolbar.props).toMatchObject({ wrap: true });
    expect(field().props).toMatchObject({ grow: true, value: "https://example.com/some/page" });
    const kids = toolbar.children;
    expect(kids.slice(0, 3).map(labelOf)).toEqual(["Back", "Forward", "Reload"]);
    expect(labelOf(kids[kids.length - 1] ?? "")).toBe("More actions");
    expect(kids.indexOf(field().id)).toBe(4);
    expect(parentOf(shell.one("ui-badge")).id).toBe(kids[3]);
  });

  it("keeps the same bar, and what the person typed in it, as the window gets narrow and wide again", async () => {
    await start(backend(world()));
    const bar = field().id;
    await send(field(), "input", { value: "docs.rs/serde", seq: 1 });
    const typedAt = shell.records.length;
    for (const to of ["compact", "regular", "compact"] as const) {
      size(to);
      await settled();
      expect(field().id).toBe(bar);
      expect(shell.all("ui-text-field")).toHaveLength(1);
    }
    // Nothing was written over the typing, and the bar was never taken out of the toolbar.
    const since = shell.records.slice(typedAt);
    expect(since.filter((r) => r.op === "prop" && r.id === bar && r.name === "value")).toEqual([]);
    expect(since.filter((r) => r.op === "remove" && r.parent === parentOf(field()).id)).toEqual([]);
  });
});
