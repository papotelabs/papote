// QA f_01MB9T0Z01MAY520BZBM5Y0RTW: at 400 px the address bar showed "https://exa…", the host cut.
// The toolbar wraps: where the bar has too little room, the shell puts it on a second line with the
// menu after it (a `grow` field in a `wrap` row keeps a basis it is not squeezed below). The bar,
// the share chip and the menu stand in a row of their own that grows (`grow` on `ui-row`), so they
// go to the second line together: the menu never stands alone there (at 480 px it did). The bar
// stays the same node whatever the size, so a resize never takes the focus or the typed text, and
// its value is the whole address, to edit or copy. An older shell, which has no `grow` on a row,
// refuses that one prop alone and draws the rest.

import { describe, expect, it } from "vitest";
import type { Node } from "./fakeShell.ts";
import { backend, field, lifecycle, person, send, settled, shell, start } from "./harness.ts";

lifecycle();

const size = (to: "compact" | "regular") => {
  shell.post({ t: "init", api: 1, slot: "shell.tab", context: { tab: "browser", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: to });
};
const parentOf = (n: Node | string): Node => shell.find("ui-row", (r) => r.children.includes(typeof n === "string" ? n : n.id));
const labelOf = (id: string): unknown => shell.nodes.get(id)?.props.label;
const world = () => ({ tabs: [person(1, { url: "https://example.com/some/page", active: true })], active: "t1" });

interface Wire { id: string; tag?: string; props?: Record<string, unknown>; children?: Wire[] }
const findWire = (n: Wire, id: string): Wire | undefined => (n.id === id ? n : (n.children ?? []).map((c) => findWire(c, id)).find((x) => x !== undefined));

describe("the toolbar", () => {
  it("wraps, the bar growing in a row of its own with the share chip and the menu, after the site mark", async () => {
    await start(backend(world()));
    const group = parentOf(field());
    expect(group.props).toMatchObject({ grow: true });
    expect(group.props.wrap).toBeUndefined();
    expect(field().props).toMatchObject({ grow: true, value: "https://example.com/some/page" });
    expect(group.children.indexOf(field().id)).toBe(0);
    expect(group.children).toHaveLength(3);
    expect(labelOf(group.children[2] ?? "")).toBe("More actions");
    const toolbar = parentOf(group.id);
    expect(toolbar.props).toMatchObject({ wrap: true });
    const kids = toolbar.children;
    expect(kids.slice(0, 3).map(labelOf)).toEqual(["Back", "Forward", "Reload"]);
    expect(parentOf(shell.one("ui-badge")).id).toBe(kids[3]);
    expect(kids.slice(4)).toEqual([group.id]);
  });

  it("makes the row grow with a record of its own, after the insert, so an older shell refuses only that", async () => {
    await start(backend(world()));
    const group = parentOf(field()).id;
    const batch = shell.messages.map((m) => (m as { records?: { op: string; node?: Wire; id?: string; name?: string }[] }).records ?? [])
      .find((rs) => rs.some((r) => r.op === "insert" && r.node !== undefined && findWire(r.node, group) !== undefined)) ?? [];
    const inserted = batch.map((r) => (r.node === undefined ? undefined : findWire(r.node, group))).find((w) => w !== undefined);
    expect(inserted?.props?.grow).toBeUndefined();
    expect(batch.filter((r) => r.op === "prop" && r.id === group)).toEqual([{ op: "prop", id: group, name: "grow", value: true }]);
    expect(shell.refused).toEqual([]);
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
    // Nothing was written over the typing, and the bar was never taken out of its row.
    const since = shell.records.slice(typedAt);
    expect(since.filter((r) => r.op === "prop" && r.id === bar && r.name === "value")).toEqual([]);
    expect(since.filter((r) => r.op === "remove" && r.parent === parentOf(field()).id)).toEqual([]);
  });
});
